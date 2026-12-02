//! Инструменты «своего» инструмента: пользователь задаёт shell-команду,
//! агент вызывает её как обычный инструмент. Аргументы передаются JSON-ом
//! в переменной окружения COVEN_ARGS, рабочая папка — COVEN_WORKSPACE.

use async_trait::async_trait;
use coven_core::{CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec};
use std::process::Stdio;

pub struct CommandTool {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
    pub command: String,
}

#[async_trait]
impl Tool for CommandTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.clone(),
            description: self.description.clone(),
            parameters: self.parameters.clone(),
        }
    }

    fn permissions(&self) -> Vec<String> {
        vec![format!("custom.{}", self.name)]
    }

    fn danger_level(&self) -> DangerLevel {
        DangerLevel::Medium
    }

    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let action = format!("custom.{}", self.name);
        let decision = ctx
            .permission_checker
            .check(&action, &args, DangerLevel::Medium)
            .await?;
        if decision != PermissionDecision::Approved {
            return Err(CovenError::Permission(format!("{action} denied")));
        }

        let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "{}".into());
        let mut cmd = if cfg!(windows) {
            let mut c = tokio::process::Command::new("powershell");
            c.args(["-NoProfile", "-Command", &self.command]);
            c
        } else {
            let mut c = tokio::process::Command::new("bash");
            c.args(["-lc", &self.command]);
            c
        };
        cmd.current_dir(&ctx.workspace_dir)
            .env("COVEN_ARGS", &args_json)
            .env("COVEN_WORKSPACE", ctx.workspace_dir.display().to_string())
            .env("COVEN_TOOL", &self.name)
            .stdin(Stdio::null());

        let output = tokio::time::timeout(std::time::Duration::from_secs(120), cmd.output())
            .await
            .map_err(|_| CovenError::Tool("инструмент не уложился в 120 секунд".into()))?
            .map_err(|e| CovenError::Tool(format!("не удалось запустить инструмент: {e}")))?;

        let mut stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if stdout.chars().count() > 20_000 {
            stdout = stdout.chars().take(20_000).collect::<String>() + "\n... (обрезано)";
        }
        let mut stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if stderr.chars().count() > 8_000 {
            stderr = stderr.chars().take(8_000).collect::<String>() + "\n... (обрезано)";
        }

        Ok(serde_json::json!({
            "code": output.status.code(),
            "stdout": stdout,
            "stderr": stderr,
        }))
    }
}
