pub mod anthropic;
pub mod ollama;
pub mod openai_compat;
pub mod text_tools;

pub use anthropic::AnthropicAdapter;
pub use ollama::OllamaAdapter;
pub use openai_compat::OpenAiCompatAdapter;
pub use text_tools::extract_tool_calls_from_text;

/// На Windows `localhost` резолвится сначала в `::1`, а локальные серверы
/// (Ollama, LM Studio) слушают `127.0.0.1`. reqwest не перебирает адреса,
/// поэтому запрос падал с «connection refused». Подменяем хост на IPv4.
pub fn normalize_base_url(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("http://localhost") {
        return format!("http://127.0.0.1{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("https://localhost") {
        return format!("https://127.0.0.1{rest}");
    }
    trimmed.to_string()
}