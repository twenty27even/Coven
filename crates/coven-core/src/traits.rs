use crate::error::Result;
use crate::types::*;
use async_trait::async_trait;
use std::path::PathBuf;
use uuid::Uuid;

#[async_trait]
pub trait ModelAdapter: Send + Sync {
    fn provider(&self) -> &str;
    fn capabilities(&self) -> &ModelCapabilities;
    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse>;
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    fn permissions(&self) -> Vec<String>;
    fn danger_level(&self) -> DangerLevel;
    async fn execute(&self, args: serde_json::Value, ctx: &ToolContext) -> Result<serde_json::Value>;
}

#[async_trait]
pub trait PermissionChecker: Send + Sync {
    async fn check(
        &self,
        action: &str,
        payload: &serde_json::Value,
        danger: DangerLevel,
    ) -> Result<PermissionDecision>;
}

pub struct ToolContext {
    pub chat_id: Uuid,
    pub agent_id: Option<Uuid>,
    pub workspace_dir: PathBuf,
    pub permission_checker: std::sync::Arc<dyn PermissionChecker>,
    pub cancellation: tokio_util::sync::CancellationToken,
    /// Канал событий в UI. Нужен инструментам, которые сами запускают
    /// субагентов, чтобы их шаги было видно в чате.
    pub events: Option<tokio::sync::mpsc::UnboundedSender<crate::orchestrator::AgentEvent>>,
}

impl std::fmt::Debug for ToolContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolContext")
            .field("chat_id", &self.chat_id)
            .field("agent_id", &self.agent_id)
            .field("workspace_dir", &self.workspace_dir)
            .finish()
    }
}