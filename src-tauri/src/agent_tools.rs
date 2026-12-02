//! Инструменты, которые создают и запускают субагентов.
//!
//! `spawn_subagent` добавляет постоянного специалиста в граф (для следующих
//! сообщений), а `delegate_task` запускает субагента прямо сейчас — в отдельном
//! контексте, с собственным набором инструментов, и возвращает готовый результат.

use async_trait::async_trait;
use coven_core::{
    AgentEvent, CompletionRequest, CovenError, DangerLevel, Message, ModelAdapter,
    PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};
use coven_graph::{AgentNode, AgentRole, Graph};
use sqlx::Row;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// spawn_subagent — постоянный специалист в графе
// ---------------------------------------------------------------------------

pub struct SpawnAgentTool {
    pub db: sqlx::SqlitePool,
    pub graphs: Arc<RwLock<HashMap<Uuid, Graph>>>,
}

#[async_trait]
impl Tool for SpawnAgentTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "spawn_subagent".into(),
            description: "Создать постоянного субагента и добавить его в граф проекта. \
                          Используй, когда специалист понадобится и в следующих сообщениях. \
                          Для работы прямо сейчас используй delegate_task."
                .into(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Имя агента (латиницей)"},
                    "system_prompt": {"type": "string", "description": "Инструкции, что этот агент должен делать"},
                    "tools": {"type": "array", "items": {"type": "string"}, "description": "Список инструментов (пусто — все базовые)"}
                },
                "required": ["name", "system_prompt"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["agent.spawn".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }

    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker.check("agent.spawn", &args, DangerLevel::Medium).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("spawn_agent denied".into()));
        }

        let name = args["name"].as_str().unwrap_or("subagent");
        let prompt = args["system_prompt"].as_str().unwrap_or("");
        let tools: Vec<String> = args["tools"]
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();

        let row = sqlx::query("SELECT graph_id FROM chats WHERE id = ?")
            .bind(ctx.chat_id.to_string())
            .fetch_one(&self.db)
            .await
            .map_err(|e| CovenError::Tool(e.to_string()))?;
        let graph_id: String = row.get("graph_id");

        let grow = sqlx::query("SELECT data_json FROM graphs WHERE id = ?")
            .bind(&graph_id)
            .fetch_one(&self.db)
            .await
            .map_err(|e| CovenError::Tool(e.to_string()))?;
        let data_json: String = grow.get("data_json");
        let mut graph: Graph = serde_json::from_str(&data_json)
            .unwrap_or_else(|_| Graph::default_with_orchestrator());

        // Ставим нового агента по кругу вокруг оркестратора, чтобы граф не
        // превращался в кашу из узлов в одной точке.
        let (ox, oy) = graph
            .orchestrator()
            .map(|n| (n.pos_x, n.pos_y))
            .unwrap_or((400.0, 300.0));
        let index = graph.nodes.len() as f32;
        let ring = index % 2.0;
        let radius = 300.0 + ring * 120.0;
        let angle = std::f32::consts::FRAC_PI_2 + index * 1.15;
        let pos_x = ox + radius * angle.cos();
        let pos_y = oy + radius * angle.sin();

        let new_node = AgentNode {
            id: Uuid::new_v4(),
            name: name.to_string(),
            role: AgentRole::Worker,
            system_prompt: prompt.to_string(),
            model_id: None,
            tools,
            skills: vec![],
            can_spawn_subagents: false,
            used_by_orchestrator: true,
            pos_x,
            pos_y,
            color: None,
            icon: None,
        };

        graph.add_agent(new_node, true);

        let new_json = serde_json::to_string(&graph).unwrap_or_default();
        sqlx::query("UPDATE graphs SET data_json = ? WHERE id = ?")
            .bind(&new_json)
            .bind(&graph_id)
            .execute(&self.db)
            .await
            .map_err(|e| CovenError::Tool(e.to_string()))?;

        // Обновляем граф в памяти, иначе следующий чат его не увидит до
        // перезапуска приложения.
        if let Ok(gid) = Uuid::parse_str(&graph_id) {
            self.graphs.write().await.insert(gid, graph);
        }

        Ok(serde_json::json!({
            "ok": true,
            "message": format!(
                "Субагент '{}' создан и сохранён в графе. Он появится в следующем сообщении. \
                 Для работы в текущем ходе используй delegate_task.",
                name
            )
        }))
    }
}

// ---------------------------------------------------------------------------
// delegate_task — субагент «на лету»
// ---------------------------------------------------------------------------

pub struct DelegateTaskTool {
    pub model: Arc<dyn ModelAdapter>,
    pub tools: Vec<Arc<dyn Tool>>,
    pub temperature: f32,
    pub max_steps: usize,
}

#[async_trait]
impl Tool for DelegateTaskTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "delegate_task".into(),
            description: "Запустить субагента для подзадачи. Субагент работает в отдельном \
                          контексте, может читать/менять файлы и запускать команды, а затем \
                          возвращает готовый результат. Используй для сложных задач: реализация, \
                          ревью, тестирование, исследование проекта."
                .into(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "task": {
                        "type": "string",
                        "description": "Конкретная задача для субагента и критерий готовности"
                    },
                    "role": {
                        "type": "string",
                        "enum": ["coder", "reviewer", "tester", "researcher", "planner", "custom"],
                        "default": "coder",
                        "description": "Роль субагента"
                    },
                    "instructions": {
                        "type": "string",
                        "description": "Дополнительные инструкции (для role=custom — системный промпт)"
                    },
                    "tools": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Ограничить набор инструментов (по умолчанию — все доступные)"
                    },
                    "max_steps": {
                        "type": "integer",
                        "default": 20,
                        "description": "Максимум шагов субагента"
                    }
                },
                "required": ["task"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["agent.delegate".into()] }
    // Само делегирование безопасно: опасные действия внутри всё равно проходят
    // через permission checker.
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }

    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let task = args["task"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CovenError::Tool("delegate_task: missing 'task'".into()))?;
        let role = args["role"].as_str().unwrap_or("coder");
        let extra = args["instructions"].as_str().unwrap_or("").trim();
        let max_steps = args["max_steps"]
            .as_u64()
            .unwrap_or(20)
            .clamp(1, 30) as usize;

        let selected: Vec<Arc<dyn Tool>> = match args["tools"].as_array() {
            Some(names) if !names.is_empty() => {
                let names: Vec<&str> = names.iter().filter_map(|v| v.as_str()).collect();
                let picked: Vec<_> = self
                    .tools
                    .iter()
                    .filter(|t| names.contains(&t.spec().name.as_str()))
                    .cloned()
                    .collect();
                if picked.is_empty() { self.tools.clone() } else { picked }
            }
            _ => self.tools.clone(),
        };

        let agent_name = format!("sub:{role}");
        let tools_hint = if self.model.capabilities().native_tool_calls {
            String::new()
        } else {
            tools_block(&selected)
        };
        let system_prompt = format!("{}{}", role_prompt(role, extra), tools_hint);
        let mut messages = vec![
            Message::system(system_prompt),
            Message::user(task.to_string()),
        ];

        if let Some(tx) = &ctx.events {
            let _ = tx.send(AgentEvent::Thinking {
                agent: agent_name.clone(),
                content: format!("Субагент «{role}» взял задачу: {}", first_line(task)),
            });
        }

        let specs: Vec<ToolSpec> = selected.iter().map(|t| t.spec()).collect();
        let mut final_text = String::new();
        let mut step = 0usize;

        loop {
            if ctx.cancellation.is_cancelled() {
                return Err(CovenError::Cancelled);
            }
            step += 1;
            if step > max_steps {
                final_text = "⚠️ Субагент достиг лимита шагов.".to_string();
                break;
            }

            compact(&mut messages);

            let req = CompletionRequest {
                model: self.model.provider().into(),
                messages: messages.clone(),
                tools: specs.clone(),
                temperature: self.temperature,
                max_tokens: Some(self.model.capabilities().max_output_tokens.max(2048)),
                stream: false,
            };
            let resp = self.model.complete(req).await?;

            if !resp.content.trim().is_empty() {
                if let Some(tx) = &ctx.events {
                    let _ = tx.send(AgentEvent::Thinking {
                        agent: agent_name.clone(),
                        content: resp.content.clone(),
                    });
                }
            }

            if resp.tool_calls.is_empty() {
                final_text = resp.content;
                break;
            }

            messages.push(Message::assistant(resp.content.clone(), Some(resp.tool_calls.clone())));

            for call in &resp.tool_calls {
                if let Some(tx) = &ctx.events {
                    let _ = tx.send(AgentEvent::ToolCall {
                        agent: agent_name.clone(),
                        name: call.name.clone(),
                        args: call.arguments.clone(),
                    });
                }

                let tool = selected.iter().find(|t| t.spec().name == call.name).cloned();
                let result = match tool {
                    Some(t) => {
                        let sub_ctx = ToolContext {
                            chat_id: ctx.chat_id,
                            agent_id: None,
                            workspace_dir: ctx.workspace_dir.clone(),
                            permission_checker: ctx.permission_checker.clone(),
                            cancellation: ctx.cancellation.clone(),
                            events: ctx.events.clone(),
                        };
                        t.execute(call.arguments.clone(), &sub_ctx)
                            .await
                            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
                    }
                    None => serde_json::json!({"error": format!("unknown tool: {}", call.name)}),
                };

                if let Some(tx) = &ctx.events {
                    let _ = tx.send(AgentEvent::ToolResult {
                        agent: agent_name.clone(),
                        name: call.name.clone(),
                        result: result.clone(),
                    });
                }

                messages.push(Message::tool(
                    truncate(&serde_json::to_string(&result).unwrap_or_default(), 12_000),
                    &call.id,
                    &call.name,
                ));
            }
        }

        Ok(serde_json::json!({
            "ok": true,
            "role": role,
            "steps": step,
            "result": final_text,
            "hint": "Это результат субагента. Проверь его и при необходимости продолжи сам."
        }))
    }
}

fn role_prompt(role: &str, extra: &str) -> String {
    let base = match role {
        "reviewer" => {
            "Ты — строгий code reviewer. Найди баги, логические ошибки, проблемы \
             безопасности, забытые импорты и несоответствия задаче. Не переписывай код \
             без необходимости. Верни конкретные замечания с файлами и вердикт: готово \
             или нужно исправить."
        }
        "tester" => {
            "Ты — инженер по тестированию. Запускай сборку, тесты, линтер и программу \
             проекта. Читай логи, находи причину падений. Верни точный вывод команд и \
             список исправлений. Меняй код только для тривиальных правок."
        }
        "researcher" => {
            "Ты — исследователь кодовой базы. Изучи структуру проекта, зависимости и \
             ключевые модули. Верни карту проекта и рекомендации, где и что менять. \
             Не меняй файлы."
        }
        "planner" => {
            "Ты — архитектор. Составь пошаговый план изменений: файлы, функции, риски, \
             проверки. Не меняй код. План должен быть конкретным и выполнимым."
        }
        "custom" if !extra.is_empty() => return extra.to_string(),
        _ => {
            "Ты — senior software engineer. Реализуй задачу качественно и полностью: \
             изучи проект, внеси минимальные точечные правки, проверь сборку. \
             Не оставляй TODO и заглушек."
        }
    };
    let mut s = format!(
        "{base}\n\nРаботай инструментами. В конце верни краткий отчёт: что сделано, \
         какие файлы изменены, что проверено и с каким результатом."
    );
    if !extra.is_empty() {
        s.push_str("\n\nДополнительные инструкции:\n");
        s.push_str(extra);
    }
    s
}

fn tools_block(tools: &[Arc<dyn Tool>]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let specs: Vec<ToolSpec> = tools.iter().map(|t| t.spec()).collect();
    coven_models::text_tools::tools_to_prompt_block(&specs)
}

fn compact(messages: &mut Vec<Message>) {
    if messages.len() <= 34 {
        return;
    }
    let system = messages[0].clone();
    let mut start = messages.len().saturating_sub(30);
    // Не оставляем tool-ответ без соответствующего assistant/tool_calls.
    if let Some(pos) = (start..messages.len())
        .find(|&i| messages[i].role == coven_core::Role::User)
    {
        start = pos;
    }
    let keep: Vec<Message> = messages[start..].to_vec();
    messages.clear();
    messages.push(system);
    messages.extend(keep);
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    format!("{cut}\n… (обрезано)")
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").trim().chars().take(120).collect()
}
