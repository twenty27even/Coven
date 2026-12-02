use crate::state::{AppSettings, AppState};
use coven_permissions::PermissionMode;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, Arc<AppState>>,
    settings: AppSettings,
) -> Result<(), String> {
    crate::db::save_settings(&state.db, &settings)
        .await
        .map_err(|e| e.to_string())?;
    // Режим спрашивания применяем сразу, не дожидаясь следующего сообщения.
    let mode = match settings.permission_mode.as_str() {
        "auto" => PermissionMode::Auto,
        "readonly" => PermissionMode::ReadOnly,
        "custom" => PermissionMode::Custom,
        _ => PermissionMode::Ask,
    };
    state.permission_manager.set_mode(mode).await;
    *state.settings.write().await = settings;
    Ok(())
}