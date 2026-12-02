use async_trait::async_trait;
use coven_core::{
    DangerLevel, PermissionChecker, PermissionDecision, Result,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionMode {
    /// Всё без спроса. Опасно — но удобно для доверенных сценариев.
    Auto,
    /// Спрашивать для всего, что не Safe.
    Ask,
    /// Только Safe-действия, остальное — deny.
    ReadOnly,
    /// Свой whitelist/blacklist в rules.
    Custom,
}

impl Default for PermissionMode {
    fn default() -> Self { PermissionMode::Ask }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    /// Glob-паттерн по имени действия. Пример: "shell.*", "fs.write", "mouse.*"
    pub pattern: String,
    pub decision: PermissionDecision,
}

/// Запрос к пользователю (в UI и/или Telegram).
#[derive(Debug)]
pub struct AskRequest {
    pub action: String,
    pub payload: serde_json::Value,
    pub danger: DangerLevel,
    pub respond: oneshot::Sender<PermissionDecision>,
}

pub struct PermissionManager {
    pub mode: RwLock<PermissionMode>,
    pub rules: RwLock<Vec<Rule>>,
    ask_tx: mpsc::Sender<AskRequest>,
}

impl PermissionManager {
    /// `ask_tx` — канал в UI/Telegram-мост. Если receiver закрыт — все AskUser → Denied.
    pub fn new(mode: PermissionMode, ask_tx: mpsc::Sender<AskRequest>) -> Arc<Self> {
        Arc::new(Self {
            mode: RwLock::new(mode),
            rules: RwLock::new(Vec::new()),
            ask_tx,
        })
    }

    pub async fn set_mode(&self, mode: PermissionMode) {
        *self.mode.write().await = mode;
    }
    pub async fn get_mode(&self) -> PermissionMode {
        *self.mode.read().await
    }
    pub async fn set_rules(&self, rules: Vec<Rule>) {
        *self.rules.write().await = rules;
    }

    async fn decide_from_rules(&self, action: &str) -> PermissionDecision {
        for r in self.rules.read().await.iter() {
            if glob_match(&r.pattern, action) {
                return r.decision;
            }
        }
        PermissionDecision::AskUser
    }

    async fn ask(&self, action: &str, payload: &serde_json::Value, danger: DangerLevel) -> PermissionDecision {
        let (tx, rx) = oneshot::channel();
        let req = AskRequest {
            action: action.into(),
            payload: payload.clone(),
            danger,
            respond: tx,
        };
        if self.ask_tx.send(req).await.is_err() {
            tracing::warn!("permission ask channel closed; denying {action}");
            return PermissionDecision::Denied;
        }
        rx.await.unwrap_or(PermissionDecision::Denied)
    }
}

#[async_trait]
impl PermissionChecker for PermissionManager {
    async fn check(
        &self,
        action: &str,
        payload: &serde_json::Value,
        danger: DangerLevel,
    ) -> Result<PermissionDecision> {
        let mode = *self.mode.read().await;
        let first = match mode {
            PermissionMode::Auto => PermissionDecision::Approved,
            PermissionMode::ReadOnly => {
                if danger == DangerLevel::Safe { PermissionDecision::Approved }
                else { PermissionDecision::Denied }
            }
            PermissionMode::Custom => self.decide_from_rules(action).await,
            PermissionMode::Ask => {
                if danger == DangerLevel::Safe { PermissionDecision::Approved }
                else { PermissionDecision::AskUser }
            }
        };

        if first != PermissionDecision::AskUser {
            return Ok(first);
        }
        Ok(self.ask(action, payload, danger).await)
    }
}

/// Простой матчер: `*` — любое количество символов с одной стороны.
/// Поддерживает: `*`, `prefix*`, `*suffix`, `exact`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    if pattern == "*" { return true; }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return text.starts_with(prefix);
    }
    if let Some(suffix) = pattern.strip_prefix('*') {
        return text.ends_with(suffix);
    }
    pattern == text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_basics() {
        assert!(glob_match("*", "anything"));
        assert!(glob_match("shell.*", "shell.exec"));
        assert!(!glob_match("shell.*", "fs.read"));
        assert!(glob_match("*.write", "fs.write"));
        assert!(glob_match("fs.read", "fs.read"));
        assert!(!glob_match("fs.read", "fs.write"));
    }
}