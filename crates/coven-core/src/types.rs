use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCapabilities {
    pub native_tool_calls: bool,
    pub json_mode: bool,
    pub vision: bool,
    pub streaming: bool,
    pub context_size: usize,
    pub max_output_tokens: usize,
}

impl Default for ModelCapabilities {
    fn default() -> Self {
        Self {
            native_tool_calls: false,
            json_mode: false,
            vision: false,
            streaming: true,
            context_size: 8192,
            max_output_tokens: 2048,
        }
    }
}

impl ModelCapabilities {
    pub fn vision_capable() -> Self {
        Self { vision: true, ..Default::default() }
    }
    pub fn modern_api() -> Self {
        Self {
            native_tool_calls: true,
            json_mode: true,
            vision: true,
            streaming: true,
            context_size: 128_000,
            max_output_tokens: 16_384,
        }
    }
    pub fn local_small() -> Self {
        Self {
            native_tool_calls: false,
            json_mode: true,
            vision: false,
            streaming: true,
            context_size: 8_192,
            max_output_tokens: 2_048,
        }
    }
    /// Локальная кодовая модель уровня Qwen2.5/3 Coder в LM Studio.
    pub fn local_coder() -> Self {
        Self {
            native_tool_calls: true,
            json_mode: true,
            vision: false,
            streaming: true,
            context_size: 32_768,
            max_output_tokens: 8_192,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self { role: Role::System, content: content.into(), tool_calls: None, tool_call_id: None, name: None }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self { role: Role::User, content: content.into(), tool_calls: None, tool_call_id: None, name: None }
    }
    pub fn assistant(content: impl Into<String>, tool_calls: Option<Vec<ToolCall>>) -> Self {
        Self { role: Role::Assistant, content: content.into(), tool_calls, tool_call_id: None, name: None }
    }
    pub fn tool(content: impl Into<String>, call_id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: content.into(),
            tool_calls: None,
            tool_call_id: Some(call_id.into()),
            name: Some(name.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    pub temperature: f32,
    pub max_tokens: Option<usize>,
    pub stream: bool,
}

impl CompletionRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            messages,
            tools: Vec::new(),
            temperature: 0.7,
            max_tokens: None,
            stream: false,
        }
    }
    pub fn with_tools(mut self, tools: Vec<ToolSpec>) -> Self { self.tools = tools; self }
    pub fn with_temperature(mut self, t: f32) -> Self { self.temperature = t; self }
}

#[derive(Debug, Clone)]
pub struct CompletionResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub tokens_in: usize,
    pub tokens_out: usize,
    pub finish_reason: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DangerLevel {
    Safe,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PermissionDecision {
    Approved,
    Denied,
    AskUser,
}