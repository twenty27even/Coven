use coven_core::ToolCall;

/// Fallback для моделей без native tool calls (и для тех, кто «забыл» их
/// использовать). Понимает несколько распространённых форматов:
///
/// ```json
/// {"tool": "file_read", "arguments": {"path": "a.txt"}}
/// ```
/// ```json
/// {"name": "file_read", "arguments": {"path": "a.txt"}}
/// ```
/// ```xml
/// <tool_call>{"name":"file_read","arguments":{"path":"a.txt"}}</tool_call>
/// ```
///
/// Возвращаем (очищенный текст, список вызовов).
pub fn extract_tool_calls_from_text(text: &str) -> (String, Vec<ToolCall>) {
    let mut calls = Vec::new();
    let mut clean = String::new();
    let mut rest = text;

    // 1. Блоки ```json ... ``` (в том числе ```JSON).
    loop {
        let Some((start, fence_len)) = find_json_fence(rest) else {
            break;
        };
        clean.push_str(&rest[..start]);
        let after = &rest[start + fence_len..];
        if let Some(end) = after.find("```") {
            let block = after[..end].trim();
            if let Some(call) = parse_call(block) {
                calls.push(call);
            }
            rest = &after[end + 3..];
        } else {
            clean.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    clean.push_str(rest);

    // 2. Теги <tool_call>...</tool_call>.
    let mut clean2 = String::new();
    let mut rest = clean.as_str();
    while let Some(start) = rest.find("<tool_call>") {
        clean2.push_str(&rest[..start]);
        let after = &rest[start + "<tool_call>".len()..];
        if let Some(end) = after.find("</tool_call>") {
            if let Some(call) = parse_call(after[..end].trim()) {
                calls.push(call);
            }
            rest = &after[end + "</tool_call>".len()..];
        } else {
            clean2.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    clean2.push_str(rest);
    let mut clean = clean2;

    // 3. «Голые» JSON-объекты в тексте. Ищем только объекты, похожие на вызов
    //    инструмента, чтобы не вырезать обычные примеры JSON из ответа.
    let mut idx = 0usize;
    while idx < clean.len() {
        let Some(rel) = clean[idx..].find('{') else { break };
        let start = idx + rel;
        let Some(end) = matching_brace(&clean, start) else { break };
        let candidate = &clean[start..=end];
        if let Some(call) = parse_call(candidate) {
            calls.push(call);
            clean.replace_range(start..=end, "");
            idx = start;
        } else {
            idx = start + 1;
        }
        if calls.len() >= 12 {
            break;
        }
    }

    (clean.trim().to_string(), calls)
}

fn find_json_fence(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let pos = lower.find("```json")?;
    Some((pos, "```json".len()))
}

fn matching_brace(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_call(raw: &str) -> Option<ToolCall> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;

    // {"tool": "name", "arguments": {...}}
    if let Some(name) = v.get("tool").and_then(|x| x.as_str()) {
        if !name.is_empty() {
            let args = v
                .get("arguments")
                .or_else(|| v.get("parameters"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            return Some(make_call(name, args));
        }
    }

    // {"name": "name", "arguments": {...}}
    if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
        if !name.is_empty() {
            let args = v
                .get("arguments")
                .or_else(|| v.get("parameters"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            return Some(make_call(name, args));
        }
    }

    // {"function": {"name": "...", "arguments": "..."}}
    let f = v.get("function")?;
    let name = f.get("name").and_then(|x| x.as_str())?;
    if name.is_empty() {
        return None;
    }
    let args = f.get("arguments").cloned().unwrap_or_else(|| serde_json::json!({}));
    Some(make_call(name, args))
}

fn make_call(name: &str, args: serde_json::Value) -> ToolCall {
    let arguments = match args {
        serde_json::Value::String(s) => {
            serde_json::from_str(&s).unwrap_or_else(|_| serde_json::json!({}))
        }
        other => other,
    };
    ToolCall {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        arguments,
    }
}

/// Оборачивает список тулзов в инструкцию для моделей без function calling.
pub fn tools_to_prompt_block(tools: &[coven_core::ToolSpec]) -> String {
    if tools.is_empty() { return String::new(); }
    let mut out = String::from(
        "\n\n## Доступные инструменты\n\
         Чтобы вызвать инструмент, верни ТОЛЬКО JSON-блок в формате:\n\
         ```json\n{\"tool\": \"имя\", \"arguments\": { ... }}\n```\n\
         Можно вызывать несколько подряд. После результата — продолжай разговор.\n\n",
    );
    for t in tools {
        out.push_str(&format!("### {}\n{}\nПараметры: {}\n\n",
            t.name, t.description, t.parameters));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_single_call() {
        let text = "Сейчас прочитаю.\n```json\n{\"tool\":\"file_read\",\"arguments\":{\"path\":\"a.txt\"}}\n```\nГотово";
        let (clean, calls) = extract_tool_calls_from_text(text);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "file_read");
        assert!(clean.contains("Сейчас прочитаю"));
        assert!(!clean.contains("tool"));
    }

    #[test]
    fn extracts_bare_json_call() {
        let text = "Вызываю {\"name\":\"grep\",\"arguments\":{\"pattern\":\"TODO\"}} и жду.";
        let (clean, calls) = extract_tool_calls_from_text(text);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "grep");
        assert_eq!(calls[0].arguments["pattern"], "TODO");
        assert!(clean.contains("Вызываю"));
    }

    #[test]
    fn extracts_xml_call() {
        let text = "<tool_call>{\"tool\":\"file_list\",\"arguments\":{}}</tool_call>";
        let (_, calls) = extract_tool_calls_from_text(text);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "file_list");
    }

    #[test]
    fn ignores_plain_json() {
        let text = "Вот данные: {\"a\": 1, \"b\": 2}";
        let (clean, calls) = extract_tool_calls_from_text(text);
        assert!(calls.is_empty());
        assert!(clean.contains("\"a\": 1"));
    }
}
