use crate::db::ProjectRow;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

#[derive(Serialize)]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub workspace_path: String,
    pub model_id: Option<String>,
    pub permission_mode: String,
    pub git_enabled: bool,
    pub auto_check: bool,
    pub run_command: Option<String>,
    pub check_command: Option<String>,
    pub instructions: String,
    pub git_available: bool,
    pub chats_count: usize,
}

#[derive(Deserialize)]
pub struct ProjectInput {
    pub name: String,
    pub workspace_path: String,
    pub model_id: Option<String>,
    pub permission_mode: Option<String>,
    pub git_enabled: Option<bool>,
    pub auto_check: Option<bool>,
    pub run_command: Option<String>,
    pub check_command: Option<String>,
    pub instructions: Option<String>,
}

fn info(p: &ProjectRow, chats_count: usize) -> ProjectInfo {
    ProjectInfo {
        id: p.id.to_string(),
        name: p.name.clone(),
        workspace_path: p.workspace_path.clone(),
        model_id: p.model_id.map(|m| m.to_string()),
        permission_mode: p.permission_mode.clone(),
        git_enabled: p.git_enabled,
        auto_check: p.auto_check,
        run_command: p.run_command.clone(),
        check_command: p.check_command.clone(),
        instructions: p.instructions.clone(),
        git_available: coven_tools::git_tools::git_available(),
        chats_count,
    }
}

#[tauri::command]
pub async fn list_projects(state: State<'_, Arc<AppState>>) -> Result<Vec<ProjectInfo>, String> {
    let projects = crate::db::list_projects(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let chats = crate::db::list_chats(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    Ok(projects
        .iter()
        .map(|p| {
            let count = chats
                .iter()
                .filter(|c| c.project_id == Some(p.id))
                .count();
            info(p, count)
        })
        .collect())
}

#[tauri::command]
pub async fn create_project(
    state: State<'_, Arc<AppState>>,
    input: ProjectInput,
) -> Result<String, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("укажите название проекта".into());
    }
    let path = validate_workspace(&input.workspace_path).await?;
    let id = crate::db::insert_project(
        &state.db,
        name,
        &path,
        input.model_id.as_deref(),
        input.permission_mode.as_deref().unwrap_or("ask"),
        input.git_enabled.unwrap_or(true),
        input.auto_check.unwrap_or(true),
        input.run_command.as_deref(),
        input.check_command.as_deref(),
        input.instructions.as_deref().unwrap_or(""),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(id.to_string())
}

#[tauri::command]
pub async fn update_project(
    state: State<'_, Arc<AppState>>,
    project_id: String,
    input: ProjectInput,
) -> Result<(), String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err("укажите название проекта".into());
    }
    let path = validate_workspace(&input.workspace_path).await?;
    crate::db::update_project(
        &state.db,
        pid,
        name,
        &path,
        input.model_id.as_deref(),
        input.permission_mode.as_deref().unwrap_or("ask"),
        input.git_enabled.unwrap_or(true),
        input.auto_check.unwrap_or(true),
        input.run_command.as_deref(),
        input.check_command.as_deref(),
        input.instructions.as_deref().unwrap_or(""),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_project(
    state: State<'_, Arc<AppState>>,
    project_id: String,
) -> Result<(), String> {
    let pid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    crate::db::delete_project(&state.db, pid)
        .await
        .map_err(|e| e.to_string())
}

/// Проверяет папку проекта: создаёт, если её нет, и возвращает аккуратный абсолютный путь.
async fn validate_workspace(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("выберите рабочую папку проекта".into());
    }
    let path = std::path::PathBuf::from(trimmed);
    if path.exists() && !path.is_dir() {
        return Err("это файл, а не папка".into());
    }
    tokio::fs::create_dir_all(&path)
        .await
        .map_err(|e| format!("не удалось создать папку {}: {e}", path.display()))?;
    let abs = std::fs::canonicalize(&path).unwrap_or(path);
    Ok(display_path(abs))
}

/// Windows `canonicalize` возвращает путь с префиксом `\\?\` — убираем его,
/// чтобы в интерфейсе и промпте был обычный `E:\папка`.
fn display_path(p: std::path::PathBuf) -> String {
    let s = p.display().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    s
}

#[tauri::command]
pub fn git_available() -> bool {
    coven_tools::git_tools::git_available()
}
