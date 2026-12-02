use async_trait::async_trait;
use coven_core::{CovenError, DangerLevel, Result, Tool, ToolContext, ToolSpec};

pub struct WaitTool;
#[async_trait]
impl Tool for WaitTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "wait".into(),
            description: "Подождать N миллисекунд".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"ms":{"type":"integer","minimum":0,"maximum":60000}},
                "required":["ms"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec![] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let ms = args["ms"].as_u64().ok_or_else(|| CovenError::Tool("missing 'ms'".into()))?;
        let ms = ms.min(60_000);
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_millis(ms)) => {}
            _ = ctx.cancellation.cancelled() => return Err(CovenError::Cancelled),
        }
        Ok(serde_json::json!({"ok": true, "waited_ms": ms}))
    }
}

pub struct NotifyTool;
#[async_trait]
impl Tool for NotifyTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "notify".into(),
            description: "Показать уведомление пользователю".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "title":{"type":"string"},
                    "body":{"type":"string"}
                },
                "required":["title","body"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec![] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        let title = args["title"].as_str().unwrap_or("Coven");
        let body = args["body"].as_str().unwrap_or("");
        // Временная реализация: пишем в tracing и в консоль.
        // Позже — через tauri-plugin-notification.
        tracing::info!(target: "notify", "{title}: {body}");
        println!("[{title}] {body}");
        Ok(serde_json::json!({"ok": true}))
    }
}