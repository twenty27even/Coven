//! Живая проверка Ollama-адаптера: именно этот путь ломался из-за `localhost`
//! (на Windows он резолвится в ::1, а Ollama слушает 127.0.0.1).
//!
//! Если Ollama не запущен — тест просто пропускается.

use coven_core::{CompletionRequest, Message, ModelAdapter};
use coven_models::OllamaAdapter;

#[tokio::test]
async fn ollama_completes_through_localhost() {
    if std::net::TcpStream::connect("127.0.0.1:11434").is_err() {
        eprintln!("Ollama не запущен — тест пропущен");
        return;
    }

    // берём модель, которая реально есть в Ollama
    let body = reqwest::get("http://127.0.0.1:11434/api/tags")
        .await
        .expect("tags")
        .json::<serde_json::Value>()
        .await
        .expect("tags json");
    let model = body["models"]
        .as_array()
        .and_then(|m| m.first())
        .and_then(|m| m["name"].as_str())
        .expect("хотя бы одна модель в Ollama")
        .to_string();

    // намеренно `localhost`, как сохраняет приложение по умолчанию
    let adapter = OllamaAdapter::with_defaults("http://localhost:11434", &model);
    let req = CompletionRequest::new("test", vec![Message::user("Say one word: ok")]);

    let resp = adapter.complete(req).await.expect("Ollama должна ответить");
    assert!(
        !resp.content.trim().is_empty(),
        "пустой ответ модели {model} — вероятно, включён thinking"
    );
}
