use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Mouse, Settings};

fn new_enigo() -> Result<Enigo> {
    Enigo::new(&Settings::default()).map_err(|e| CovenError::Tool(format!("enigo init: {e}")))
}

fn approved(dec: PermissionDecision) -> Result<()> {
    if dec != PermissionDecision::Approved {
        Err(CovenError::Permission("input action denied".into()))
    } else { Ok(()) }
}

// ---------- mouse_move ----------
pub struct MouseMoveTool;
#[async_trait]
impl Tool for MouseMoveTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "mouse_move".into(),
            description: "Переместить курсор в координаты (x, y)".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"x":{"type":"integer"},"y":{"type":"integer"}},
                "required":["x","y"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.mouse".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        approved(ctx.permission_checker.check("input.mouse", &args, DangerLevel::Low).await?)?;
        let x = args["x"].as_i64().ok_or_else(|| CovenError::Tool("missing 'x'".into()))? as i32;
        let y = args["y"].as_i64().ok_or_else(|| CovenError::Tool("missing 'y'".into()))? as i32;
        let mut e = new_enigo()?;
        e.move_mouse(x, y, Coordinate::Abs)
            .map_err(|e| CovenError::Tool(e.to_string()))?;
        Ok(serde_json::json!({"ok": true, "x": x, "y": y}))
    }
}

// ---------- mouse_click ----------
pub struct MouseClickTool;
#[async_trait]
impl Tool for MouseClickTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "mouse_click".into(),
            description: "Клик мышью. Без x/y — клик в текущей позиции. button: left|right|middle. double: двойной клик.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "x":{"type":"integer"},
                    "y":{"type":"integer"},
                    "button":{"type":"string","enum":["left","right","middle"],"default":"left"},
                    "double":{"type":"boolean","default":false}
                }
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.mouse".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        approved(ctx.permission_checker.check("input.mouse", &args, DangerLevel::Low).await?)?;
        let mut e = new_enigo()?;
        if let (Some(x), Some(y)) = (args["x"].as_i64(), args["y"].as_i64()) {
            e.move_mouse(x as i32, y as i32, Coordinate::Abs)
                .map_err(|e| CovenError::Tool(e.to_string()))?;
        }
        let btn = match args["button"].as_str().unwrap_or("left") {
            "right" => Button::Right,
            "middle" => Button::Middle,
            _ => Button::Left,
        };
        let double = args["double"].as_bool().unwrap_or(false);
        e.button(btn, Direction::Click).map_err(|e| CovenError::Tool(e.to_string()))?;
        if double {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            e.button(btn, Direction::Click).map_err(|e| CovenError::Tool(e.to_string()))?;
        }
        Ok(serde_json::json!({"ok": true}))
    }
}

// ---------- mouse_scroll ----------
pub struct MouseScrollTool;
#[async_trait]
impl Tool for MouseScrollTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "mouse_scroll".into(),
            description: "Скролл. direction: up|down. amount: количество шагов.".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{
                    "direction":{"type":"string","enum":["up","down"]},
                    "amount":{"type":"integer","default":3}
                },
                "required":["direction"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.mouse".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        approved(ctx.permission_checker.check("input.mouse", &args, DangerLevel::Low).await?)?;
        let amount = args["amount"].as_i64().unwrap_or(3) as i32;
        // В enigo 0.2 скролл: положительное значение = вниз, отрицательное = вверх
        let signed = if args["direction"].as_str().unwrap_or("down") == "up" {
            -amount
        } else {
            amount
        };
        let mut e = new_enigo()?;
        e.scroll(signed, Axis::Vertical).map_err(|e| CovenError::Tool(e.to_string()))?;
        Ok(serde_json::json!({"ok": true}))
    }
}

// ---------- mouse_pos ----------
pub struct MousePosTool;
#[async_trait]
impl Tool for MousePosTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "mouse_pos".into(),
            description: "Текущие координаты курсора".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["input.mouse".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, _args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        let e = new_enigo()?;
        let (x, y) = e.location().map_err(|e| CovenError::Tool(e.to_string()))?;
        Ok(serde_json::json!({"x": x, "y": y}))
    }
}