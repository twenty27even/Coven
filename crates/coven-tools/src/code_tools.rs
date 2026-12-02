//! Инструменты для работы с кодом: точечная правка файла и поиск по проекту.
//! Без них агент мог только перезаписывать файл целиком — а это главный
//! источник «затёртых» правок и ошибок.

use async_trait::async_trait;
use coven_core::{CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec};

const SKIP_DIRS: [&str; 7] = ["node_modules", ".git", "target", "dist", ".coven", "build", ".next"];

// ---------- file_edit ----------
pub struct FileEditTool;
#[async_trait]
impl Tool for FileEditTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "file_edit".into(),
            description: "Точечно заменить фрагмент в файле: ищет `find` и заменяет на `replace`. \
                          Если фрагмент встречается больше одного раза — вернёт ошибку (уточните или all=true)."
                .into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "path":{"type":"string","description":"путь относительно папки проекта"},
                    "find":{"type":"string","description":"точный текст, который нужно найти"},
                    "replace":{"type":"string","description":"на что заменить"},
                    "all":{"type":"boolean","default":false,"description":"заменить все вхождения"}
                },
                "required":["path","find","replace"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.write".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Medium }

    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let decision = ctx
            .permission_checker
            .check("fs.write", &args, DangerLevel::Medium)
            .await?;
        if decision != PermissionDecision::Approved {
            return Err(CovenError::Permission("fs.write denied".into()));
        }

        let rel = args["path"]
            .as_str()
            .ok_or_else(|| CovenError::Tool("missing 'path'".into()))?;
        let find = args["find"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CovenError::Tool("missing 'find'".into()))?;
        let replace = args["replace"].as_str().unwrap_or("");
        let all = args["all"].as_bool().unwrap_or(false);

        let full = crate::fs_tools::safe_join_public(&ctx.workspace_dir, rel)?;
        let content = tokio::fs::read_to_string(&full)
            .await
            .map_err(|e| CovenError::Tool(format!("не удалось прочитать {}: {e}", full.display())))?;

        let count = content.matches(find).count();
        if count == 0 {
            return Err(CovenError::Tool(format!(
                "фрагмент не найден в {rel}. Прочитайте файл (file_read) и используйте точный текст."
            )));
        }
        if count > 1 && !all {
            return Err(CovenError::Tool(format!(
                "фрагмент встречается {count} раз — уточните его или передайте all=true"
            )));
        }

        let updated = if all {
            content.replace(find, replace)
        } else {
            content.replacen(find, replace, 1)
        };
        tokio::fs::write(&full, &updated)
            .await
            .map_err(|e| CovenError::Tool(format!("не удалось записать {}: {e}", full.display())))?;

        Ok(serde_json::json!({
            "ok": true,
            "path": full.display().to_string(),
            "replacements": if all { count } else { 1 },
            "bytes": updated.len(),
        }))
    }
}

// ---------- grep ----------
pub struct GrepTool;
#[async_trait]
impl Tool for GrepTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "grep".into(),
            description: "Поиск по файлам проекта (как grep): возвращает файл, номер строки и текст. \
                          Пропускает node_modules, .git, target, dist."
                .into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "pattern":{"type":"string","description":"что искать"},
                    "path":{"type":"string","default":".","description":"подпапка проекта"},
                    "regex":{"type":"boolean","default":false,"description":"считать pattern регулярным выражением"},
                    "max_results":{"type":"integer","default":80}
                },
                "required":["pattern"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["fs.read".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }

    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let pattern = args["pattern"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CovenError::Tool("missing 'pattern'".into()))?;
        let sub = args["path"].as_str().unwrap_or(".");
        let use_regex = args["regex"].as_bool().unwrap_or(false);
        let max = args["max_results"].as_u64().unwrap_or(80).clamp(1, 500) as usize;

        let root = crate::fs_tools::safe_join_public(&ctx.workspace_dir, sub)?;
        let re = if use_regex {
            Some(regex_lite::RegexLite::new(pattern)?)
        } else {
            None
        };

        let mut matches: Vec<serde_json::Value> = Vec::new();
        let mut scanned = 0usize;
        walk(&root, &root, pattern, re.as_ref(), max, &mut matches, &mut scanned);

        Ok(serde_json::json!({
            "matches": matches,
            "count": matches.len(),
            "scanned_files": scanned,
            "truncated": matches.len() >= max,
        }))
    }
}

fn walk(
    root: &std::path::Path,
    dir: &std::path::Path,
    pattern: &str,
    re: Option<&regex_lite::RegexLite>,
    max: usize,
    out: &mut Vec<serde_json::Value>,
    scanned: &mut usize,
) {
    if out.len() >= max || *scanned > 8000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk(root, &path, pattern, re, max, out, scanned);
            if out.len() >= max {
                return;
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let meta = entry.metadata().ok();
        if meta.as_ref().map(|m| m.len()).unwrap_or(0) > 2_000_000 {
            continue; // не читаем гигантские файлы
        }
        *scanned += 1;
        let Ok(bytes) = std::fs::read(&path) else { continue };
        if bytes.contains(&0) {
            continue; // бинарник
        }
        let text = String::from_utf8_lossy(&bytes);
        for (idx, line) in text.lines().enumerate() {
            let hit = match re {
                Some(r) => r.is_match(line),
                None => line.contains(pattern),
            };
            if hit {
                let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
                let mut shown: String = line.trim().chars().take(200).collect();
                if line.trim().chars().count() > 200 {
                    shown.push('…');
                }
                out.push(serde_json::json!({
                    "file": rel,
                    "line": idx + 1,
                    "text": shown,
                }));
                if out.len() >= max {
                    return;
                }
            }
        }
    }
}

/// Крошечная обёртка над регулярками без внешней зависимости:
/// поддерживает самые частые конструкции, иначе ищет буквально.
pub mod regex_lite {
    use coven_core::{CovenError, Result};

    pub struct RegexLite {
        raw: String,
    }

    impl RegexLite {
        pub fn new(pattern: &str) -> Result<Self> {
            if pattern.is_empty() {
                return Err(CovenError::Tool("пустое регулярное выражение".into()));
            }
            Ok(Self { raw: pattern.to_string() })
        }

        pub fn is_match(&self, text: &str) -> bool {
            if let Some(inner) = self.raw.strip_prefix('^') {
                let inner = inner.strip_suffix('$').unwrap_or(inner);
                return text.starts_with(inner);
            }
            if let Some(inner) = self.raw.strip_suffix('$') {
                return text.ends_with(inner);
            }
            // поддержка «a|b» как альтернативы
            self.raw.split('|').any(|alt| text.contains(alt))
        }
    }
}
