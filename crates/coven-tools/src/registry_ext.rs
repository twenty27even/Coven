use crate::registry::ToolRegistry;
use std::sync::Arc;

pub fn register_all(r: &mut ToolRegistry) {
    use crate::clipboard_tools::*;
    use crate::fs_tools::*;
    use crate::http_tools::*;
    use crate::keyboard_tools::*;
    use crate::mouse_tools::*;
    use crate::shell_tool::ShellTool;
    use crate::util_tools::*;
    use crate::window_tools::*;

    // FS
    r.register(Arc::new(FileReadTool));
    r.register(Arc::new(FileWriteTool));
    r.register(Arc::new(FileListTool));
    r.register(Arc::new(FileDeleteTool));

    // Работа с кодом: точечная правка и поиск по проекту
    r.register(Arc::new(crate::code_tools::FileEditTool));
    r.register(Arc::new(crate::code_tools::GrepTool));

    // Shell
    r.register(Arc::new(ShellTool));

    // HTTP
    r.register(Arc::new(HttpGetTool));
    r.register(Arc::new(HttpPostTool));

    // Clipboard
    r.register(Arc::new(ClipboardReadTool));
    r.register(Arc::new(ClipboardWriteTool));

    // Mouse
    r.register(Arc::new(MouseMoveTool));
    r.register(Arc::new(MouseClickTool));
    r.register(Arc::new(MouseScrollTool));
    r.register(Arc::new(MousePosTool));

    // Keyboard
    r.register(Arc::new(KeyboardTypeTool));
    r.register(Arc::new(KeyboardPressTool));

    // Windows
    r.register(Arc::new(WindowListTool));
    r.register(Arc::new(WindowFocusTool));

    // Util
    r.register(Arc::new(WaitTool));
    r.register(Arc::new(NotifyTool));

    // Git (проверяют наличие git при вызове)
    crate::git_tools::register(r);

    // Запуск программ с логами (для автопроверки результата)
    crate::proc_tools::register(r);
}