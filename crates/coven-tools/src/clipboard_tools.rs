use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};

pub struct ClipboardReadTool;
#[async_trait]
impl Tool for ClipboardReadTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "clipboard_read".into(),
            description: "Прочитать текст из буфера обмена".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["clipboard.read".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, _args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        let mut cb = arboard::Clipboard::new().map_err(|e| CovenError::Tool(e.to_string()))?;
        let text = cb.get_text().unwrap_or_default();
        Ok(serde_json::json!({"text": text}))
    }
}

pub struct ClipboardWriteTool;
#[async_trait]
impl Tool for ClipboardWriteTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "clipboard_write".into(),
            description: "Записать текст в буфер обмена".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"text":{"type":"string"}},
                "required":["text"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["clipboard.write".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker.check("clipboard.write", &args, DangerLevel::Low).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("clipboard.write denied".into()));
        }
        let text = args["text"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'text'".into()))?;
        let mut cb = arboard::Clipboard::new().map_err(|e| CovenError::Tool(e.to_string()))?;
        cb.set_text(text).map_err(|e| CovenError::Tool(e.to_string()))?;
        Ok(serde_json::json!({"ok": true, "len": text.len()}))
    }
}