use anyhow::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use uuid::Uuid;

pub struct ModelRow {
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    pub base_url: Option<String>,
    pub api_key_encrypted: Option<String>,
    pub model_id: String,
    pub capabilities_json: String,
    pub params_json: String,
}

pub struct GraphRow {
    pub id: Uuid,
    pub name: String,
    pub data_json: String,
}

pub struct ChatRow {
    pub id: Uuid,
    pub title: String,
    pub graph_id: Uuid,
    pub project_id: Option<Uuid>,
    pub mode: String,
    pub language: String,
}


pub struct MessageRow {
    pub id: Uuid,
    pub chat_id: Uuid,
    pub role: String,
    pub agent_id: Option<String>,
    pub content: String,
    pub tool_calls_json: Option<String>,
    pub created_at: String,
}

/// Проект: рабочая папка + настройки, которые наследуют все его чаты.
pub struct ProjectRow {
    pub id: Uuid,
    pub name: String,
    pub workspace_path: String,
    pub model_id: Option<Uuid>,
    pub permission_mode: String,
    pub git_enabled: bool,
    pub auto_check: bool,
    pub run_command: Option<String>,
    pub check_command: Option<String>,
    pub instructions: String,
}

/// Свой инструмент пользователя: shell-команда + JSON-схема аргументов.
pub struct CustomToolRow {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub parameters_json: String,
    pub command: String,
    pub enabled: bool,
}


pub async fn open(path: impl AsRef<Path>) -> Result<SqlitePool> {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

async fn migrate(pool: &SqlitePool) -> Result<()> {
    let stmts = [
        r#"CREATE TABLE IF NOT EXISTS settings (
            k TEXT PRIMARY KEY,
            v TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS models (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            provider TEXT NOT NULL,
            base_url TEXT,
            api_key_encrypted TEXT,
            model_id TEXT NOT NULL,
            capabilities_json TEXT NOT NULL,
            params_json TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS chats (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            graph_id TEXT NOT NULL,
            mode TEXT NOT NULL DEFAULT 'ask',
            language TEXT NOT NULL DEFAULT 'ru',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS messages (
            id TEXT PRIMARY KEY,
            chat_id TEXT NOT NULL,
            role TEXT NOT NULL,
            agent_id TEXT,
            content TEXT NOT NULL,
            tool_calls_json TEXT,
            created_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS skills (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL,
            instructions TEXT NOT NULL,
            created_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS graphs (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            data_json TEXT NOT NULL,
            version INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            workspace_path TEXT NOT NULL,
            model_id TEXT,
            permission_mode TEXT NOT NULL DEFAULT 'ask',
            git_enabled INTEGER NOT NULL DEFAULT 1,
            auto_check INTEGER NOT NULL DEFAULT 1,
            run_command TEXT,
            instructions TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );"#,
        r#"CREATE TABLE IF NOT EXISTS custom_tools (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            description TEXT NOT NULL,
            parameters_json TEXT NOT NULL,
            command TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );"#,
    ];
    for s in stmts {
        sqlx::query(s).execute(pool).await?;
    }
    // Чаты привязываются к проекту; колонка добавляется миграцией для старых баз.
    ensure_column(pool, "chats", "project_id", "project_id TEXT").await?;
    // Команда проверки проекта (сборка/тесты) — тоже миграцией.
    ensure_column(pool, "projects", "check_command", "check_command TEXT").await?;
    // Скиллы с auto_apply=1 подмешиваются всем агентам автоматически.
    ensure_column(pool, "skills", "auto_apply", "auto_apply INTEGER NOT NULL DEFAULT 0").await?;
    Ok(())
}

/// Добавляет колонку, если её ещё нет (SQLite не умеет ADD COLUMN IF NOT EXISTS).
async fn ensure_column(pool: &SqlitePool, table: &str, column: &str, ddl: &str) -> Result<()> {
    let rows = sqlx::query(&format!("PRAGMA table_info({table})"))
        .fetch_all(pool)
        .await?;
    let exists = rows
        .iter()
        .any(|r| r.get::<String, _>("name") == column);
    if !exists {
        sqlx::query(&format!("ALTER TABLE {table} ADD COLUMN {ddl}"))
            .execute(pool)
            .await?;
    }
    Ok(())
}


// ---------- Settings ----------
pub async fn load_settings(pool: &SqlitePool) -> Result<crate::state::AppSettings> {
    let rows = sqlx::query("SELECT k, v FROM settings")
        .fetch_all(pool)
        .await?;
    let mut s = crate::state::AppSettings::default();
    for r in rows {
        let k: String = r.get("k");
        let v: String = r.get("v");
        match k.as_str() {
            "language" => s.language = v,
            "permission_mode" => s.permission_mode = v,
            "emergency_hotkey" => s.emergency_hotkey = v,
            "default_workspace" => s.default_workspace = v,
            "default_model_id" => s.default_model_id = Some(v).filter(|x| !x.is_empty()),
            "auto_subagents" => s.auto_subagents = v != "0" && v != "false",
            "auto_review" => s.auto_review = v != "0" && v != "false",
            _ => {}
        }
    }
    Ok(s)
}

pub async fn save_settings(pool: &SqlitePool, s: &crate::state::AppSettings) -> Result<()> {
    let default_model = s.default_model_id.clone().unwrap_or_default();
    let auto_subagents = if s.auto_subagents { "1" } else { "0" };
    let auto_review = if s.auto_review { "1" } else { "0" };
    let pairs = [
        ("language", s.language.as_str()),
        ("permission_mode", s.permission_mode.as_str()),
        ("emergency_hotkey", s.emergency_hotkey.as_str()),
        ("default_workspace", s.default_workspace.as_str()),
        ("default_model_id", default_model.as_str()),
        ("auto_subagents", auto_subagents),
        ("auto_review", auto_review),
    ];
    for (k, v) in pairs {
        sqlx::query("INSERT INTO settings (k, v) VALUES (?, ?) \
                     ON CONFLICT(k) DO UPDATE SET v = excluded.v")
            .bind(k)
            .bind(v)
            .execute(pool)
            .await?;
    }
    Ok(())
}

// ---------- Models ----------
pub async fn list_models(pool: &SqlitePool) -> Result<Vec<ModelRow>> {
    let rows = sqlx::query(
        "SELECT id, name, provider, base_url, api_key_encrypted, model_id, \
                capabilities_json, params_json FROM models WHERE enabled = 1",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ModelRow {
            id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
            name: r.get("name"),
            provider: r.get("provider"),
            base_url: r.get("base_url"),
            api_key_encrypted: r.get("api_key_encrypted"),
            model_id: r.get("model_id"),
            capabilities_json: r.get("capabilities_json"),
            params_json: r.get("params_json"),
        })
        .collect())
}

pub async fn insert_model(
    pool: &SqlitePool,
    name: &str,
    provider: &str,
    base_url: Option<&str>,
    api_key: Option<&str>,
    model_id: &str,
    capabilities_json: &str,
    params_json: &str,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO models (id, name, provider, base_url, api_key_encrypted, model_id, \
                              capabilities_json, params_json, enabled, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?)",
    )
    .bind(id.to_string())
    .bind(name)
    .bind(provider)
    .bind(base_url)
    .bind(api_key)
    .bind(model_id)
    .bind(capabilities_json)
    .bind(params_json)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn delete_model(pool: &SqlitePool, id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM models WHERE id = ?")
        .bind(id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

// ---------- Graphs ----------
pub async fn list_graphs(pool: &SqlitePool) -> Result<Vec<GraphRow>> {
    let rows = sqlx::query("SELECT id, name, data_json FROM graphs")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| GraphRow {
            id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
            name: r.get("name"),
            data_json: r.get("data_json"),
        })
        .collect())
}

pub async fn upsert_graph(pool: &SqlitePool, id: Uuid, name: &str, data_json: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO graphs (id, name, data_json, version, created_at) \
         VALUES (?, ?, ?, 1, ?) \
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, data_json = excluded.data_json, \
                                       version = version + 1",
    )
    .bind(id.to_string())
    .bind(name)
    .bind(data_json)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    Ok(())
}

// ---------- Chats ----------
pub async fn create_chat(
    pool: &SqlitePool,
    title: &str,
    graph_id: Uuid,
    language: &str,
    project_id: Option<Uuid>,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO chats (id, title, graph_id, project_id, mode, language, created_at, updated_at) \
         VALUES (?, ?, ?, ?, 'ask', ?, ?, ?)",
    )
    .bind(id.to_string())
    .bind(title)
    .bind(graph_id.to_string())
    .bind(project_id.map(|p| p.to_string()))
    .bind(language)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn list_chats(pool: &SqlitePool) -> Result<Vec<ChatRow>> {
    let rows = sqlx::query(
        "SELECT id, title, graph_id, project_id, mode, language FROM chats ORDER BY updated_at DESC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ChatRow {
            id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
            title: r.get("title"),
            graph_id: Uuid::parse_str(&r.get::<String, _>("graph_id"))
                .unwrap_or_else(|_| Uuid::new_v4()),
            project_id: r
                .get::<Option<String>, _>("project_id")
                .and_then(|s| Uuid::parse_str(&s).ok()),
            mode: r.get("mode"),
            language: r.get("language"),
        })
        .collect())
}

/// Какой проект у чата (None — «быстрый» чат без проекта).
pub async fn chat_project(pool: &SqlitePool, chat_id: Uuid) -> Result<Option<Uuid>> {
    let row = sqlx::query("SELECT project_id FROM chats WHERE id = ?")
        .bind(chat_id.to_string())
        .fetch_optional(pool)
        .await?;
    Ok(row
        .and_then(|r| r.get::<Option<String>, _>("project_id"))
        .and_then(|s| Uuid::parse_str(&s).ok()))
}

pub async fn append_message(
    pool: &SqlitePool,
    chat_id: Uuid,
    role: &str,
    agent_id: Option<&str>,
    content: &str,
    tool_calls_json: Option<&str>,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO messages (id, chat_id, role, agent_id, content, tool_calls_json, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id.to_string())
    .bind(chat_id.to_string())
    .bind(role)
    .bind(agent_id)
    .bind(content)
    .bind(tool_calls_json)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    sqlx::query("UPDATE chats SET updated_at = ? WHERE id = ?")
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(chat_id.to_string())
        .execute(pool)
        .await?;
    Ok(id)
}

pub async fn list_messages(pool: &SqlitePool, chat_id: Uuid) -> Result<Vec<MessageRow>> {
    let rows = sqlx::query(
        "SELECT id, chat_id, role, agent_id, content, tool_calls_json, created_at \
         FROM messages WHERE chat_id = ? ORDER BY created_at ASC",
    )
    .bind(chat_id.to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| MessageRow {
            id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
            chat_id,
            role: r.get("role"),
            agent_id: r.get("agent_id"),
            content: r.get("content"),
            tool_calls_json: r.get("tool_calls_json"),
            created_at: r.get("created_at"),
        })
        .collect())
}
pub struct SkillRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub auto_apply: bool,
}

pub async fn list_skills(pool: &SqlitePool) -> Result<Vec<SkillRow>> {
    let rows = sqlx::query(
        "SELECT id, name, description, instructions, auto_apply FROM skills ORDER BY created_at DESC",
    )
    .fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| SkillRow {
        id: r.get("id"), name: r.get("name"), description: r.get("description"),
        instructions: r.get("instructions"), auto_apply: r.get::<i64, _>("auto_apply") != 0,
    }).collect())
}

pub async fn insert_skill(
    pool: &SqlitePool,
    name: &str,
    description: &str,
    instructions: &str,
    auto_apply: bool,
) -> Result<String> {
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO skills (id, name, description, instructions, auto_apply, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id).bind(name).bind(description).bind(instructions)
    .bind(auto_apply as i64)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool).await?;
    Ok(id)
}

pub async fn set_skill_auto_apply(pool: &SqlitePool, id: &str, auto_apply: bool) -> Result<()> {
    sqlx::query("UPDATE skills SET auto_apply = ? WHERE id = ?")
        .bind(auto_apply as i64)
        .bind(id)
        .execute(pool).await?;
    Ok(())
}

pub async fn count_skills(pool: &SqlitePool) -> Result<i64> {
    let row = sqlx::query("SELECT COUNT(*) AS n FROM skills")
        .fetch_one(pool).await?;
    Ok(row.get::<i64, _>("n"))
}

pub async fn delete_skill(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM skills WHERE id = ?").bind(id).execute(pool).await?;
    Ok(())
}

// ---------- Projects ----------

const PROJECT_COLUMNS: &str = "id, name, workspace_path, model_id, permission_mode, \
                               git_enabled, auto_check, run_command, check_command, instructions";

fn project_from_row(r: &sqlx::sqlite::SqliteRow) -> ProjectRow {
    ProjectRow {
        id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
        name: r.get("name"),
        workspace_path: r.get("workspace_path"),
        model_id: r
            .get::<Option<String>, _>("model_id")
            .and_then(|s| Uuid::parse_str(&s).ok()),
        permission_mode: r.get("permission_mode"),
        git_enabled: r.get::<i64, _>("git_enabled") != 0,
        auto_check: r.get::<i64, _>("auto_check") != 0,
        run_command: r.get("run_command"),
        check_command: r.get("check_command"),
        instructions: r.get::<Option<String>, _>("instructions").unwrap_or_default(),
    }
}

pub async fn list_projects(pool: &SqlitePool) -> Result<Vec<ProjectRow>> {
    let rows = sqlx::query(&format!(
        "SELECT {PROJECT_COLUMNS} FROM projects ORDER BY created_at ASC"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(project_from_row).collect())
}

pub async fn get_project(pool: &SqlitePool, id: Uuid) -> Result<Option<ProjectRow>> {
    let row = sqlx::query(&format!(
        "SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ?"
    ))
    .bind(id.to_string())
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(project_from_row))
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_project(
    pool: &SqlitePool,
    name: &str,
    workspace_path: &str,
    model_id: Option<&str>,
    permission_mode: &str,
    git_enabled: bool,
    auto_check: bool,
    run_command: Option<&str>,
    check_command: Option<&str>,
    instructions: &str,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO projects (id, name, workspace_path, model_id, permission_mode, \
                               git_enabled, auto_check, run_command, check_command, instructions, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id.to_string())
    .bind(name)
    .bind(workspace_path)
    .bind(model_id)
    .bind(permission_mode)
    .bind(git_enabled as i64)
    .bind(auto_check as i64)
    .bind(run_command)
    .bind(check_command)
    .bind(instructions)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
pub async fn update_project(
    pool: &SqlitePool,
    id: Uuid,
    name: &str,
    workspace_path: &str,
    model_id: Option<&str>,
    permission_mode: &str,
    git_enabled: bool,
    auto_check: bool,
    run_command: Option<&str>,
    check_command: Option<&str>,
    instructions: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE projects SET name = ?, workspace_path = ?, model_id = ?, permission_mode = ?, \
                             git_enabled = ?, auto_check = ?, run_command = ?, check_command = ?, instructions = ? \
         WHERE id = ?",
    )
    .bind(name)
    .bind(workspace_path)
    .bind(model_id)
    .bind(permission_mode)
    .bind(git_enabled as i64)
    .bind(auto_check as i64)
    .bind(run_command)
    .bind(check_command)
    .bind(instructions)
    .bind(id.to_string())
    .execute(pool)
    .await?;
    Ok(())
}

/// Удаляет проект. Чаты не удаляем — они остаются как «быстрые» (без проекта).
pub async fn delete_project(pool: &SqlitePool, id: Uuid) -> Result<()> {
    sqlx::query("UPDATE chats SET project_id = NULL WHERE project_id = ?")
        .bind(id.to_string())
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM projects WHERE id = ?")
        .bind(id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

// ---------- Свои инструменты (custom tools) ----------

fn custom_tool_from_row(r: &sqlx::sqlite::SqliteRow) -> CustomToolRow {
    CustomToolRow {
        id: Uuid::parse_str(&r.get::<String, _>("id")).unwrap_or_else(|_| Uuid::new_v4()),
        name: r.get("name"),
        description: r.get("description"),
        parameters_json: r.get("parameters_json"),
        command: r.get("command"),
        enabled: r.get::<i64, _>("enabled") != 0,
    }
}

pub async fn list_custom_tools(pool: &SqlitePool) -> Result<Vec<CustomToolRow>> {
    let rows = sqlx::query(
        "SELECT id, name, description, parameters_json, command, enabled \
         FROM custom_tools ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(custom_tool_from_row).collect())
}

pub async fn insert_custom_tool(
    pool: &SqlitePool,
    name: &str,
    description: &str,
    parameters_json: &str,
    command: &str,
) -> Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO custom_tools (id, name, description, parameters_json, command, enabled, created_at) \
         VALUES (?, ?, ?, ?, ?, 1, ?)",
    )
    .bind(id.to_string())
    .bind(name)
    .bind(description)
    .bind(parameters_json)
    .bind(command)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn delete_custom_tool(pool: &SqlitePool, id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM custom_tools WHERE id = ?")
        .bind(id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_custom_tool_enabled(pool: &SqlitePool, id: Uuid, enabled: bool) -> Result<()> {
    sqlx::query("UPDATE custom_tools SET enabled = ? WHERE id = ?")
        .bind(enabled as i64)
        .bind(id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_custom_tool(pool: &SqlitePool, id: Uuid) -> Result<Option<CustomToolRow>> {
    let row = sqlx::query(
        "SELECT id, name, description, parameters_json, command, enabled \
         FROM custom_tools WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(custom_tool_from_row))
}
