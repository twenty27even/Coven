use async_trait::async_trait;
use coven_core::{
    CompletionRequest, CompletionResponse, CovenError, Message, ModelAdapter,
    ModelCapabilities, Result, Role, ToolCall, ToolSpec,
};
use reqwest::Client;

pub struct AnthropicAdapter {
    client: Client,
    base_url: String,
    api_key: String,
    model: String,
    caps: ModelCapabilities,
}

impl AnthropicAdapter {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            base_url: "https://api.anthropic.com".into(),
            api_key: api_key.into(),
            model: model.into(),
            caps: ModelCapabilities {
                native_tool_calls: true,
                json_mode: false,
                vision: true,
                streaming: true,
                context_size: 200_000,
                max_output_tokens: 8_192,
            },
        }
    }
}

fn split_system(messages: &[Message]) -> (Option<String>, Vec<serde_json::Value>) {
    let mut system_parts = Vec::new();
    let mut msgs = Vec::new();
    for m in messages {
        match m.role {
            Role::System => system_parts.push(m.content.clone()),
            Role::User => msgs.push(serde_json::json!({"role": "user", "content": m.content})),
            Role::Assistant => {
                let mut parts = Vec::new();
                if !m.content.is_empty() {
                    parts.push(serde_json::json!({"type": "text", "text": m.content}));
                }
                if let Some(tc) = &m.tool_calls {
                    for c in tc {
                        parts.push(serde_json::json!({
                            "type": "tool_use", "id": c.id, "name": c.name, "input": c.arguments
                        }));
                    }
                }
                msgs.push(serde_json::json!({"role": "assistant", "content": parts}));
            }
            Role::Tool => {
                msgs.push(serde_json::json!({
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": m.tool_call_id.clone().unwrap_or_default(),
                        "content": m.content
                    }]
                }));
            }
        }
    }
    let system = if system_parts.is_empty() { None } else { Some(system_parts.join("\n")) };
    (system, msgs)
}

fn tool_to_anthropic(t: &ToolSpec) -> serde_json::Value {
    serde_json::json!({
        "name": t.name,
        "description": t.description,
        "input_schema": t.parameters,
    })
}

#[async_trait]
impl ModelAdapter for AnthropicAdapter {
    fn provider(&self) -> &str { "anthropic" }
    fn capabilities(&self) -> &ModelCapabilities { &self.caps }

    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse> {
        let (system, msgs) = split_system(&req.messages);
        let mut body = serde_json::json!({
            "model": &self.model,
            "max_tokens": req.max_tokens.unwrap_or(4096),
            "temperature": req.temperature,
            "messages": msgs,
        });
        if let Some(s) = system { body["system"] = serde_json::json!(s); }
        if !req.tools.is_empty() {
            body["tools"] = serde_json::json!(req.tools.iter().map(tool_to_anthropic).collect::<Vec<_>>());
        }

        let resp = self.client
            .post(format!("{}/v1/messages", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send().await.map_err(CovenError::Http)?
            .error_for_status().map_err(CovenError::Http)?
            .json::<serde_json::Value>().await.map_err(CovenError::Http)?;

        let mut content = String::new();
        let mut tool_calls = Vec::new();
        if let Some(arr) = resp["content"].as_array() {
            for block in arr {
                match block["type"].as_str() {
                    Some("text") => content.push_str(block["text"].as_str().unwrap_or("")),
                    Some("tool_use") => tool_calls.push(ToolCall {
                        id: block["id"].as_str().unwrap_or("").to_string(),
                        name: block["name"].as_str().unwrap_or("").to_string(),
                        arguments: block["input"].clone(),
                    }),
                    _ => {}
                }
            }
        }

        Ok(CompletionResponse {
            content,
            tool_calls,
            tokens_in: resp["usage"]["input_tokens"].as_u64().unwrap_or(0) as usize,
            tokens_out: resp["usage"]["output_tokens"].as_u64().unwrap_or(0) as usize,
            finish_reason: resp["stop_reason"].as_str().unwrap_or("stop").into(),
        })
    }
}