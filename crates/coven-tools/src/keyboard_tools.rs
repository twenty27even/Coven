use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

fn new_enigo() -> Result<Enigo> {
    Enigo::new(&Settings::default()).map_err(|e| CovenError::Tool(format!("enigo init: {e}")))
}
fn approved(dec: PermissionDecision) -> Result<()> {
    if dec != PermissionDecision::Approved {
        Err(CovenError::Permission("input action denied".into()))
    } else { Ok(()) }
}
fn parse_key(s: &str) -> Result<Key> {
    match s.to_lowercase().as_str() {
        "enter" | "return" => Ok(Key::Return),
        "tab" => Ok(Key::Tab),
        "esc" | "escape" => Ok(Key::Escape),
        "space" => Ok(Key::Space),
        "backspace" => Ok(Key::Backspace),
        "delete" | "del" => Ok(Key::Delete),
        "up" => Ok(Key::UpArrow),
        "down" => Ok(Key::DownArrow),
        "left" => Ok(Key::LeftArrow),
        "right" => Ok(Key::RightArrow),
        "home" => Ok(Key::Home),
        "end" => Ok(Key::End),
        "pageup" => Ok(Key::PageUp),
        "pagedown" => Ok(Key::PageDown),
        "ctrl" | "control" => Ok(Key::Control),
        "alt" => Ok(Key::Alt),
        "shift" => Ok(Key::Shift),
        "win" | "meta" => Ok(Key::Meta),
        s if s.len() == 1 => Ok(Key::Unicode(s.chars().next().unwrap())),
        other => Err(CovenError::Tool(format!("unknown key: {other}"))),
    }
}

pub struct KeyboardTypeTool;
#[async_trait]
impl Tool for KeyboardTypeTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "keyboard_type".into(),
            description: "Напечатать текст (Unicode поддерживается)".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"text":{"type":"string"}},
                "required":["text"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.keyboard".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        approved(ctx.permission_checker.check("input.keyboard", &args, DangerLevel::Low).await?)?;
        let text = args["text"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'text'".into()))?;
        let mut e = new_enigo()?;
        e.text(text).map_err(|e| CovenError::Tool(e.to_string()))?;
        Ok(serde_json::json!({"ok": true, "len": text.chars().count()}))
    }
}

pub struct KeyboardPressTool;
#[async_trait]
impl Tool for KeyboardPressTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "keyboard_press".into(),
            description: "Нажать комбинацию клавиш. Пример: [\"ctrl\",\"shift\",\"s\"]".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "keys":{"type":"array","items":{"type":"string"}}
                },
                "required":["keys"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.keyboard".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        approved(ctx.permission_checker.check("input.keyboard", &args, DangerLevel::Low).await?)?;
        let keys: Vec<String> = args["keys"].as_array()
            .ok_or_else(|| CovenError::Tool("missing 'keys'".into()))?
            .iter().filter_map(|v| v.as_str().map(String::from)).collect();
        if keys.is_empty() { return Err(CovenError::Tool("empty keys".into())); }
        let mut e = new_enigo()?;
        let parsed: Vec<Key> = keys.iter().map(|k| parse_key(k)).collect::<Result<_>>()?;
        for k in &parsed { e.key(*k, Direction::Press).map_err(|e| CovenError::Tool(e.to_string()))?; }
        for k in parsed.iter().rev() { e.key(*k, Direction::Release).map_err(|e| CovenError::Tool(e.to_string()))?; }
        Ok(serde_json::json!({"ok": true, "keys": keys}))
    }
}