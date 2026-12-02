use crate::state::AppState;
use coven_core::AgentEvent;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Serialize)]
pub struct SendMessageResult {
    pub final_text: String,
}

#[derive(Serialize)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub graph_id: String,
    pub project_id: Option<String>,
    pub mode: String,
    pub language: String,
}

#[derive(Serialize)]
pub struct MessageSummary {
    pub id: String,
    pub role: String,
    pub agent_id: Option<String>,
    pub content: String,
    pub tool_calls_json: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub async fn create_chat(
    state: State<'_, Arc<AppState>>,
    title: String,
    graph_id: String,
    language: String,
    project_id: Option<String>,
) -> Result<String, String> {
    let gid = Uuid::parse_str(&graph_id).map_err(|e| e.to_string())?;
    let pid = match project_id.as_deref() {
        Some(p) if !p.is_empty() => Some(Uuid::parse_str(p).map_err(|e| e.to_string())?),
        _ => None,
    };
    let id = crate::db::create_chat(&state.db, &title, gid, &language, pid)
        .await
        .map_err(|e| e.to_string())?;
    Ok(id.to_string())
}

#[tauri::command]
pub async fn list_chats(state: State<'_, Arc<AppState>>) -> Result<Vec<ChatSummary>, String> {
    let rows = crate::db::list_chats(&state.db).await.map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| ChatSummary {
            id: r.id.to_string(),
            title: r.title,
            graph_id: r.graph_id.to_string(),
            project_id: r.project_id.map(|p| p.to_string()),
            mode: r.mode,
            language: r.language,
        })
        .collect())
}

#[tauri::command]
pub async fn load_chat_messages(
    state: State<'_, Arc<AppState>>,
    chat_id: String,
) -> Result<Vec<MessageSummary>, String> {
    let cid = Uuid::parse_str(&chat_id).map_err(|e| e.to_string())?;
    let rows = crate::db::list_messages(&state.db, cid).await.map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| MessageSummary {
            id: r.id.to_string(),
            role: r.role,
            agent_id: r.agent_id,
            content: r.content,
            tool_calls_json: r.tool_calls_json,
            created_at: r.created_at,
        })
        .collect())
}

#[tauri::command]
pub async fn send_message(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    chat_id: String,
    text: String,
) -> Result<SendMessageResult, String> {
    let cid = Uuid::parse_str(&chat_id).map_err(|e| e.to_string())?;

    // 1. сохранить сообщение пользователя
    crate::db::append_message(&state.db, cid, "user", None, &text, None)
        .await
        .map_err(|e| e.to_string())?;

    // 2. получить граф чата
    let graph = {
        let chats = crate::db::list_chats(&state.db).await.map_err(|e| e.to_string())?;
        let chat = chats
            .into_iter()
            .find(|c| c.id == cid)
            .ok_or_else(|| "chat not found".to_string())?;
        let graphs = state.graphs.read().await;
        graphs
            .get(&chat.graph_id)
            .cloned()
            .ok_or_else(|| "graph not found".to_string())?
    };

    // 3. событийный канал → UI (один на весь прогон, включая автоисправления)
    let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let payload = serialize_event(&ev);
            let _ = app_clone.emit("coven://agent-event", payload);
        }
    });

    let project = state.project_for_chat(cid).await;
    let auto_check = project.as_ref().map(|p| p.auto_check).unwrap_or(false);
    let workspace = project
        .as_ref()
        .map(|p| std::path::PathBuf::from(&p.workspace_path))
        .unwrap_or_else(|| state.workspace.clone());
    let check_command = project
        .as_ref()
        .and_then(|p| p.check_command.clone())
        .filter(|c| !c.trim().is_empty());

    let mut final_text = String::new();
    let mut message = text;
    // обычный прогон + до двух автоисправлений по логам запущенной программы
    let max_rounds = if auto_check { 3 } else { 1 };
    let mut started: Option<(String, std::path::PathBuf, String)> = None;

    for round in 0..max_rounds {
        let before = coven_tools::proc_tools::snapshot_ids().await;

        let (orch, token) = state
            .build_orchestrator(cid, &graph)
            .await
            .map_err(|e| e.to_string())?;

        let result = orch.run(cid, &message, Some(tx.clone()), token).await;
        state.active_cancellations.write().await.remove(&cid);

        match result {
            Ok(t) => final_text = t,
            Err(e) => {
                final_text = format!("Ошибка: {e}");
                break;
            }
        }

        if !auto_check || round + 1 >= max_rounds {
            break;
        }

        // Что-то запустили в этом прогоне? Тогда читаем лог и проверяем на ошибки.
        let Some((pid, log_path, cmd)) =
            coven_tools::proc_tools::newest_since(cid, &before).await
        else {
            break;
        };
        started = Some((pid.clone(), log_path.clone(), cmd.clone()));

        // Даём программе время подняться и вывести первые строки.
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        let logs = std::fs::read_to_string(&log_path).unwrap_or_default();
        if !coven_tools::proc_tools::has_error_markers(&logs) {
            break;
        }

        let tail = tail_lines(&logs, 80);
        let _ = tx.send(AgentEvent::Thinking {
            agent: "orchestrator".into(),
            content: "Проверил лог запущенной программы — там ошибки, исправляю…".into(),
        });
        message = format!(
            "Пользователь сейчас тестирует запущенную программу (`{cmd}`). Вот последние строки её вывода:\n\
             ```\n{tail}\n```\n\
             Похоже, в проекте есть ошибка. Найди причину, исправь код и перезапусти программу \
             через program_start, затем снова проверь вывод. Не задавай вопросов, если можешь исправить сам."
        );
    }

    // 3.5 Проверка проекта (сборка/тесты). Если падает — отдаём вывод агенту
    //     и просим исправить, чтобы пользователь не получал проект с ошибками.
    if let (true, Some(cmd)) = (auto_check, check_command.clone()) {
        for attempt in 1..=2 {
            let Some((code, output)) = run_check_command(&workspace, &cmd).await else {
                break;
            };
            if code == 0 {
                break;
            }
            let excerpt = tail_lines(&output, 70);
            let _ = tx.send(AgentEvent::Thinking {
                agent: "orchestrator".into(),
                content: format!("Проверка `{cmd}` упала (код {code}) — исправляю…"),
            });
            let msg = format!(
                "Команда проверки проекта `{cmd}` завершилась с кодом {code}. Вот вывод:\n\
                 ```\n{excerpt}\n```\n\
                 Найди причины ошибок, исправь код и снова запусти проверку. \
                 Не заканчивай работу, пока проверка не пройдёт (попытка {attempt} из 2)."
            );
            let Ok((orch, token)) = state.build_orchestrator(cid, &graph).await else {
                break;
            };
            match orch.run(cid, &msg, Some(tx.clone()), token).await {
                Ok(t) => final_text = t,
                Err(e) => {
                    final_text = format!("Ошибка: {e}");
                    break;
                }
            }
            state.active_cancellations.write().await.remove(&cid);
        }
    }

    // 4. сохранить ответ ассистента
    if !final_text.is_empty() {
        let _ = crate::db::append_message(&state.db, cid, "assistant", None, &final_text, None).await;
    }

    // 5. Если запущена программа и включена автопроверка — следим за её логами
    //    в фоне: пока пользователь тестирует, агент сам увидит ошибки и исправит.
    if auto_check {
        if let Some((pid, log_path, cmd)) = started {
            spawn_log_watcher(
                app.clone(),
                state.inner().clone(),
                cid,
                graph.clone(),
                pid,
                log_path,
                cmd,
            );
        }
    }

    Ok(SendMessageResult { final_text })
}

/// Фоновой наблюдатель за логом запущенной программы.
fn spawn_log_watcher(
    app: AppHandle,
    state: Arc<AppState>,
    chat_id: Uuid,
    graph: coven_graph::Graph,
    proc_id: String,
    log_path: std::path::PathBuf,
    command: String,
) {
    tauri::async_runtime::spawn(async move {
        {
            let mut watching = state.watching.write().await;
            if !watching.insert(chat_id) {
                return; // по этому чату уже следим
            }
        }

        let mut offset = 0usize;
        let mut fixes = 0usize;

        // ~10 минут: достаточно, чтобы пользователь успел потыкать приложение
        for _ in 0..60 {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            let running = coven_tools::proc_tools::is_running(&proc_id).await;
            let text = std::fs::read_to_string(&log_path).unwrap_or_default();

            if text.len() > offset {
                let fresh = text[offset..].to_string();
                offset = text.len();
                if coven_tools::proc_tools::has_error_markers(&fresh) {
                    if fixes >= 3 {
                        break;
                    }
                    // не мешаем, если пользователь сам сейчас пишет агенту
                    if state.active_cancellations.read().await.contains_key(&chat_id) {
                        continue;
                    }
                    fixes += 1;
                    let excerpt = tail_lines(&fresh, 60);
                    let msg = format!(
                        "Пользователь тестирует запущенную программу (`{command}`). \
                         В её выводе появилась ошибка:\n```\n{excerpt}\n```\n\
                         Найди причину, исправь код и перезапусти программу через program_start, \
                         затем снова проверь вывод. Не спрашивай пользователя, если можешь исправить сам."
                    );
                    if let Ok((orch, token)) = state.build_orchestrator(chat_id, &graph).await {
                        if let Ok(answer) = orch.run(chat_id, &msg, None, token).await {
                            let _ = crate::db::append_message(
                                &state.db, chat_id, "assistant", None, &answer, None,
                            )
                            .await;
                        }
                        state.active_cancellations.write().await.remove(&chat_id);
                        let _ = app.emit(
                            "coven://chat-updated",
                            serde_json::json!({"chat_id": chat_id.to_string()}),
                        );
                    }
                }
            }

            if !running {
                break;
            }
        }

        state.watching.write().await.remove(&chat_id);
    });
}

/// Последние `n` строк текста (для передачи модели выдержки из лога).
fn tail_lines(text: &str, n: usize) -> String {
    let mut lines: Vec<&str> = text.lines().rev().take(n).collect();
    lines.reverse();
    lines.join("\n")
}

/// Запускает команду проверки проекта (сборка/тесты): код возврата + вывод.
async fn run_check_command(workspace: &std::path::Path, cmd: &str) -> Option<(i32, String)> {
    let mut command = if cfg!(windows) {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-Command", cmd]);
        c
    } else {
        let mut c = tokio::process::Command::new("bash");
        c.args(["-lc", cmd]);
        c
    };
    command
        .current_dir(workspace)
        .stdin(std::process::Stdio::null());

    let out = tokio::time::timeout(std::time::Duration::from_secs(600), command.output())
        .await
        .ok()?
        .ok()?;

    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stderr.trim().is_empty() {
        text.push('\n');
        text.push_str(&stderr);
    }
    Some((out.status.code().unwrap_or(-1), text))
}

#[tauri::command]
pub async fn stop_current(
    state: State<'_, Arc<AppState>>,
    chat_id: String,
) -> Result<bool, String> {
    let cid = Uuid::parse_str(&chat_id).map_err(|e| e.to_string())?;
    let map = state.active_cancellations.read().await;
    if let Some(t) = map.get(&cid) {
        t.cancel();
        Ok(true)
    } else {
        Ok(false)
    }
}

fn serialize_event(ev: &AgentEvent) -> serde_json::Value {
    match ev {
        AgentEvent::Thinking { agent, content } => serde_json::json!({
            "kind": "thinking", "agent": agent, "content": content
        }),
        AgentEvent::ToolCall { agent, name, args } => serde_json::json!({
            "kind": "tool_call", "agent": agent, "name": name, "args": args
        }),
        AgentEvent::ToolResult { agent, name, result } => serde_json::json!({
            "kind": "tool_result", "agent": agent, "name": name, "result": result
        }),
        AgentEvent::Final { agent, content } => serde_json::json!({
            "kind": "final", "agent": agent, "content": content
        }),
        AgentEvent::Error { agent, message } => serde_json::json!({
            "kind": "error", "agent": agent, "message": message
        }),
    }
}
#[tauri::command]
pub async fn delete_chat(
    state: State<'_, Arc<AppState>>,
    chat_id: String,
) -> Result<(), String> {
    let cid = Uuid::parse_str(&chat_id).map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM messages WHERE chat_id = ?")
        .bind(chat_id.clone())
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM chats WHERE id = ?")
        .bind(chat_id.clone())
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    
    state.active_cancellations.write().await.remove(&cid);
    Ok(())
}