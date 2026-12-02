use crate::state::AppState;
use coven_core::{CompletionRequest, Message, ModelCapabilities};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

fn default_caps(provider: &str, model_id: &str) -> ModelCapabilities {
    let id = model_id.to_lowercase();
    match provider {
        "lmstudio" | "ollama" => ModelCapabilities::local_coder(),
        "anthropic" | "openai" | "deepseek" => ModelCapabilities::modern_api(),
        _ if id.contains("coder") || id.contains("qwen") => ModelCapabilities::local_coder(),
        _ => ModelCapabilities::default(),
    }
}

fn default_params(provider: &str) -> serde_json::Value {
    match provider {
        "lmstudio" | "ollama" => serde_json::json!({
            "temperature": 0.2,
            "top_p": 0.95,
            "repeat_penalty": 1.05
        }),
        _ => serde_json::json!({}),
    }
}

#[derive(Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub model_id: String,
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct AddModelInput {
    pub name: String,
    pub provider: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_id: String,
    pub capabilities_json: Option<String>,
    pub params_json: Option<String>,
}

#[tauri::command]
pub async fn list_models(state: State<'_, Arc<AppState>>) -> Result<Vec<ModelInfo>, String> {
    let loaded = state.models.read().await;
    Ok(loaded
        .values()
        .map(|m| ModelInfo {
            id: m.id.to_string(),
            name: m.name.clone(),
            provider: m.provider.clone(),
            model_id: m.adapter.provider().to_string(),
            enabled: true,
        })
        .collect())
}

#[tauri::command]
pub async fn add_model(
    state: State<'_, Arc<AppState>>,
    input: AddModelInput,
) -> Result<String, String> {
    let caps = input.capabilities_json.unwrap_or_else(|| {
        serde_json::to_string(&default_caps(&input.provider, &input.model_id)).unwrap()
    });
    let params = input.params_json.unwrap_or_else(|| {
        serde_json::to_string(&default_params(&input.provider)).unwrap()
    });
    let id = crate::db::insert_model(
        &state.db,
        &input.name,
        &input.provider,
        input.base_url.as_deref(),
        input.api_key.as_deref(),
        &input.model_id,
        &caps,
        &params,
    )
    .await
    .map_err(|e| e.to_string())?;
    state.reload_models().await.map_err(|e| e.to_string())?;
    Ok(id.to_string())
}

#[tauri::command]
pub async fn delete_model(
    state: State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<(), String> {
    let id = Uuid::parse_str(&model_id).map_err(|e| e.to_string())?;
    crate::db::delete_model(&state.db, id).await.map_err(|e| e.to_string())?;
    state.reload_models().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn update_model(
    state: State<'_, Arc<AppState>>,
    model_id: String,
    input: AddModelInput,
) -> Result<(), String> {
    let id = Uuid::parse_str(&model_id).map_err(|e| e.to_string())?;
    crate::db::delete_model(&state.db, id).await.map_err(|e| e.to_string())?;
    let caps = input.capabilities_json.unwrap_or_else(|| {
        serde_json::to_string(&default_caps(&input.provider, &input.model_id)).unwrap()
    });
    let params = input.params_json.unwrap_or_else(|| {
        serde_json::to_string(&default_params(&input.provider)).unwrap()
    });
    crate::db::insert_model(
        &state.db,
        &input.name,
        &input.provider,
        input.base_url.as_deref(),
        input.api_key.as_deref(),
        &input.model_id,
        &caps,
        &params,
    )
    .await
    .map_err(|e| e.to_string())?;
    state.reload_models().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn test_model(
    state: State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<String, String> {
    let id = Uuid::parse_str(&model_id).map_err(|e| e.to_string())?;
    let loaded = {
        let guard = state.models.read().await;
        guard.get(&id).cloned().ok_or_else(|| "model not loaded".to_string())?
    };
    let req = CompletionRequest::new(
        "test",
        vec![Message::user("Скажи одно слово: ок")],
    );
    let resp = loaded.adapter.complete(req).await.map_err(|e| e.to_string())?;
    Ok(resp.content)
}

#[tauri::command]
pub async fn fetch_local_models(provider: String, base_url: String) -> Result<Vec<String>, String> {
    let mut models = Vec::new();
    let client = reqwest::Client::new();
    let safe_url = base_url.replace("localhost", "127.0.0.1");

    if provider == "ollama" {
        // 1. Пытаемся через API
        let url = format!("{}/api/tags", safe_url.trim_end_matches('/'));
        if let Ok(resp) = client.get(url).send().await {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = json["models"].as_array() {
                    for m in arr {
                        if let Some(name) = m["name"].as_str() {
                            models.push(name.to_string());
                        }
                    }
                }
            }
        }
        // 2. Если API не ответил, ищем на диске
        if models.is_empty() {
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            let path = std::path::PathBuf::from(home)
                .join(".ollama").join("models").join("manifests").join("registry.ollama.ai").join("library");
            if path.exists() {
                if let Ok(entries) = std::fs::read_dir(path) {
                    for entry in entries.flatten() {
                        if let Ok(t) = entry.file_type() {
                            if t.is_dir() {
                                let name = entry.file_name().to_string_lossy().to_string();
                                if let Ok(tags) = std::fs::read_dir(entry.path()) {
                                    for tag in tags.flatten() {
                                        let tag_name = tag.file_name().to_string_lossy().to_string();
                                        models.push(format!("{}:{}", name, tag_name));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    } else if provider == "lmstudio" {
        // 1. Пытаемся через API
        let url = format!("{}/models", safe_url.trim_end_matches('/'));
        if let Ok(resp) = client.get(url).send().await {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = json["data"].as_array() {
                    for m in arr {
                        if let Some(id) = m["id"].as_str() {
                            // Embedding-модели не умеют писать код — не предлагаем.
                            if !id.to_lowercase().contains("embed") {
                                models.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
        // 2. Если API не ответил, ищем файлы .gguf на диске
        if models.is_empty() {
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            let paths = [
                std::path::PathBuf::from(&home).join(".cache").join("lm-studio").join("models"),
                std::path::PathBuf::from(&home).join("AppData").join("Local").join("LM-Studio").join("models"),
            ];
            for p in paths {
                if p.exists() {
                    if let Ok(entries) = std::fs::read_dir(p) {
                        for entry in entries.flatten() {
                            if let Ok(t) = entry.file_type() {
                                if t.is_file() && entry.file_name().to_string_lossy().ends_with(".gguf") {
                                    models.push(entry.file_name().to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    models.sort();
    models.dedup();
    Ok(models)
}

/// Быстрое подключение LM Studio: находит запущенный сервер, выбирает
/// Qwen/Coder-модель и добавляет её в настройки. Возвращает id модели.
#[tauri::command]
pub async fn auto_setup_lmstudio(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<String>, String> {
    state
        .auto_setup_lmstudio()
        .await
        .map(|id| id.map(|x| x.to_string()))
        .map_err(|e| e.to_string())
}