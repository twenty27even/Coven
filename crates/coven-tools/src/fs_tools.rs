use async_trait::async_trait;
use coven_core::{
    DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
    CovenError,
};

fn path_arg(args: &serde_json::Value) -> Result<&str> {
    args["path"].as_str().ok_or_else(|| CovenError::Tool("missing 'path'".into()))
}

fn safe_join(
    workspace: &std::path::Path,
    rel: &str,
) -> Result<std::path::PathBuf> {
    use std::path::Component;

    let canon_ws = workspace.canonicalize().map_err(|e| {
        CovenError::Tool(format!("invalid workspace directory: {e}"))
    })?;

    let mut out = canon_ws.clone();

    for comp in std::path::Path::new(rel).components() {
        match comp {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() || !out.starts_with(&canon_ws) {
                    return Err(CovenError::Tool(
                        format!("path escapes workspace: {rel}")
                    ));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(CovenError::Tool(
                    format!("absolute path not allowed: {rel}")
                ));
            }
        }

        match std::fs::symlink_metadata(&out) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(CovenError::Tool(
                        format!("symbolic links are not allowed: {rel}")
                    ));
                }

                let canonical = out.canonicalize().map_err(|e| {
                    CovenError::Tool(format!("cannot resolve path: {e}"))
                })?;

                if !canonical.starts_with(&canon_ws) {
                    return Err(CovenError::Tool(
                        format!("path escapes workspace: {rel}")
                    ));
                }

                out = canonical;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(CovenError::Tool(
                    format!("cannot inspect path: {e}")
                ));
            }
        }
    }

    if !out.starts_with(&canon_ws) {
        return Err(CovenError::Tool(
            format!("path escapes workspace: {rel}")
        ));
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
        let meta = tokio::fs::symlink_metadata(e.path()).await?;
        let is_symlink = meta.file_type().is_symlink();
        let rel = e.path().strip_prefix(root).unwrap_or(&e.path()).display().to_string();
        out.push(serde_json::json!({
            "path": rel,
            "is_dir": meta.is_dir() && !is_symlink,
            "is_symlink": is_symlink,
            "size": meta.len()
        }));
        if recursive && meta.is_dir() && !is_symlink {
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
#[cfg(test)]
mod safe_join_tests {
    use super::safe_join;
    use std::path::PathBuf;

    fn test_workspace() -> PathBuf {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        let path = std::env::temp_dir()
            .join(format!("coven-safe-join-{}-{id}", std::process::id()));

        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn allows_path_inside_workspace() {
        let workspace = test_workspace();
        let result = safe_join(&workspace, "nested/file.txt");

        assert!(result.is_ok());
        assert!(result.unwrap().starts_with(&workspace));

        std::fs::remove_dir_all(workspace).unwrap();
    }

    #[test]
    fn rejects_parent_directory_escape() {
        let workspace = test_workspace();
        let result = safe_join(&workspace, "../outside.txt");

        assert!(result.is_err());

        std::fs::remove_dir_all(workspace).unwrap();
    }

    #[test]
    fn rejects_absolute_path() {
        let workspace = test_workspace();
        let absolute = std::env::temp_dir().to_string_lossy().to_string();
        let result = safe_join(&workspace, &absolute);

        assert!(result.is_err());

        std::fs::remove_dir_all(workspace).unwrap();
    }
}