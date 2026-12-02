use crate::state::AppState;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

#[derive(Serialize)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub auto_apply: bool,
}

#[tauri::command]
pub async fn list_skills(state: State<'_, Arc<AppState>>) -> Result<Vec<SkillInfo>, String> {
    let rows = crate::db::list_skills(&state.db).await.map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|r| SkillInfo {
        id: r.id,
        name: r.name,
        description: r.description,
        instructions: r.instructions,
        auto_apply: r.auto_apply,
    }).collect())
}

#[tauri::command]
pub async fn add_skill(
    state: State<'_, Arc<AppState>>,
    name: String,
    description: String,
    instructions: String,
    auto_apply: Option<bool>,
) -> Result<String, String> {
    crate::db::insert_skill(
        &state.db,
        &name,
        &description,
        &instructions,
        auto_apply.unwrap_or(true),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_skill_auto_apply(
    state: State<'_, Arc<AppState>>,
    skill_id: String,
    auto_apply: bool,
) -> Result<(), String> {
    crate::db::set_skill_auto_apply(&state.db, &skill_id, auto_apply)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_skill(state: State<'_, Arc<AppState>>, skill_id: String) -> Result<(), String> {
    crate::db::delete_skill(&state.db, &skill_id).await.map_err(|e| e.to_string())
}
