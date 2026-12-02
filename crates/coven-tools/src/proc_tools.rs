//! Запуск долгоживущих программ проекта с записью вывода в лог-файл.
//!
//! Зачем: агент запускает приложение/дев-сервер, пользователь в это время
//! тестирует, а агент читает лог, видит ошибки и исправляет их сам.

use async_trait::async_trait;
use coven_core::{CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::OnceLock;
use tokio::sync::Mutex;
use uuid::Uuid;

pub struct ProcHandle {
    pub id: String,
    pub chat_id: Uuid,
    pub command: String,
    pub log_path: PathBuf,
    pub started_at: String,
    pub child: tokio::process::Child,
}

pub struct ProcRegistry {
    procs: Mutex<HashMap<String, ProcHandle>>,
}

static REGISTRY: OnceLock<ProcRegistry> = OnceLock::new();

fn registry() -> &'static ProcRegistry {
    REGISTRY.get_or_init(|| ProcRegistry {
        procs: Mutex::new(HashMap::new()),
    })
}

/// Запускает команду в фоне, вывод — в `<workspace>/.coven/logs/<id>.log`.
pub async fn start_process(
    chat_id: Uuid,
    workspace: &std::path::Path,
    command: &str,
) -> Result<serde_json::Value> {
    let log_dir = workspace.join(".coven").join("logs");
    tokio::fs::create_dir_all(&log_dir).await?;

    let id = Uuid::new_v4().to_string();
    let log_path = log_dir.join(format!("{id}.log"));
    let out_file = std::fs::File::create(&log_path)?;
    let err_file = out_file.try_clone()?;

    let mut cmd = if cfg!(windows) {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-Command", command]);
        c
    } else {
        let mut c = tokio::process::Command::new("bash");
        c.args(["-lc", command]);
        c
    };
    cmd.current_dir(workspace)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file));

    let child = cmd
        .spawn()
        .map_err(|e| CovenError::Tool(format!("не удалось запустить команду: {e}")))?;
    let pid = child.id();

    registry().procs.lock().await.insert(
        id.clone(),
        ProcHandle {
            id: id.clone(),
            chat_id,
            command: command.to_string(),
            log_path: log_path.clone(),
            started_at: chrono::Utc::now().to_rfc3339(),
            child,
        },
    );

    Ok(serde_json::json!({
        "id": id,
        "pid": pid,
        "log_file": log_path.display().to_string(),
        "hint": "Программа запущена в фоне. Через несколько секунд прочитай вывод инструментом program_logs и проверь, нет ли ошибок."
    }))
}

pub async fn read_logs(id: &str, lines: usize) -> Result<serde_json::Value> {
    let (log_path, command, status) = {
        let mut map = registry().procs.lock().await;
        let h = map
            .get_mut(id)
            .ok_or_else(|| CovenError::Tool(format!("процесс {id} не найден")))?;
        let status = match h.child.try_wait() {
            Ok(Some(s)) => serde_json::json!({"running": false, "code": s.code()}),
            Ok(None) => serde_json::json!({"running": true}),
            Err(e) => serde_json::json!({"running": false, "error": e.to_string()}),
        };
        (h.log_path.clone(), h.command.clone(), status)
    };

    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    let take = lines.max(1);
    let mut tail: Vec<&str> = text.lines().rev().take(take).collect();
    tail.reverse();

    Ok(serde_json::json!({
        "id": id,
        "command": command,
        "status": status,
        "log": tail.join("\n"),
        "bytes": text.len(),
    }))
}

pub async fn stop_process(id: &str) -> Result<serde_json::Value> {
    let mut map = registry().procs.lock().await;
    match map.remove(id) {
        Some(mut h) => {
            let _ = h.child.start_kill();
            let _ = h.child.wait().await;
            Ok(serde_json::json!({"ok": true, "id": id}))
        }
        None => Ok(serde_json::json!({"ok": false, "error": "процесс не найден"})),
    }
}

pub async fn list_processes() -> serde_json::Value {
    let mut map = registry().procs.lock().await;
    let mut out = Vec::new();
    for h in map.values_mut() {
        let running = matches!(h.child.try_wait(), Ok(None));
        out.push(serde_json::json!({
            "id": h.id,
            "command": h.command,
            "running": running,
            "started_at": h.started_at,
            "log_file": h.log_path.display().to_string(),
        }));
    }
    serde_json::json!({ "processes": out })
}

/// Последний процесс, запущенный в этом чате — нужен автопроверке логов.
pub async fn last_started_for_chat(chat_id: Uuid) -> Option<(String, PathBuf, String)> {
    let map = registry().procs.lock().await;
    map.values()
        .filter(|h| h.chat_id == chat_id)
        .max_by(|a, b| a.started_at.cmp(&b.started_at))
        .map(|h| (h.id.clone(), h.log_path.clone(), h.command.clone()))
}

/// id всех известных процессов — чтобы понять, что запустилось за время прогона.
pub async fn snapshot_ids() -> Vec<String> {
    registry().procs.lock().await.keys().cloned().collect()
}

/// Самый новый процесс чата, которого не было в `before` (т.е. запущенный только что).
pub async fn newest_since(chat_id: Uuid, before: &[String]) -> Option<(String, PathBuf, String)> {
    let map = registry().procs.lock().await;
    map.values()
        .filter(|h| h.chat_id == chat_id && !before.contains(&h.id))
        .max_by(|a, b| a.started_at.cmp(&b.started_at))
        .map(|h| (h.id.clone(), h.log_path.clone(), h.command.clone()))
}

/// Жив ли ещё процесс (нужно фоновому наблюдателю за логами).
pub async fn is_running(id: &str) -> bool {
    let mut map = registry().procs.lock().await;
    match map.get_mut(id) {
        Some(h) => matches!(h.child.try_wait(), Ok(None)),
        None => false,
    }
}

/// Грубая эвристика «в логе есть проблема» — чтобы не дёргать модель зря.
pub fn has_error_markers(text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    let lower = text.to_lowercase();
    const MARKERS: [&str; 14] = [
        "error",
        "exception",
        "panic",
        "traceback",
        "failed",
        "fatal",
        "cannot find",
        "eaddrinuse",
        "npm err",
        "error ts",
        "unhandled",
        "не удается",
        "не найден",
        "is not recognized",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

// ---------- program_start ----------
pub struct ProgramStartTool;
#[async_trait]
impl Tool for ProgramStartTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "program_start".into(),
            description: "Запустить долгоживущую программу проекта в фоне (дев-сервер, приложение), \
                          чтобы пользователь мог её протестировать. Вывод пишется в лог, \
                          читать его — инструментом program_logs."
                .into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "command":{"type":"string","description":"Команда запуска, например npm run dev или cargo run"},
                    "cwd":{"type":"string","description":"Подпапка проекта (необязательно)"}
                },
                "required":["command"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["process.start".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let command = args["command"]
            .as_str()
            .ok_or_else(|| CovenError::Tool("missing 'command'".into()))?;
        let dec = ctx
            .permission_checker
            .check("process.start", &args, DangerLevel::Medium)
            .await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("process.start denied".into()));
        }
        let dir = match args["cwd"].as_str() {
            Some(c) if !c.trim().is_empty() => ctx.workspace_dir.join(c),
            _ => ctx.workspace_dir.clone(),
        };
        start_process(ctx.chat_id, &dir, command).await
    }
}

// ---------- program_logs ----------
pub struct ProgramLogsTool;
#[async_trait]
impl Tool for ProgramLogsTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "program_logs".into(),
            description: "Прочитать последние строки вывода запущенной программы и узнать, работает она или упала."
                .into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "id":{"type":"string","description":"id процесса из program_start"},
                    "lines":{"type":"integer","default":120}
                },
                "required":["id"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["process.logs".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let _ = ctx;
        let id = args["id"]
            .as_str()
            .ok_or_else(|| CovenError::Tool("missing 'id'".into()))?;
        let lines = args["lines"].as_u64().unwrap_or(120) as usize;
        read_logs(id, lines).await
    }
}

// ---------- program_stop ----------
pub struct ProgramStopTool;
#[async_trait]
impl Tool for ProgramStopTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "program_stop".into(),
            description: "Остановить запущенную программу (например, перед повторным запуском).".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"id":{"type":"string"}},
                "required":["id"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["process.stop".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let _ = ctx;
        let id = args["id"]
            .as_str()
            .ok_or_else(|| CovenError::Tool("missing 'id'".into()))?;
        stop_process(id).await
    }
}

// ---------- program_list ----------
pub struct ProgramListTool;
#[async_trait]
impl Tool for ProgramListTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "program_list".into(),
            description: "Список запущенных агентом программ и их состояние.".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["process.list".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, _args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        Ok(list_processes().await)
    }
}

pub fn register(r: &mut crate::registry::ToolRegistry) {
    r.register(std::sync::Arc::new(ProgramStartTool));
    r.register(std::sync::Arc::new(ProgramLogsTool));
    r.register(std::sync::Arc::new(ProgramStopTool));
    r.register(std::sync::Arc::new(ProgramListTool));
}
