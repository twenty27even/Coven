use async_trait::async_trait;
use coven_core::{
    DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
    CovenError,
};

fn path_arg(args: &serde_json::Value) -> Result<&str> {
    args["path"].as_str().ok_or_else(|| CovenError::Tool("missing 'path'".into()))
}

fn safe_join(workspace: &std::path::Path, rel: &str) -> Result<std::path::PathBuf> {    let _p = workspace.join(rel);
    let canon_ws = workspace.canonicalize().unwrap_or_else(|_| workspace.to_path_buf());
    // нормализуем без создания файла: идём по компонентам
    let mut out = canon_ws.clone();
    for comp in std::path::Path::new(rel).components() {
        use std::path::Component::*;
        match comp {
            Normal(s) => out.push(s),
            ParentDir => { out.pop(); }
            CurDir => {}
            RootDir | Prefix(_) => {
                return Err(CovenError::Tool(format!("absolute path not allowed: {rel}")));
            }
        }
    }
    if !out.starts_with(&canon_ws) {
        return Err(CovenError::Tool(format!("path escapes workspace: {rel}")));
    }
    Ok(out)
}

// ---------- file_read ----------
pub struct FileReadTool;
#[async_trait]
impl Tool for FileReadTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "file_read".into(),
            description: "Прочитать текстовый файл из workspace".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"path":{"type":"string","description":"путь относительно workspace"}},
                "required":["path"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.read".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let full = safe_join(&ctx.workspace_dir, path_arg(&args)?)?;
        let content = tokio::fs::read_to_string(&full).await?;
        Ok(serde_json::json!({"content": content, "size": content.len()}))
    }
}

// ---------- file_write ----------
pub struct FileWriteTool;
#[async_trait]
impl Tool for FileWriteTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "file_write".into(),
            description: "Записать текст в файл (создаёт или перезаписывает)".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "path":{"type":"string"},
                    "content":{"type":"string"},
                    "append":{"type":"boolean","default":false}
                },
                "required":["path","content"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.write".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker
            .check("fs.write", &args, DangerLevel::Medium).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("fs.write denied".into()));
        }
        let full = safe_join(&ctx.workspace_dir, path_arg(&args)?)?;
        if let Some(parent) = full.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let content = args["content"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'content'".into()))?;
        let append = args["append"].as_bool().unwrap_or(false);
        if append {
            use tokio::io::AsyncWriteExt;
            let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(&full).await?;
            f.write_all(content.as_bytes()).await?;
        } else {
            tokio::fs::write(&full, content).await?;
        }
        Ok(serde_json::json!({"ok": true, "path": full.display().to_string(), "bytes": content.len()}))
    }
}

// ---------- file_list ----------
pub struct FileListTool;
#[async_trait]
impl Tool for FileListTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "file_list".into(),
            description: "Список файлов в папке workspace".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "path":{"type":"string","default":"."},
                    "recursive":{"type":"boolean","default":false}
                }
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.read".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let rel = args["path"].as_str().unwrap_or(".");
        let full = safe_join(&ctx.workspace_dir, rel)?;
        let recursive = args["recursive"].as_bool().unwrap_or(false);
        let mut entries = Vec::new();
        list_dir(&full, &full, recursive, &mut entries, 0).await?;
        Ok(serde_json::json!({"entries": entries}))
    }
}

async fn list_dir(
    root: &std::path::Path,
    dir: &std::path::Path,
    recursive: bool,
    out: &mut Vec<serde_json::Value>,
    depth: usize,
) -> Result<()> {
    if depth > 10 { return Ok(()); }
    let mut rd = tokio::fs::read_dir(dir).await?;
    while let Some(e) = rd.next_entry().await? {
        let meta = e.metadata().await?;
        let rel = e.path().strip_prefix(root).unwrap_or(&e.path()).display().to_string();
        out.push(serde_json::json!({
            "path": rel,
            "is_dir": meta.is_dir(),
            "size": meta.len()
        }));
        if recursive && meta.is_dir() {
            Box::pin(list_dir(root, &e.path(), recursive, out, depth + 1)).await?;
        }
    }
    Ok(())
}

// ---------- file_delete ----------
pub struct FileDeleteTool;
#[async_trait]
impl Tool for FileDeleteTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "file_delete".into(),
            description: "Удалить файл (не папку)".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"path":{"type":"string"}},
                "required":["path"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.delete".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::High }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker
            .check("fs.delete", &args, DangerLevel::High).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("fs.delete denied".into()));
        }
        let full = safe_join(&ctx.workspace_dir, path_arg(&args)?)?;
        tokio::fs::remove_file(&full).await?;
        Ok(serde_json::json!({"ok": true, "path": full.display().to_string()}))
    }
}

/// Публичная обёртка над безопасным join — нужна инструментам из code_tools.
pub fn safe_join_public(
    workspace: &std::path::Path,
    rel: &str,
) -> Result<std::path::PathBuf> {
    safe_join(workspace, rel)
}