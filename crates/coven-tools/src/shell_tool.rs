use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};

pub struct ShellTool;
#[async_trait]
impl Tool for ShellTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "shell".into(),
            description: "Выполнить shell-команду (PowerShell на Windows, bash на Unix). \
                          Возвращает stdout, stderr, exit code.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "cmd":{"type":"string"},
                    "cwd":{"type":"string","description":"рабочая папка относительно workspace"}
                },
                "required":["cmd"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["shell.exec".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::High }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let cmd = args["cmd"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'cmd'".into()))?;
        let dec = ctx.permission_checker.check("shell.exec", &args, DangerLevel::High).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("shell.exec denied".into()));
        }
        let cwd = args["cwd"].as_str()
            .map(|c| ctx.workspace_dir.join(c))
            .unwrap_or_else(|| ctx.workspace_dir.clone());

        let mut command = if cfg!(windows) {
            let mut c = tokio::process::Command::new("powershell");
            c.args(["-NoProfile", "-Command", cmd]);
            c
        } else {
            let mut c = tokio::process::Command::new("bash");
            c.args(["-c", cmd]);
            c
        };
        command.current_dir(&cwd).kill_on_drop(true);

        let output = command.output().await?;
        Ok(serde_json::json!({
            "stdout": String::from_utf8_lossy(&output.stdout),
            "stderr": String::from_utf8_lossy(&output.stderr),
            "code": output.status.code(),
        }))
    }
}