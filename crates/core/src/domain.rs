use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn uuid() -> String {
    Uuid::new_v4().to_string()
}
fn now() -> DateTime<Utc> {
    Utc::now()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAiCompatible,
    Anthropic,
    Google,
    Ollama,
    Local,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    /// Secret reference (env:VAR or key id). Never the raw secret.
    pub auth_ref: Option<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

impl Provider {
    pub fn new(name: String, kind: ProviderKind, base_url: Option<String>, auth_ref: Option<String>) -> Self {
        Self { id: uuid(), name, kind, base_url, auth_ref, enabled: true, created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub provider_id: String,
    pub model_id: String,
    pub display_name: String,
    pub context_window: Option<i64>,
    pub supports_tools: bool,
    pub supports_streaming: bool,
    pub availability: String, // free_tier | paid | local | unknown
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub id: String,
    pub name: String,
    pub kind: String, // e.g. opencode, claude_code, native_api
    pub endpoint: Option<String>,
    pub auth_ref: Option<String>,
    pub status: HarnessStatus,
    pub capabilities: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HarnessStatus {
    Disconnected,
    Connected,
    Degraded,
    Error,
}

impl Harness {
    pub fn new(name: String, kind: String, endpoint: Option<String>, auth_ref: Option<String>) -> Self {
        Self {
            id: uuid(),
            name,
            kind,
            endpoint,
            auth_ref,
            status: HarnessStatus::Disconnected,
            capabilities: vec![],
            created_at: now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub instructions: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Workspace {
    pub fn new(name: String, description: Option<String>, instructions: Option<String>) -> Self {
        Self { id: uuid(), name, description, instructions, created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub workspace_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub harness_id: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub system_prompt: Option<String>,
    pub tools_json: String, // JSON array of tool names
    pub status: AgentStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Idle,
    Running,
    Error,
    Offline,
}

impl Agent {
    pub fn new(name: String, description: Option<String>) -> Self {
        Self {
            id: uuid(),
            workspace_id: None,
            name,
            description,
            harness_id: None,
            provider_id: None,
            model_id: None,
            system_prompt: None,
            tools_json: "[]".to_string(),
            status: AgentStatus::Idle,
            created_at: now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRun {
    pub id: String,
    pub workspace_id: Option<String>,
    pub agent_id: Option<String>,
    pub title: String,
    pub prompt: String,
    pub status: TaskStatus,
    pub output: Option<String>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl TaskRun {
    pub fn new(title: String, prompt: String, agent_id: Option<String>, workspace_id: Option<String>) -> Self {
        Self {
            id: uuid(),
            workspace_id,
            agent_id,
            title,
            prompt,
            status: TaskStatus::Pending,
            output: None,
            error: None,
            created_at: now(),
            finished_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRecord {
    pub id: String,
    pub task_id: Option<String>,
    pub agent_id: Option<String>,
    pub level: String,
    pub message: String,
    pub created_at: DateTime<Utc>,
}

impl EventRecord {
    pub fn new(task_id: Option<String>, agent_id: Option<String>, level: &str, message: impl Into<String>) -> Self {
        Self { id: uuid(), task_id, agent_id, level: level.to_string(), message: message.into(), created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vault {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

impl Vault {
    pub fn new(name: String) -> Self {
        Self { id: uuid(), name, created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSecret {
    pub id: String,
    pub vault_id: String,
    pub label: String,
    /// Secret reference (env:VAR) or encrypted payload in future. Never raw in UI logs.
    pub auth_ref: String,
    pub created_at: DateTime<Utc>,
}

impl VaultSecret {
    pub fn new(vault_id: String, label: String, auth_ref: String) -> Self {
        Self { id: uuid(), vault_id, label, auth_ref, created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentVaultLink {
    pub agent_id: String,
    pub vault_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub role: String, // user | assistant | system
    pub content: String,
    pub agent_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl ChatMessage {
    pub fn new(role: &str, content: String, agent_id: Option<String>) -> Self {
        Self { id: uuid(), role: role.to_string(), content, agent_id, created_at: now() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub agent_id: Option<String>,
    pub cron: String, // simple cron expression or interval
    pub enabled: bool,
    pub last_run_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl Schedule {
    pub fn new(name: String, prompt: String, agent_id: Option<String>, cron: String) -> Self {
        Self { id: uuid(), name, prompt, agent_id, cron, enabled: true, last_run_at: None, created_at: now() }
    }
}
