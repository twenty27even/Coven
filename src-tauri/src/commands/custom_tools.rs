use crate::state::AppState;
use async_trait::async_trait;
use coven_core::{
    DangerLevel, PermissionChecker, PermissionDecision, Result as CovenResult, ToolContext,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

#[derive(Serialize)]
pub struct CustomToolInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub parameters_json: String,
    pub command: String,
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct CustomToolInput {
    pub name: String,
    pub description: String,
    pub parameters_json: Option<String>,
    pub command: String,
}

#[tauri::command]
pub async fn list_custom_tools(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CustomToolInfo>, String> {
    let rows = crate::db::list_custom_tools(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|t| CustomToolInfo {
            id: t.id.to_string(),
            name: t.name,
            description: t.description,
            parameters_json: t.parameters_json,
            command: t.command,
            enabled: t.enabled,
        })
        .collect())
}

#[tauri::command]
pub async fn add_custom_tool(
    state: State<'_, Arc<AppState>>,
    input: CustomToolInput,
) -> Result<String, String> {
    let name = validate_name(&input.name)?;
    let command = input.command.trim();
    if command.is_empty() {
        return Err("укажите команду, которую выполнит инструмент".into());
    }
    if input.description.trim().is_empty() {
        return Err("опишите, что делает инструмент — по этому описанию агент его выбирает".into());
    }
    let params = validate_parameters(input.parameters_json.as_deref().unwrap_or(""))?;

    let id = crate::db::insert_custom_tool(
        &state.db,
        &name,
        input.description.trim(),
        &params,
        command,
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            format!("инструмент с именем «{name}» уже есть")
        } else {
            e.to_string()
        }
    })?;
    Ok(id.to_string())
}

#[tauri::command]
pub async fn delete_custom_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<(), String> {
    let id = Uuid::parse_str(&tool_id).map_err(|e| e.to_string())?;
    crate::db::delete_custom_tool(&state.db, id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_custom_tool_enabled(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    enabled: bool,
) -> Result<(), String> {
    let id = Uuid::parse_str(&tool_id).map_err(|e| e.to_string())?;
    crate::db::set_custom_tool_enabled(&state.db, id, enabled)
        .await
        .map_err(|e| e.to_string())
}

/// Проверка инструмента из настроек: запускает команду с тестовыми аргументами
/// и показывает, что она вернула. Позволяет убедиться, что инструмент рабочий,
/// до того как агент начнёт им пользоваться.
#[tauri::command]
pub async fn test_custom_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    args_json: Option<String>,
) -> Result<String, String> {
    let id = Uuid::parse_str(&tool_id).map_err(|e| e.to_string())?;
    let tool = crate::db::get_custom_tool(&state.db, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "инструмент не найден".to_string())?;

    let args: serde_json::Value = match args_json.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => serde_json::from_str(s)
            .map_err(|e| format!("аргументы: невалидный JSON ({e})"))?,
        _ => serde_json::json!({}),
    };

    let params = serde_json::from_str(&tool.parameters_json)
        .unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}));
    let command = coven_tools::custom_tool::CommandTool {
        name: tool.name.clone(),
        description: tool.description.clone(),
        parameters: params,
        command: tool.command.clone(),
    };

    let ctx = ToolContext {
        chat_id: Uuid::nil(),
        agent_id: None,
        workspace_dir: state.workspace.clone(),
        permission_checker: Arc::new(AllowAll),
        cancellation: tokio_util::sync::CancellationToken::new(),
        events: None,
    };
    let result = coven_core::Tool::execute(&command, args, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
}

struct AllowAll;

#[async_trait]
impl PermissionChecker for AllowAll {
    async fn check(
        &self,
        _action: &str,
        _payload: &serde_json::Value,
        _danger: DangerLevel,
    ) -> CovenResult<PermissionDecision> {
        Ok(PermissionDecision::Approved)
    }
}

fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("укажите имя инструмента".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("в имени допустимы только латиница, цифры, «_» и «-»".into());
    }
    Ok(name.to_string())
}

/// Параметры инструмента — JSON Schema; пустая строка означает «без параметров».
fn validate_parameters(raw: &str) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(r#"{"type":"object","properties":{}}"#.to_string());
    }
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("параметры: невалидный JSON ({e})"))?;
    if !value.is_object() {
        return Err("параметры должны быть JSON-объектом (JSON Schema)".into());
    }
    Ok(serde_json::to_string_pretty(&value).unwrap_or_else(|_| raw.to_string()))
}
