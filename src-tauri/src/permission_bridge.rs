//! Мост между PermissionManager (ядро) и UI.

use coven_core::PermissionDecision;
use coven_permissions::AskRequest;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, oneshot, Mutex};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PermissionPrompt {
    pub id: String,
    pub action: String,
    pub payload: serde_json::Value,
    pub danger: String,
}

pub type PendingMap = Arc<Mutex<HashMap<String, oneshot::Sender<PermissionDecision>>>>;

/// Принимает уже извлечённый Receiver (не через State, чтобы не тащить Arc<AppState> в Send).
pub fn spawn_bridge(
    app: AppHandle,
    mut rx: mpsc::Receiver<AskRequest>,
    pending: PendingMap,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(req) = rx.recv().await {
            let AskRequest { action, payload, danger, respond } = req;
            let id = Uuid::new_v4().to_string();
            let prompt = PermissionPrompt {
                id: id.clone(),
                action: action.clone(),
                payload,
                danger: format!("{danger:?}").to_lowercase(),
            };
            {
                let mut map = pending.lock().await;
                map.insert(id.clone(), respond);
            }
            if let Err(e) = app.emit("coven://permission-request", prompt) {
                tracing::warn!("failed to emit permission-request: {e}");
                if let Some(tx) = pending.lock().await.remove(&id) {
                    let _ = tx.send(PermissionDecision::Denied);
                }
            }
        }
    });
}

pub async fn respond(
    pending: &PendingMap,
    id: &str,
    decision: PermissionDecision,
) -> bool {
    if let Some(tx) = pending.lock().await.remove(id) {
        tx.send(decision).is_ok()
    } else {
        false
    }
}