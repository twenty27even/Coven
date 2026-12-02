use coven_core::{Tool, ToolSpec};
use std::collections::HashMap;
use std::sync::Arc;

/// Реестр всех доступных инструментов.
#[derive(Default)]
pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self { Self::default() }

    /// Регистрирует один инструмент.
    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name.clone();
        self.tools.insert(name, tool);
    }

    /// Регистрирует все дефолтные инструменты (FS, shell, http, clipboard, mouse, keyboard, windows, util).
    pub fn with_defaults() -> Self {
        let mut r = Self::new();
        fs_tools_register(&mut r);
        r
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn Tool>> {
        self.tools.values().cloned().collect()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools.values().map(|t| t.spec()).collect()
    }

    pub fn specs_for(&self, names: &[String]) -> Vec<ToolSpec> {
        if names.is_empty() {
            return self.specs();
        }
        names.iter()
            .filter_map(|n| self.tools.get(n).map(|t| t.spec()))
            .collect()
    }

    pub fn len(&self) -> usize { self.tools.len() }
    pub fn is_empty(&self) -> bool { self.tools.is_empty() }
}

fn fs_tools_register(r: &mut ToolRegistry) {
    // будет заполнено в шаге 2 через файл registry_ext.rs
    crate::registry_ext::register_all(r);
}