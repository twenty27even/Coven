use async_trait::async_trait;
use coven_core::{
    CompletionRequest, CompletionResponse, CovenError, Message, ModelAdapter,
    ModelCapabilities, Result, Role, ToolCall, ToolSpec,
};
use reqwest::Client;

pub struct OllamaAdapter {
    client: Client,
    base_url: String,
    model: String,
    caps: ModelCapabilities,
}

impl OllamaAdapter {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>, caps: ModelCapabilities) -> Self {
        Self {
            client: Client::new(),
            base_url: crate::normalize_base_url(&base_url.into()),
            model: model.into(),
            caps,
        }
    }
    pub fn with_defaults(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new(
            base_url,
            model,
            ModelCapabilities {
                native_tool_calls: true,
                json_mode: true,
                vision: true,
                streaming: true,
                context_size: 32_768,
                max_output_tokens: 4_096,
            },
        )
    }
}

fn msg_to_ollama(m: &Message) -> serde_json::Value {
    match m.role {
        Role::System => serde_json::json!({"role": "system", "content": m.content}),
        Role::User => serde_json::json!({"role": "user", "content": m.content}),
        Role::Assistant => {
            let mut v = serde_json::json!({"role": "assistant", "content": m.content});
            if let Some(calls) = &m.tool_calls {
                v["tool_calls"] = serde_json::json!(calls
                    .iter()
                    .map(|c| serde_json::json!({
                        "function": {"name": c.name, "arguments": c.arguments}
                    }))
                    .collect::<Vec<_>>());
            }
            v
        }
        Role::Tool => serde_json::json!({
            "role": "tool",
            "content": m.content,
            "tool_name": m.name.clone().unwrap_or_default(),
        }),
    }
}

fn tool_to_ollama(t: &ToolSpec) -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": t.name,
            "description": t.description,
            "parameters": t.parameters,
        }
    })
}

fn parse_ollama_tools(resp: &serde_json::Value) -> Vec<ToolCall> {
    let mut out = Vec::new();
    if let Some(calls) = resp["message"]["tool_calls"].as_array() {
        for c in calls {
            let name = c["function"]["name"].as_str().unwrap_or("").to_string();
            if name.is_empty() { continue; }
            out.push(ToolCall {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                arguments: c["function"]["arguments"].clone(),
            });
        }
    }
    out
}

#[async_trait]
impl ModelAdapter for OllamaAdapter {
    fn provider(&self) -> &str { "ollama" }
    fn capabilities(&self) -> &ModelCapabilities { &self.caps }

    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse> {
        let messages: Vec<_> = req.messages.iter().map(msg_to_ollama).collect();
        let body = serde_json::json!({
            "model": &self.model,
            "messages": messages,
            "stream": false,
            // Модели с «размышлением» (qwen3.5 и подобные) иначе тратят весь
            // бюджет токенов на thinking и возвращают пустой content.
            "think": false,
            "options": {
                "temperature": req.temperature,
                "num_predict": req.max_tokens,
            },
            "tools": if self.caps.native_tool_calls && !req.tools.is_empty() {
                serde_json::json!(req.tools.iter().map(tool_to_ollama).collect::<Vec<_>>())
            } else {
                serde_json::Value::Null
            }
        });

        let resp = self.client
            .post(format!("{}/api/chat", self.base_url))
            .json(&body)
            .send()
            .await
            .map_err(CovenError::Http)?;

        // Ollama кладёт причину в тело ответа ({"error": "model 'x' not found"}),
        // поэтому status-ошибку дополняем этим текстом — иначе в UI видно только «Ошибка».
        let status = resp.status();
        if !status.is_success() {
            let raw = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| v["error"].as_str().map(str::to_string))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| raw.trim().to_string());
            return Err(CovenError::Model(format!(
                "Ollama ({}) ответил {}: {}",
                self.base_url,
                status.as_u16(),
                if detail.is_empty() { "пустой ответ" } else { detail.as_str() }
            )));
        }

        let resp = resp
            .json::<serde_json::Value>()
            .await
            .map_err(CovenError::Http)?;

        let mut content = resp["message"]["content"].as_str().unwrap_or("").to_string();
        let mut tool_calls = parse_ollama_tools(&resp);

        if tool_calls.is_empty() {
            let (c, t) = crate::text_tools::extract_tool_calls_from_text(&content);
            if !t.is_empty() {
                content = c;
                tool_calls = t;
            }
        }

        Ok(CompletionResponse {
            content,
            tool_calls,
            tokens_in: resp["prompt_eval_count"].as_u64().unwrap_or(0) as usize,
            tokens_out: resp["eval_count"].as_u64().unwrap_or(0) as usize,
            finish_reason: resp["done_reason"].as_str().unwrap_or("stop").into(),
        })
    }
}