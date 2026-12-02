use crate::state::AppState;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

#[derive(Serialize)]
pub struct LessonInfo {
    pub id: String,
    pub context: String,
    pub mistake: String,
    pub correct_action: String,
    pub hits: i64,
}

#[derive(Serialize)]
pub struct FactInfo {
    pub id: String,
    pub agent_id: Option<String>,
    pub kind: String,
    pub content: String,
    pub importance: f64,
}

#[tauri::command]
pub async fn list_lessons(state: State<'_, Arc<AppState>>) -> Result<Vec<LessonInfo>, String> {
    let rows = state.memory.all_lessons().await.map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|l| LessonInfo {
            id: l.id,
            context: l.context,
            mistake: l.mistake,
            correct_action: l.correct_action,
            hits: l.hits,
        })
        .collect())
}

#[tauri::command]
pub async fn forget_lesson(
    state: State<'_, Arc<AppState>>,
    lesson_id: String,
) -> Result<(), String> {
    state.memory.forget_lesson(&lesson_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_facts(state: State<'_, Arc<AppState>>) -> Result<Vec<FactInfo>, String> {
    let rows = state.memory.facts_for_agent(None, 200).await.map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|f| FactInfo {
            id: f.id,
            agent_id: f.agent_id,
            kind: f.kind,
            content: f.content,
            importance: f.importance,
        })
        .collect())
}