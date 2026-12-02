//! Git-инструменты агента. Работают через системный `git`, поэтому не требуют
//! libgit2. Если git не установлен — инструменты честно об этом сообщают.

use async_trait::async_trait;
use coven_core::{CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec};
use std::process::Command;

/// Есть ли git в системе (кэшируем результат — проверка дешёвая, но не на каждый вызов).
pub fn git_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("git")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

fn run_git(workspace: &std::path::Path, args: &[&str]) -> Result<serde_json::Value> {
    if !git_available() {
        return Err(CovenError::Tool(
            "git не установлен в системе — установите Git for Windows, и агент сможет работать с репозиторием".into(),
        ));
    }
    let out = Command::new("git")
        .args(args)
        .current_dir(workspace)
        .output()
        .map_err(|e| CovenError::Tool(format!("не удалось запустить git: {e}")))?;
    Ok(serde_json::json!({
        "code": out.status.code(),
        "stdout": String::from_utf8_lossy(&out.stdout),
        "stderr": String::from_utf8_lossy(&out.stderr),
    }))
}

fn opt_str<'a>(args: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    args[key].as_str().filter(|s| !s.trim().is_empty())
}

// ---------- git_status ----------
pub struct GitStatusTool;
#[async_trait]
impl Tool for GitStatusTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "git_status".into(),
            description: "Показать состояние git-репозитория проекта (ветка, изменённые файлы).".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["git.status".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, _args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        run_git(&ctx.workspace_dir, &["status", "--short", "--branch"])
    }
}

// ---------- git_diff ----------
pub struct GitDiffTool;
#[async_trait]
impl Tool for GitDiffTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "git_diff".into(),
            description: "Показать diff проекта. staged=true — изменения в индексе.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "staged":{"type":"boolean","default":false},
                    "path":{"type":"string"}
                }
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["git.diff".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let staged = args["staged"].as_bool().unwrap_or(false);
        let mut argv: Vec<&str> = vec!["diff"];
        if staged { argv.push("--cached"); }
        argv.push("--stat");
        if let Some(p) = opt_str(&args, "path") { argv.push("--"); argv.push(p); }
        let stat = run_git(&ctx.workspace_dir, &argv)?;
        let mut argv_full: Vec<&str> = vec!["diff"];
        if staged { argv_full.push("--cached"); }
        if let Some(p) = opt_str(&args, "path") { argv_full.push("--"); argv_full.push(p); }
        let full = run_git(&ctx.workspace_dir, &argv_full)?;
        let mut diff = full["stdout"].as_str().unwrap_or("").to_string();
        if diff.len() > 20_000 {
            diff.truncate(20_000);
            diff.push_str("\n... (обрезано)");
        }
        Ok(serde_json::json!({"stat": stat["stdout"], "diff": diff}))
    }
}

// ---------- git_log ----------
pub struct GitLogTool;
#[async_trait]
impl Tool for GitLogTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "git_log".into(),
            description: "Последние коммиты проекта.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"limit":{"type":"integer","default":10}}
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["git.log".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let n = args["limit"].as_u64().unwrap_or(10).clamp(1, 100).to_string();
        run_git(&ctx.workspace_dir, &["log", "--oneline", "-n", &n])
    }
}

// ---------- git_commit ----------
pub struct GitCommitTool;
#[async_trait]
impl Tool for GitCommitTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "git_commit".into(),
            description: "Закоммитить все изменения проекта с сообщением (git add -A + git commit).".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "message":{"type":"string","description":"Сообщение коммита"},
                    "add_all":{"type":"boolean","default":true}
                },
                "required":["message"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["git.commit".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx
            .permission_checker
            .check("git.commit", &args, DangerLevel::Medium)
            .await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("git.commit denied".into()));
        }
        let message = opt_str(&args, "message")
            .ok_or_else(|| CovenError::Tool("missing 'message'".into()))?;
        if args["add_all"].as_bool().unwrap_or(true) {
            run_git(&ctx.workspace_dir, &["add", "-A"])?;
        }
        let commit = run_git(&ctx.workspace_dir, &["commit", "-m", message])?;
        let status = run_git(&ctx.workspace_dir, &["status", "--short", "--branch"])?;
        Ok(serde_json::json!({"commit": commit, "status": status["stdout"]}))
    }
}

// ---------- git_init ----------
pub struct GitInitTool;
#[async_trait]
impl Tool for GitInitTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "git_init".into(),
            description: "Инициализировать git-репозиторий в папке проекта (git init).".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["git.init".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx
            .permission_checker
            .check("git.init", &args, DangerLevel::Medium)
            .await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("git.init denied".into()));
        }
        let init = run_git(&ctx.workspace_dir, &["init"])?;
        Ok(init)
    }
}

pub fn register(r: &mut crate::registry::ToolRegistry) {
    r.register(std::sync::Arc::new(GitStatusTool));
    r.register(std::sync::Arc::new(GitDiffTool));
    r.register(std::sync::Arc::new(GitLogTool));
    r.register(std::sync::Arc::new(GitCommitTool));
    r.register(std::sync::Arc::new(GitInitTool));
}
