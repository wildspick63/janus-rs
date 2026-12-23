use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthStatus {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptRequest {
    pub session_id: Option<String>,
    pub prompt: String,
    pub system_prompt: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptResponse {
    pub session_id: String,
    pub output: String,
}

/// Adapter for an external agent harness (OpenCode, Claude Code, etc.).
/// Implementations must not assume any specific vendor API shape.
pub trait HarnessAdapter: Send + Sync {
    fn kind(&self) -> &str;
    fn display_name(&self) -> &str;
    fn health(&self) -> Result<HealthStatus>;
    fn start_session(&self, agent_name: &str) -> Result<String>;
    fn send_prompt(&self, req: PromptRequest) -> Result<PromptResponse>;
    fn stop_session(&self, session_id: &str) -> Result<()>;
}

/// Adapter for a model provider (OpenAI-compatible, Anthropic, Ollama, etc.).
pub trait ProviderAdapter: Send + Sync {
    fn kind(&self) -> &str;
    fn display_name(&self) -> &str;
    fn health(&self) -> Result<HealthStatus>;
    fn list_models(&self) -> Result<Vec<String>>;
}
