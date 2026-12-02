use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};

pub struct HttpGetTool;
#[async_trait]
impl Tool for HttpGetTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "http_get".into(),
            description: "GET-запрос. Возвращает статус и тело (до 1 МБ).".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"url":{"type":"string"}},
                "required":["url"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["network.get".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        let url = args["url"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'url'".into()))?;
        let client = reqwest::Client::new();
        let resp = client.get(url).send().await.map_err(CovenError::Http)?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(CovenError::Http)?;
        let truncated = text.len() > 1_048_576;
        let body = if truncated { &text[..1_048_576] } else { &text };
        Ok(serde_json::json!({"status": status, "body": body, "truncated": truncated}))
    }
}

pub struct HttpPostTool;
#[async_trait]
impl Tool for HttpPostTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "http_post".into(),
            description: "POST-запрос с JSON-телом.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "url":{"type":"string"},
                    "body":{"type":"object"}
                },
                "required":["url","body"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["network.post".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker.check("network.post", &args, DangerLevel::Medium).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("network.post denied".into()));
        }
        let url = args["url"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'url'".into()))?;
        let client = reqwest::Client::new();
        let resp = client.post(url).json(&args["body"]).send().await.map_err(CovenError::Http)?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(CovenError::Http)?;
        Ok(serde_json::json!({"status": status, "body": text}))
    }
}