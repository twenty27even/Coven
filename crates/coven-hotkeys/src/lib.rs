//! Глобальные хоткеи Coven.
//! Главный — emergency_stop (по умолчанию Ctrl+Alt+Esc).
//! При нажатии отменяет текущую задачу через CancellationToken.

use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use tokio_util::sync::CancellationToken;
use tracing::info;

pub struct HotkeyManager {
    _manager: GlobalHotKeyManager,
    stop_hotkey: HotKey,
}

impl HotkeyManager {
    /// Регистрирует emergency_stop. Возвращает менеджер + токен,
    /// который будет отменяться при нажатии.
    ///
    /// ВАЖНО: эту функцию нельзя вызывать из async-контекста Tauri setup()
    /// без активного Tokio runtime — используем std::thread, не tokio::spawn.
    pub fn install_emergency_stop() -> Result<(Self, CancellationToken), Box<dyn std::error::Error>> {
        let manager = GlobalHotKeyManager::new()?;

        // Ctrl+Alt+Esc — по умолчанию
        let hotkey = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT),
            Code::Escape,
        );
        manager.register(hotkey)?;

        let token = CancellationToken::new();
        let token_clone = token.clone();
        let stop_hotkey_id = hotkey.id();

        // std::thread — не требует Tokio runtime
        std::thread::spawn(move || {
            let receiver = GlobalHotKeyEvent::receiver();
            loop {
                if let Ok(event) = receiver.try_recv() {
                    if event.id == stop_hotkey_id && event.state == HotKeyState::Pressed {
                        info!("emergency_stop pressed — cancelling current task");
                        token_clone.cancel();
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });

        Ok((
            Self { _manager: manager, stop_hotkey: hotkey },
            token,
        ))
    }

    /// Перерегистрировать на другую комбинацию (для настроек).
    pub fn rebind_emergency_stop(&mut self, modifiers: Modifiers, code: Code)
        -> Result<(), Box<dyn std::error::Error>>
    {
        let _ = self._manager.unregister(self.stop_hotkey);
        let new_hotkey = HotKey::new(Some(modifiers), code);
        self._manager.register(new_hotkey)?;
        self.stop_hotkey = new_hotkey;
        Ok(())
    }
}

/// Парсит строку типа "ctrl+alt+esc" в (Modifiers, Code).
pub fn parse_hotkey(s: &str) -> Result<(Modifiers, Code), String> {
    let mut mods = Modifiers::empty();
    let mut code: Option<Code> = None;
    for part in s.split('+').map(|p| p.trim().to_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "win" | "meta" | "super" => mods |= Modifiers::SUPER,
            "esc" | "escape" => code = Some(Code::Escape),
            "f1" => code = Some(Code::F1), "f2" => code = Some(Code::F2),
            "f3" => code = Some(Code::F3), "f4" => code = Some(Code::F4),
            "f5" => code = Some(Code::F5), "f6" => code = Some(Code::F6),
            "f7" => code = Some(Code::F7), "f8" => code = Some(Code::F8),
            "f9" => code = Some(Code::F9), "f10" => code = Some(Code::F10),
            "f11" => code = Some(Code::F11), "f12" => code = Some(Code::F12),
            "space" => code = Some(Code::Space),
            "enter" | "return" => code = Some(Code::Enter),
            "tab" => code = Some(Code::Tab),
            other => return Err(format!("unknown hotkey part: {other}")),
        }
    }
    code.map(|c| (mods, c))
        .ok_or_else(|| "no main key in hotkey".to_string())
}