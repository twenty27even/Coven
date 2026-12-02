use async_trait::async_trait;
use coven_core::{
    CovenError, DangerLevel, PermissionDecision, Result, Tool, ToolContext, ToolSpec,
};

#[cfg(windows)]
fn list_windows_win32() -> Vec<(String, isize)> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };
    use std::cell::RefCell;

    thread_local! {
        static OUT: RefCell<Vec<(String, isize)>> = RefCell::new(Vec::new());
    }
    OUT.with(|o| o.borrow_mut().clear());

    unsafe extern "system" fn cb(hwnd: HWND, _lp: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let len = GetWindowTextLengthW(hwnd);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let got = GetWindowTextW(hwnd, &mut buf);
                    if got > 0 {
                        let title = String::from_utf16_lossy(&buf[..got as usize]);
                        if !title.trim().is_empty() {
                            OUT.with(|o| o.borrow_mut().push((title, hwnd.0 as isize)));
                        }
                    }
                }
            }
            TRUE
        }
    }
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(0)); }
    OUT.with(|o| o.borrow().clone())
}

#[cfg(not(windows))]
fn list_windows_win32() -> Vec<(String, isize)> { Vec::new() }

pub struct WindowListTool;
#[async_trait]
impl Tool for WindowListTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "window_list".into(),
            description: "Список видимых окон (title + handle)".into(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["window.list".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Safe }
    async fn execute(&self, _args: serde_json::Value, _ctx: &ToolContext) -> Result<serde_json::Value> {
        let wins: Vec<_> = list_windows_win32().into_iter()
            .map(|(t, h)| serde_json::json!({"title": t, "handle": h}))
            .collect();
        Ok(serde_json::json!({"windows": wins}))
    }
}

pub struct WindowFocusTool;
#[async_trait]
impl Tool for WindowFocusTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "window_focus".into(),
            description: "Активировать окно по подстроке title".into(),
            parameters: serde_json::json!({
                "type":"object",
                "properties":{"title":{"type":"string"}},
                "required":["title"]
            }),
        }
    }
    fn permissions(&self) -> Vec<String> { vec!["window.focus".into()] }
    fn danger_level(&self) -> DangerLevel { DangerLevel::Low }
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value> {
        let dec = ctx.permission_checker.check("window.focus", &args, DangerLevel::Low).await?;
        if dec != PermissionDecision::Approved {
            return Err(CovenError::Permission("window.focus denied".into()));
        }
        let needle = args["title"].as_str()
            .ok_or_else(|| CovenError::Tool("missing 'title'".into()))?
            .to_lowercase();
        let wins = list_windows_win32();
        let target = wins.iter().find(|(t, _)| t.to_lowercase().contains(&needle));
        #[cfg(windows)]
        if let Some((title, handle)) = target {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
            unsafe {
                let h = HWND(*handle as *mut _);
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
            }
            return Ok(serde_json::json!({"ok": true, "title": title}));
        }
        Ok(serde_json::json!({"ok": false, "reason": "not found"}))
    }
}