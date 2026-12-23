use janus_core::{
    Agent, AgentStatus, EventRecord, Harness, HarnessStatus, Model, Provider, ProviderKind, TaskRun,
    TaskStatus, Workspace,
};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use sqlx::{sqlite::SqlitePoolOptions, Row, SqlitePool};

#[derive(Clone)]
pub struct Db {
    pub pool: SqlitePool,
}

impl Db {
    pub async fn connect(url: &str) -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect(url)
            .await
            .with_context(|| format!("connect sqlite: {url}"))?;
        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<()> {
        sqlx::migrate!("../../migrations").run(&self.pool).await?;
        Ok(())
    }

    // --- workspaces ---
    pub async fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        let rows = sqlx::query("SELECT id,name,description,instructions,created_at FROM workspaces ORDER BY created_at DESC")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_workspace).collect()
    }

    pub async fn insert_workspace(&self, w: &Workspace) -> Result<()> {
        sqlx::query("INSERT INTO workspaces (id,name,description,instructions,created_at) VALUES (?1,?2,?3,?4,?5)")
            .bind(&w.id).bind(&w.name).bind(&w.description).bind(&w.instructions).bind(w.created_at.to_rfc3339())
            .execute(&self.pool).await?;
        Ok(())
    }

    // --- providers ---
    pub async fn list_providers(&self) -> Result<Vec<Provider>> {
        let rows = sqlx::query("SELECT id,name,kind,base_url,auth_ref,enabled,created_at FROM providers ORDER BY created_at DESC")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_provider).collect()
    }

    pub async fn insert_provider(&self, p: &Provider) -> Result<()> {
        sqlx::query("INSERT INTO providers (id,name,kind,base_url,auth_ref,enabled,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)")
            .bind(&p.id).bind(&p.name).bind(provider_kind_str(&p.kind)).bind(&p.base_url).bind(&p.auth_ref)
            .bind(p.enabled as i32).bind(p.created_at.to_rfc3339())
            .execute(&self.pool).await?;
        Ok(())
    }

    // --- models ---
    pub async fn list_models(&self) -> Result<Vec<Model>> {
        let rows = sqlx::query("SELECT id,provider_id,model_id,display_name,context_window,supports_tools,supports_streaming,availability,enabled FROM models ORDER BY display_name")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_model).collect()
    }

    pub async fn insert_model(&self, m: &Model) -> Result<()> {
        sqlx::query("INSERT INTO models (id,provider_id,model_id,display_name,context_window,supports_tools,supports_streaming,availability,enabled) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)")
            .bind(&m.id).bind(&m.provider_id).bind(&m.model_id).bind(&m.display_name).bind(m.context_window)
            .bind(m.supports_tools as i32).bind(m.supports_streaming as i32).bind(&m.availability).bind(m.enabled as i32)
            .execute(&self.pool).await?;
        Ok(())
    }

    // --- harnesses ---
    pub async fn list_harnesses(&self) -> Result<Vec<Harness>> {
        let rows = sqlx::query("SELECT id,name,kind,endpoint,auth_ref,status,capabilities_json,created_at FROM harnesses ORDER BY created_at DESC")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_harness).collect()
    }

    pub async fn insert_harness(&self, h: &Harness) -> Result<()> {
        sqlx::query("INSERT INTO harnesses (id,name,kind,endpoint,auth_ref,status,capabilities_json,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)")
            .bind(&h.id).bind(&h.name).bind(&h.kind).bind(&h.endpoint).bind(&h.auth_ref)
            .bind(harness_status_str(&h.status)).bind(serde_json::to_string(&h.capabilities)?).bind(h.created_at.to_rfc3339())
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn update_harness_status(&self, id: &str, status: &HarnessStatus) -> Result<()> {
        sqlx::query("UPDATE harnesses SET status=?2 WHERE id=?1")
            .bind(id).bind(harness_status_str(status)).execute(&self.pool).await?;
        Ok(())
    }

    // --- agents ---
    pub async fn list_agents(&self) -> Result<Vec<Agent>> {
        let rows = sqlx::query("SELECT id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at FROM agents ORDER BY created_at DESC")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_agent).collect()
    }

    pub async fn insert_agent(&self, a: &Agent) -> Result<()> {
        sqlx::query("INSERT INTO agents (id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)")
            .bind(&a.id).bind(&a.workspace_id).bind(&a.name).bind(&a.description).bind(&a.harness_id)
            .bind(&a.provider_id).bind(&a.model_id).bind(&a.system_prompt).bind(&a.tools_json)
            .bind(agent_status_str(&a.status)).bind(a.created_at.to_rfc3339())
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn update_agent_status(&self, id: &str, status: &AgentStatus) -> Result<()> {
        sqlx::query("UPDATE agents SET status=?2 WHERE id=?1")
            .bind(id).bind(agent_status_str(status)).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_agent(&self, id: &str) -> Result<Option<Agent>> {
        let row = sqlx::query("SELECT id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at FROM agents WHERE id=?1")
            .bind(id).fetch_optional(&self.pool).await?;
        row.map(row_agent).transpose()
    }

    // --- tasks ---
    pub async fn list_tasks(&self) -> Result<Vec<TaskRun>> {
        let rows = sqlx::query("SELECT id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at FROM task_runs ORDER BY created_at DESC LIMIT 200")
            .fetch_all(&self.pool).await?;
        rows.into_iter().map(row_task).collect()
    }

    pub async fn get_task(&self, id: &str) -> Result<Option<TaskRun>> {
        let row = sqlx::query("SELECT id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at FROM task_runs WHERE id=?1")
            .bind(id).fetch_optional(&self.pool).await?;
        row.map(row_task).transpose()
    }

    pub async fn insert_task(&self, t: &TaskRun) -> Result<()> {
        sqlx::query("INSERT INTO task_runs (id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")
            .bind(&t.id).bind(&t.workspace_id).bind(&t.agent_id).bind(&t.title).bind(&t.prompt)
            .bind(task_status_str(&t.status)).bind(&t.output).bind(&t.error)
            .bind(t.created_at.to_rfc3339()).bind(t.finished_at.map(|d| d.to_rfc3339()))
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn update_task(&self, id: &str, status: &TaskStatus, output: Option<&str>, error: Option<&str>) -> Result<()> {
        let finished = match status {
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => Some(Utc::now().to_rfc3339()),
            _ => None,
        };
        sqlx::query("UPDATE task_runs SET status=?2, output=?3, error=?4, finished_at=COALESCE(?5, finished_at) WHERE id=?1")
            .bind(id).bind(task_status_str(status)).bind(output).bind(error).bind(finished)
            .execute(&self.pool).await?;
        Ok(())
    }

    // --- events ---
    pub async fn insert_event(&self, e: &EventRecord) -> Result<()> {
        sqlx::query("INSERT INTO events (id,task_id,agent_id,level,message,created_at) VALUES (?1,?2,?3,?4,?5,?6)")
            .bind(&e.id).bind(&e.task_id).bind(&e.agent_id).bind(&e.level).bind(&e.message).bind(e.created_at.to_rfc3339())
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn list_events(&self, limit: i64) -> Result<Vec<EventRecord>> {
        let rows = sqlx::query("SELECT id,task_id,agent_id,level,message,created_at FROM events ORDER BY created_at DESC LIMIT ?1")
            .bind(limit).fetch_all(&self.pool).await?;
        rows.into_iter().map(row_event).collect()
    }
}

fn parse_dt(s: String) -> Result<DateTime<Utc>> {
    Ok(DateTime::parse_from_rfc3339(&s).context("parse datetime")?.with_timezone(&Utc))
}

fn row_workspace(r: sqlx::sqlite::SqliteRow) -> Result<Workspace> {
    Ok(Workspace { id: r.get("id"), name: r.get("name"), description: r.get("description"), instructions: r.get("instructions"), created_at: parse_dt(r.get("created_at"))? })
}
fn row_provider(r: sqlx::sqlite::SqliteRow) -> Result<Provider> {
    let kind_s: String = r.get("kind");
    Ok(Provider { id: r.get("id"), name: r.get("name"), kind: parse_provider_kind(&kind_s), base_url: r.get("base_url"), auth_ref: r.get("auth_ref"), enabled: r.get::<i32,_>("enabled") != 0, created_at: parse_dt(r.get("created_at"))? })
}
fn row_model(r: sqlx::sqlite::SqliteRow) -> Result<Model> {
    Ok(Model { id: r.get("id"), provider_id: r.get("provider_id"), model_id: r.get("model_id"), display_name: r.get("display_name"), context_window: r.get("context_window"), supports_tools: r.get::<i32,_>("supports_tools") != 0, supports_streaming: r.get::<i32,_>("supports_streaming") != 0, availability: r.get("availability"), enabled: r.get::<i32,_>("enabled") != 0 })
}
fn row_harness(r: sqlx::sqlite::SqliteRow) -> Result<Harness> {
    let status_s: String = r.get("status");
    let caps_s: String = r.get("capabilities_json");
    Ok(Harness { id: r.get("id"), name: r.get("name"), kind: r.get("kind"), endpoint: r.get("endpoint"), auth_ref: r.get("auth_ref"), status: parse_harness_status(&status_s), capabilities: serde_json::from_str(&caps_s).unwrap_or_default(), created_at: parse_dt(r.get("created_at"))? })
}
fn row_agent(r: sqlx::sqlite::SqliteRow) -> Result<Agent> {
    let status_s: String = r.get("status");
    Ok(Agent { id: r.get("id"), workspace_id: r.get("workspace_id"), name: r.get("name"), description: r.get("description"), harness_id: r.get("harness_id"), provider_id: r.get("provider_id"), model_id: r.get("model_id"), system_prompt: r.get("system_prompt"), tools_json: r.get("tools_json"), status: parse_agent_status(&status_s), created_at: parse_dt(r.get("created_at"))? })
}
fn row_task(r: sqlx::sqlite::SqliteRow) -> Result<TaskRun> {
    let status_s: String = r.get("status");
    let finished: Option<String> = r.get("finished_at");
    Ok(TaskRun { id: r.get("id"), workspace_id: r.get("workspace_id"), agent_id: r.get("agent_id"), title: r.get("title"), prompt: r.get("prompt"), status: parse_task_status(&status_s), output: r.get("output"), error: r.get("error"), created_at: parse_dt(r.get("created_at"))?, finished_at: finished.map(parse_dt).transpose()? })
}
fn row_event(r: sqlx::sqlite::SqliteRow) -> Result<EventRecord> {
    Ok(EventRecord { id: r.get("id"), task_id: r.get("task_id"), agent_id: r.get("agent_id"), level: r.get("level"), message: r.get("message"), created_at: parse_dt(r.get("created_at"))? })
}

fn provider_kind_str(k: &ProviderKind) -> &'static str {
    match k { ProviderKind::OpenAiCompatible => "open_ai_compatible", ProviderKind::Anthropic => "anthropic", ProviderKind::Google => "google", ProviderKind::Ollama => "ollama", ProviderKind::Local => "local", ProviderKind::Custom => "custom" }
}
fn parse_provider_kind(s: &str) -> ProviderKind {
    match s { "open_ai_compatible" => ProviderKind::OpenAiCompatible, "anthropic" => ProviderKind::Anthropic, "google" => ProviderKind::Google, "ollama" => ProviderKind::Ollama, "local" => ProviderKind::Local, _ => ProviderKind::Custom }
}
fn harness_status_str(s: &HarnessStatus) -> &'static str {
    match s { HarnessStatus::Disconnected => "disconnected", HarnessStatus::Connected => "connected", HarnessStatus::Degraded => "degraded", HarnessStatus::Error => "error" }
}
fn parse_harness_status(s: &str) -> HarnessStatus {
    match s { "connected" => HarnessStatus::Connected, "degraded" => HarnessStatus::Degraded, "error" => HarnessStatus::Error, _ => HarnessStatus::Disconnected }
}
fn agent_status_str(s: &AgentStatus) -> &'static str {
    match s { AgentStatus::Idle => "idle", AgentStatus::Running => "running", AgentStatus::Error => "error", AgentStatus::Offline => "offline" }
}
fn parse_agent_status(s: &str) -> AgentStatus {
    match s { "running" => AgentStatus::Running, "error" => AgentStatus::Error, "offline" => AgentStatus::Offline, _ => AgentStatus::Idle }
}
fn task_status_str(s: &TaskStatus) -> &'static str {
    match s { TaskStatus::Pending => "pending", TaskStatus::Running => "running", TaskStatus::Completed => "completed", TaskStatus::Failed => "failed", TaskStatus::Cancelled => "cancelled" }
}
fn parse_task_status(s: &str) -> TaskStatus {
    match s { "running" => TaskStatus::Running, "completed" => TaskStatus::Completed, "failed" => TaskStatus::Failed, "cancelled" => TaskStatus::Cancelled, _ => TaskStatus::Pending }
}
