use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use janus_core::{
    Agent, AgentStatus, EventRecord, Harness, HarnessStatus, Model, Provider, ProviderKind, TaskRun,
    TaskStatus, Workspace,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Mutex;

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &str) -> Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("open sqlite db: {path}"))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn init(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS workspaces (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, instructions TEXT, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS providers (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, base_url TEXT, auth_ref TEXT, enabled INTEGER NOT NULL DEFAULT 1, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS models (
              id TEXT PRIMARY KEY, provider_id TEXT NOT NULL, model_id TEXT NOT NULL, display_name TEXT NOT NULL,
              context_window INTEGER, supports_tools INTEGER NOT NULL DEFAULT 0, supports_streaming INTEGER NOT NULL DEFAULT 0,
              availability TEXT NOT NULL DEFAULT 'unknown', enabled INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS harnesses (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, endpoint TEXT, auth_ref TEXT,
              status TEXT NOT NULL DEFAULT 'disconnected', capabilities_json TEXT NOT NULL DEFAULT '[]', created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS agents (
              id TEXT PRIMARY KEY, workspace_id TEXT, name TEXT NOT NULL, description TEXT, harness_id TEXT, provider_id TEXT, model_id TEXT,
              system_prompt TEXT, tools_json TEXT NOT NULL DEFAULT '[]', status TEXT NOT NULL DEFAULT 'idle', created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS task_runs (
              id TEXT PRIMARY KEY, workspace_id TEXT, agent_id TEXT, title TEXT NOT NULL, prompt TEXT NOT NULL,
              status TEXT NOT NULL DEFAULT 'pending', output TEXT, error TEXT, created_at TEXT NOT NULL, finished_at TEXT
            );
            CREATE TABLE IF NOT EXISTS events (
              id TEXT PRIMARY KEY, task_id TEXT, agent_id TEXT, level TEXT NOT NULL DEFAULT 'info', message TEXT NOT NULL, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS vaults (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS vault_secrets (
              id TEXT PRIMARY KEY, vault_id TEXT NOT NULL, label TEXT NOT NULL, auth_ref TEXT NOT NULL, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS agent_vault_links (
              agent_id TEXT NOT NULL, vault_id TEXT NOT NULL, PRIMARY KEY(agent_id, vault_id)
            );
            CREATE TABLE IF NOT EXISTS chat_messages (
              id TEXT PRIMARY KEY, role TEXT NOT NULL, content TEXT NOT NULL, agent_id TEXT, created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS schedules (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, prompt TEXT NOT NULL, agent_id TEXT, cron TEXT NOT NULL,
              enabled INTEGER NOT NULL DEFAULT 1, last_run_at TEXT, created_at TEXT NOT NULL
            );
            ",
        )?;
        // seed default orchestrator agent (onboarding baseline)
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM agents", [], |r| r.get(0))?;
        if count == 0 {
            let now = chrono::Utc::now().to_rfc3339();
            let id = uuid::Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO agents (id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at) VALUES (?1,NULL,?2,?3,NULL,NULL,NULL,?4,'[]','idle',?5)",
                params![id, "orchestrator", "Default orchestrator. Routes tasks, manages agents, and coordinates the swarm.", "You are the Janus orchestrator. Break work into clear tasks, assign to the right agent, and report status.", now],
            )?;
            conn.execute(
                "INSERT INTO events (id,task_id,agent_id,level,message,created_at) VALUES (?1,NULL,?2,'info',?3,?4)",
                params![uuid::Uuid::new_v4().to_string(), id, "default orchestrator created", now],
            )?;
        }
        Ok(())
    }

    pub fn list_agents(&self) -> Result<Vec<Agent>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at FROM agents ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Agent {
                id: r.get(0)?, workspace_id: r.get(1)?, name: r.get(2)?, description: r.get(3)?,
                harness_id: r.get(4)?, provider_id: r.get(5)?, model_id: r.get(6)?, system_prompt: r.get(7)?,
                tools_json: r.get(8)?, status: parse_agent_status(&r.get::<_, String>(9)?), created_at: parse_dt(&r.get::<_, String>(10)?),
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_agent(&self, id: &str) -> Result<Option<Agent>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at FROM agents WHERE id=?1")?;
        let row = stmt.query_row(params![id], |r| {
            Ok(Agent {
                id: r.get(0)?, workspace_id: r.get(1)?, name: r.get(2)?, description: r.get(3)?,
                harness_id: r.get(4)?, provider_id: r.get(5)?, model_id: r.get(6)?, system_prompt: r.get(7)?,
                tools_json: r.get(8)?, status: parse_agent_status(&r.get::<_, String>(9)?), created_at: parse_dt(&r.get::<_, String>(10)?),
            })
        }).optional()?;
        Ok(row)
    }

    pub fn insert_agent(&self, a: &Agent) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO agents (id,workspace_id,name,description,harness_id,provider_id,model_id,system_prompt,tools_json,status,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![a.id, a.workspace_id, a.name, a.description, a.harness_id, a.provider_id, a.model_id, a.system_prompt, a.tools_json, agent_status_str(&a.status), a.created_at.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn update_agent_status(&self, id: &str, status: &AgentStatus) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("UPDATE agents SET status=?2 WHERE id=?1", params![id, agent_status_str(status)])?;
        Ok(())
    }

    pub fn update_agent_model(&self, id: &str, provider_id: Option<&str>, model_id: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "UPDATE agents SET provider_id=?2, model_id=?3 WHERE id=?1",
            params![id, provider_id, model_id],
        )?;
        Ok(())
    }

    pub fn list_tasks(&self) -> Result<Vec<TaskRun>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at FROM task_runs ORDER BY created_at DESC LIMIT 200")?;
        let rows = stmt.query_map([], |r| {
            let finished: Option<String> = r.get(9)?;
            Ok(TaskRun {
                id: r.get(0)?, workspace_id: r.get(1)?, agent_id: r.get(2)?, title: r.get(3)?, prompt: r.get(4)?,
                status: parse_task_status(&r.get::<_, String>(5)?), output: r.get(6)?, error: r.get(7)?,
                created_at: parse_dt(&r.get::<_, String>(8)?), finished_at: finished.map(|s| parse_dt(&s)),
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_task(&self, id: &str) -> Result<Option<TaskRun>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at FROM task_runs WHERE id=?1")?;
        let row = stmt.query_row(params![id], |r| {
            let finished: Option<String> = r.get(9)?;
            Ok(TaskRun {
                id: r.get(0)?, workspace_id: r.get(1)?, agent_id: r.get(2)?, title: r.get(3)?, prompt: r.get(4)?,
                status: parse_task_status(&r.get::<_, String>(5)?), output: r.get(6)?, error: r.get(7)?,
                created_at: parse_dt(&r.get::<_, String>(8)?), finished_at: finished.map(|s| parse_dt(&s)),
            })
        }).optional()?;
        Ok(row)
    }

    pub fn insert_task(&self, t: &TaskRun) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO task_runs (id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![t.id, t.workspace_id, t.agent_id, t.title, t.prompt, task_status_str(&t.status), t.output, t.error, t.created_at.to_rfc3339(), t.finished_at.map(|d| d.to_rfc3339())],
        )?;
        Ok(())
    }

    pub fn update_task(&self, id: &str, status: &TaskStatus, output: Option<&str>, error: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        let finished = match status {
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => Some(Utc::now().to_rfc3339()),
            _ => None,
        };
        conn.execute(
            "UPDATE task_runs SET status=?2, output=?3, error=?4, finished_at=COALESCE(?5, finished_at) WHERE id=?1",
            params![id, task_status_str(status), output, error, finished],
        )?;
        Ok(())
    }

    pub fn insert_event(&self, e: &EventRecord) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO events (id,task_id,agent_id,level,message,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![e.id, e.task_id, e.agent_id, e.level, e.message, e.created_at.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn list_events(&self, limit: i64) -> Result<Vec<EventRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,task_id,agent_id,level,message,created_at FROM events ORDER BY created_at DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(EventRecord { id: r.get(0)?, task_id: r.get(1)?, agent_id: r.get(2)?, level: r.get(3)?, message: r.get(4)?, created_at: parse_dt(&r.get::<_, String>(5)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_providers(&self) -> Result<Vec<Provider>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,name,kind,base_url,auth_ref,enabled,created_at FROM providers ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Provider { id: r.get(0)?, name: r.get(1)?, kind: parse_provider_kind(&r.get::<_, String>(2)?), base_url: r.get(3)?, auth_ref: r.get(4)?, enabled: r.get::<_, i32>(5)? != 0, created_at: parse_dt(&r.get::<_, String>(6)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn insert_provider(&self, p: &Provider) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO providers (id,name,kind,base_url,auth_ref,enabled,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![p.id, p.name, provider_kind_str(&p.kind), p.base_url, p.auth_ref, p.enabled as i32, p.created_at.to_rfc3339()])?;
        Ok(())
    }

    pub fn list_models(&self) -> Result<Vec<Model>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,provider_id,model_id,display_name,context_window,supports_tools,supports_streaming,availability,enabled FROM models ORDER BY display_name")?;
        let rows = stmt.query_map([], |r| {
            Ok(Model { id: r.get(0)?, provider_id: r.get(1)?, model_id: r.get(2)?, display_name: r.get(3)?, context_window: r.get(4)?, supports_tools: r.get::<_, i32>(5)? != 0, supports_streaming: r.get::<_, i32>(6)? != 0, availability: r.get(7)?, enabled: r.get::<_, i32>(8)? != 0 })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn insert_model(&self, m: &Model) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO models (id,provider_id,model_id,display_name,context_window,supports_tools,supports_streaming,availability,enabled) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![m.id, m.provider_id, m.model_id, m.display_name, m.context_window, m.supports_tools as i32, m.supports_streaming as i32, m.availability, m.enabled as i32])?;
        Ok(())
    }

    pub fn list_harnesses(&self) -> Result<Vec<Harness>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,name,kind,endpoint,auth_ref,status,capabilities_json,created_at FROM harnesses ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            let caps: String = r.get(6)?;
            Ok(Harness { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, endpoint: r.get(3)?, auth_ref: r.get(4)?, status: parse_harness_status(&r.get::<_, String>(5)?), capabilities: serde_json::from_str(&caps).unwrap_or_default(), created_at: parse_dt(&r.get::<_, String>(7)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn insert_harness(&self, h: &Harness) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO harnesses (id,name,kind,endpoint,auth_ref,status,capabilities_json,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![h.id, h.name, h.kind, h.endpoint, h.auth_ref, harness_status_str(&h.status), serde_json::to_string(&h.capabilities)?, h.created_at.to_rfc3339()])?;
        Ok(())
    }

    pub fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,name,description,instructions,created_at FROM workspaces ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Workspace { id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, instructions: r.get(3)?, created_at: parse_dt(&r.get::<_, String>(4)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn insert_workspace(&self, w: &Workspace) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO workspaces (id,name,description,instructions,created_at) VALUES (?1,?2,?3,?4,?5)",
            params![w.id, w.name, w.description, w.instructions, w.created_at.to_rfc3339()])?;
        Ok(())
    }

    // --- vault ---
    pub fn list_vaults(&self) -> Result<Vec<janus_core::Vault>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,name,created_at FROM vaults ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| Ok(janus_core::Vault { id: r.get(0)?, name: r.get(1)?, created_at: parse_dt(&r.get::<_, String>(2)?) }))?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }
    pub fn insert_vault(&self, v: &janus_core::Vault) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO vaults (id,name,created_at) VALUES (?1,?2,?3)", params![v.id, v.name, v.created_at.to_rfc3339()])?;
        Ok(())
    }
    pub fn list_vault_secrets(&self, vault_id: &str) -> Result<Vec<janus_core::VaultSecret>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,vault_id,label,auth_ref,created_at FROM vault_secrets WHERE vault_id=?1 ORDER BY created_at DESC")?;
        let rows = stmt.query_map(params![vault_id], |r| Ok(janus_core::VaultSecret { id: r.get(0)?, vault_id: r.get(1)?, label: r.get(2)?, auth_ref: r.get(3)?, created_at: parse_dt(&r.get::<_, String>(4)?) }))?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }
    pub fn insert_vault_secret(&self, s: &janus_core::VaultSecret) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO vault_secrets (id,vault_id,label,auth_ref,created_at) VALUES (?1,?2,?3,?4,?5)", params![s.id, s.vault_id, s.label, s.auth_ref, s.created_at.to_rfc3339()])?;
        Ok(())
    }
    pub fn link_agent_vault(&self, agent_id: &str, vault_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT OR IGNORE INTO agent_vault_links (agent_id,vault_id) VALUES (?1,?2)", params![agent_id, vault_id])?;
        Ok(())
    }
    pub fn unlink_agent_vault(&self, agent_id: &str, vault_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "DELETE FROM agent_vault_links WHERE agent_id=?1 AND vault_id=?2",
            params![agent_id, vault_id],
        )?;
        Ok(())
    }
    pub fn list_agent_vault_links(&self) -> Result<Vec<janus_core::AgentVaultLink>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT agent_id,vault_id FROM agent_vault_links")?;
        let rows = stmt.query_map([], |r| Ok(janus_core::AgentVaultLink { agent_id: r.get(0)?, vault_id: r.get(1)? }))?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_tasks_for_agent(&self, agent_id: &str, limit: i64) -> Result<Vec<TaskRun>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,workspace_id,agent_id,title,prompt,status,output,error,created_at,finished_at FROM task_runs WHERE agent_id=?1 ORDER BY created_at DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![agent_id, limit], |r| {
            let finished: Option<String> = r.get(9)?;
            Ok(TaskRun {
                id: r.get(0)?, workspace_id: r.get(1)?, agent_id: r.get(2)?, title: r.get(3)?, prompt: r.get(4)?,
                status: parse_task_status(&r.get::<_, String>(5)?), output: r.get(6)?, error: r.get(7)?,
                created_at: parse_dt(&r.get::<_, String>(8)?), finished_at: finished.map(|s| parse_dt(&s)),
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_events_for_agent(&self, agent_id: &str, limit: i64) -> Result<Vec<EventRecord>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,task_id,agent_id,level,message,created_at FROM events WHERE agent_id=?1 ORDER BY created_at DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![agent_id, limit], |r| {
            Ok(EventRecord { id: r.get(0)?, task_id: r.get(1)?, agent_id: r.get(2)?, level: r.get(3)?, message: r.get(4)?, created_at: parse_dt(&r.get::<_, String>(5)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_vault_secrets_all(&self) -> Result<Vec<janus_core::VaultSecret>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,vault_id,label,auth_ref,created_at FROM vault_secrets ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| Ok(janus_core::VaultSecret { id: r.get(0)?, vault_id: r.get(1)?, label: r.get(2)?, auth_ref: r.get(3)?, created_at: parse_dt(&r.get::<_, String>(4)?) }))?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    // --- chat ---
    pub fn list_chat_messages(&self, agent_id: Option<&str>, limit: i64) -> Result<Vec<janus_core::ChatMessage>> {
        let conn = self.conn.lock().expect("db lock");
        if let Some(agent_id) = agent_id {
            let mut stmt = conn.prepare("SELECT id,role,content,agent_id,created_at FROM chat_messages WHERE agent_id=?1 ORDER BY created_at DESC LIMIT ?2")?;
            let rows = stmt.query_map(params![agent_id, limit], |r| Ok(janus_core::ChatMessage {
                id: r.get(0)?, role: r.get(1)?, content: r.get(2)?, agent_id: r.get(3)?, created_at: parse_dt(&r.get::<_, String>(4)?)
            }))?;
            let mut v: Vec<_> = rows.collect::<std::result::Result<Vec<_>, _>>()?;
            v.reverse();
            Ok(v)
        } else {
            let mut stmt = conn.prepare("SELECT id,role,content,agent_id,created_at FROM chat_messages ORDER BY created_at DESC LIMIT ?1")?;
            let rows = stmt.query_map(params![limit], |r| Ok(janus_core::ChatMessage {
                id: r.get(0)?, role: r.get(1)?, content: r.get(2)?, agent_id: r.get(3)?, created_at: parse_dt(&r.get::<_, String>(4)?)
            }))?;
            let mut v: Vec<_> = rows.collect::<std::result::Result<Vec<_>, _>>()?;
            v.reverse();
            Ok(v)
        }
    }
    pub fn insert_chat_message(&self, m: &janus_core::ChatMessage) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO chat_messages (id,role,content,agent_id,created_at) VALUES (?1,?2,?3,?4,?5)",
            params![m.id, m.role, m.content, m.agent_id, m.created_at.to_rfc3339()])?;
        Ok(())
    }

    // --- schedules ---
    pub fn list_schedules(&self) -> Result<Vec<janus_core::Schedule>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare("SELECT id,name,prompt,agent_id,cron,enabled,last_run_at,created_at FROM schedules ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |r| {
            let last: Option<String> = r.get(6)?;
            Ok(janus_core::Schedule { id: r.get(0)?, name: r.get(1)?, prompt: r.get(2)?, agent_id: r.get(3)?, cron: r.get(4)?, enabled: r.get::<_, i32>(5)? != 0, last_run_at: last.map(|s| parse_dt(&s)), created_at: parse_dt(&r.get::<_, String>(7)?) })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }
    pub fn insert_schedule(&self, s: &janus_core::Schedule) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("INSERT INTO schedules (id,name,prompt,agent_id,cron,enabled,last_run_at,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![s.id, s.name, s.prompt, s.agent_id, s.cron, s.enabled as i32, s.last_run_at.map(|d| d.to_rfc3339()), s.created_at.to_rfc3339()])?;
        Ok(())
    }
    pub fn set_schedule_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("UPDATE schedules SET enabled=?2 WHERE id=?1", params![id, enabled as i32])?;
        Ok(())
    }
    pub fn mark_schedule_run(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("UPDATE schedules SET last_run_at=?2 WHERE id=?1", params![id, Utc::now().to_rfc3339()])?;
        Ok(())
    }
    pub fn delete_schedule(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM schedules WHERE id=?1", params![id])?;
        Ok(())
    }
}

fn parse_dt(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now())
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
