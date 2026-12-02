use async_trait::async_trait;
use coven_core::{
    CompletionRequest, CompletionResponse, CovenError, Message, ModelAdapter,
    ModelCapabilities, Result, Role, ToolCall, ToolSpec,
};
use reqwest::Client;

/// Универсальный адаптер для OpenAI-совместимых API: OpenAI, DeepSeek,
/// OpenRouter, LM Studio, llama.cpp, vLLM и т.п.
///
/// Особенности, важные для локальных моделей (Qwen Coder в LM Studio):
/// - параметры генерации (temperature/top_p/max_tokens/context) берутся из
///   `params_json` модели, а не только из запроса;
/// - если сервер не поддерживает `tools`, запрос автоматически повторяется без
///   них, а вызовы инструментов достаются из текста;
/// - текстовый формат `{"tool": ...}` понимают даже модели без function calling.
pub struct OpenAiCompatAdapter {
    client: Client,
    base_url: String,
    api_key: Option<String>,
    model: String,
    caps: ModelCapabilities,
    params: serde_json::Value,
}

impl OpenAiCompatAdapter {
    pub fn new(
        base_url: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
        caps: ModelCapabilities,
    ) -> Self {
        Self::with_params(base_url, api_key, model, caps, serde_json::json!({}))
    }

    pub fn with_params(
        base_url: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
        caps: ModelCapabilities,
        params: serde_json::Value,
    ) -> Self {
        Self {
            client: Client::builder()
                // Локальные модели могут долго «думать» над большим файлом.
                .timeout(std::time::Duration::from_secs(600))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url: crate::normalize_base_url(&base_url.into()),
            api_key,
            model: model.into(),
            caps,
            params,
        }
    }
    pub fn openai(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new("https://api.openai.com/v1", Some(api_key.into()), model,
                  ModelCapabilities::modern_api())
    }
    pub fn lmstudio(model: impl Into<String>) -> Self {
        Self::new("http://localhost:1234/v1", None, model, ModelCapabilities::local_coder())
    }
    pub fn openrouter(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new("https://openrouter.ai/api/v1", Some(api_key.into()), model,
                  ModelCapabilities::default())
    }
    pub fn deepseek(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new("https://api.deepseek.com/v1", Some(api_key.into()), model,
                  ModelCapabilities::modern_api())
    }

    fn build_body(&self, req: &CompletionRequest, include_tools: bool) -> serde_json::Value {
        let mut body = serde_json::Map::new();

        // Пользовательские параметры (temperature, top_p, repeat_penalty, seed,
        // context_length и любые другие поля, которые понимает сервер).
        if let Some(extra) = self.params.as_object() {
            for (k, v) in extra {
                // Не даём params сломать обязательные поля.
                if matches!(
                    k.as_str(),
                    "model" | "messages" | "tools" | "stream" | "tool_choice"
                ) {
                    continue;
                }
                body.insert(k.clone(), v.clone());
            }
        }

        let messages: Vec<_> = req.messages.iter().map(msg_to_openai).collect();
        body.insert("model".into(), serde_json::json!(&self.model));
        body.insert("messages".into(), serde_json::json!(messages));
        body.insert("stream".into(), serde_json::json!(false));

        // Температуру из запроса уважаем, но params_json может её переопределить.
        if !body.contains_key("temperature") {
            body.insert("temperature".into(), serde_json::json!(req.temperature));
        }
        if let Some(mt) = req.max_tokens {
            if !body.contains_key("max_tokens") && !body.contains_key("max_completion_tokens") {
                body.insert("max_tokens".into(), serde_json::json!(mt));
            }
        }

        if include_tools && self.caps.native_tool_calls && !req.tools.is_empty() {
            body.insert(
                "tools".into(),
                serde_json::json!(req.tools.iter().map(tool_to_openai).collect::<Vec<_>>()),
            );
        }

        serde_json::Value::Object(body)
    }

    async fn post(&self, body: &serde_json::Value) -> Result<reqwest::Response> {
        let mut rb = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .json(body);
        if let Some(k) = &self.api_key {
            if !k.trim().is_empty() {
                rb = rb.bearer_auth(k);
            }
        }
        rb.send().await.map_err(CovenError::Http)
    }
}

fn msg_to_openai(m: &Message) -> serde_json::Value {
    let role = match m.role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    };
    let mut v = serde_json::json!({"role": role, "content": m.content});
    if let Some(calls) = &m.tool_calls {
        v["tool_calls"] = serde_json::json!(calls
            .iter()
            .map(|c| serde_json::json!({
                "id": c.id,
                "type": "function",
                "function": {
                    "name": c.name,
                    "arguments": serde_json::to_string(&c.arguments).unwrap_or_default()
                }
            }))
            .collect::<Vec<_>>());
    }
    if let Some(id) = &m.tool_call_id { v["tool_call_id"] = serde_json::json!(id); }
    if let Some(n) = &m.name { v["name"] = serde_json::json!(n); }
    v
}

fn tool_to_openai(t: &ToolSpec) -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": { "name": t.name, "description": t.description, "parameters": t.parameters }
    })
}

fn parse_openai_tools(msg: &serde_json::Value) -> Vec<ToolCall> {
    let mut out = Vec::new();
    if let Some(calls) = msg["tool_calls"].as_array() {
        for c in calls {
            let name = c["function"]["name"].as_str().unwrap_or("").to_string();
            if name.is_empty() { continue; }
            let id = c["id"].as_str().unwrap_or("").to_string();
            let args = &c["function"]["arguments"];
            let arguments = if let Some(s) = args.as_str() {
                serde_json::from_str(s).unwrap_or_else(|_| serde_json::json!({}))
            } else if args.is_object() {
                args.clone()
            } else {
                serde_json::json!({})
            };
            out.push(ToolCall {
                id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id },
                name,
                arguments,
            });
        }
    }
    out
}

#[async_trait]
impl ModelAdapter for OpenAiCompatAdapter {
    fn provider(&self) -> &str { "openai-compat" }
    fn capabilities(&self) -> &ModelCapabilities { &self.caps }

    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse> {
        let mut include_tools = self.caps.native_tool_calls && !req.tools.is_empty();
        let mut body = self.build_body(&req, include_tools);
        let mut resp = self.post(&body).await?;

        // Некоторые локальные серверы (старые сборки LM Studio, llama.cpp)
        // отвечают 400/422 на поле tools. Повторяем без него и парсим текст.
        if !resp.status().is_success() && include_tools {
            let code = resp.status().as_u16();
            if matches!(code, 400 | 404 | 405 | 422 | 500) {
                include_tools = false;
                body = self.build_body(&req, false);
                resp = self.post(&body).await?;
            }
        }

        let status = resp.status();
        if !status.is_success() {
            let raw = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| {
                    v["error"]["message"]
                        .as_str()
                        .or_else(|| v["error"].as_str())
                        .map(str::to_string)
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| raw.trim().chars().take(800).collect());
            return Err(CovenError::Model(format!(
                "{} ответил {}: {}",
                self.base_url,
                status.as_u16(),
                if detail.is_empty() { "пустой ответ" } else { detail.as_str() }
            )));
        }

        let resp = resp.json::<serde_json::Value>().await.map_err(CovenError::Http)?;
        let choice = &resp["choices"][0];
        if choice.is_null() {
            let raw = serde_json::to_string(&resp).unwrap_or_default();
            return Err(CovenError::Model(format!(
                "сервер вернул ответ без choices: {}",
                raw.chars().take(500).collect::<String>()
            )));
        }
        let msg = &choice["message"];
        let mut content = match &msg["content"] {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(parts) => parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let mut tool_calls = parse_openai_tools(msg);

        // Даже если сервер заявил native tool calls, модель могла написать
        // вызов текстом. Достаём его, чтобы агент не «завис» на объяснении.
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
            tokens_in: resp["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as usize,
            tokens_out: resp["usage"]["completion_tokens"].as_u64().unwrap_or(0) as usize,
            finish_reason: choice["finish_reason"].as_str().unwrap_or("stop").into(),
        })
    }
}
