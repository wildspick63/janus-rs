use crate::db::Db;
use eframe::egui::{self, Color32, RichText};
use janus_core::{
    Agent, AgentStatus, AgentVaultLink, EventRecord, Model, Provider, ProviderKind, TaskRun,
    TaskStatus, Vault, VaultSecret,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct JanusApp {
    db: Arc<Db>,
    agents: Vec<Agent>,
    tasks: Vec<TaskRun>,
    events: Vec<EventRecord>,
    providers: Vec<Provider>,
    models: Vec<Model>,
    vaults: Vec<Vault>,
    vault_secrets: Vec<VaultSecret>,
    agent_vault_links: Vec<AgentVaultLink>,
    last_refresh: Option<Instant>,
    status_line: String,

    // New agent form
    show_new_agent_form: bool,
    new_agent_name: String,
    new_agent_description: String,
    new_agent_model: String,

    // Dispatch form
    dispatch_title: String,
    dispatch_prompt: String,
    dispatch_agent_id: String, // "" => auto-pick

    // Prompt bar (quick orchestrate/dispatch)
    prompt_bar_text: String,

    // Voice (Groq Whisper)
    voice_busy: bool,
    voice_status: String,
    voice_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,

    // Onboarding (BYOA provider)
    onboard_provider_name: String,
    onboard_base_url: String,
    onboard_auth_ref: String,
    onboard_model_id: String,

    // Vault form
    new_vault_name: String,
    new_secret_vault_id: String,
    new_secret_label: String,
    new_secret_auth_ref: String,
    link_vault_id: String,

    // Selection / detail
    selected_task_id: Option<String>,
    selected_agent_id: Option<String>,
    selected_agent_tasks: Vec<TaskRun>,
    selected_agent_events: Vec<EventRecord>,
}

impl JanusApp {
    pub fn new(db: Db) -> Self {
        let mut app = Self {
            db: Arc::new(db),
            agents: Vec::new(),
            tasks: Vec::new(),
            events: Vec::new(),
            providers: Vec::new(),
            models: Vec::new(),
            vaults: Vec::new(),
            vault_secrets: Vec::new(),
            agent_vault_links: Vec::new(),
            last_refresh: None,
            status_line: "Ready.".to_string(),
            show_new_agent_form: false,
            new_agent_name: String::new(),
            new_agent_description: String::new(),
            new_agent_model: String::new(),
            dispatch_title: String::new(),
            dispatch_prompt: String::new(),
            dispatch_agent_id: String::new(),
            prompt_bar_text: String::new(),
            voice_busy: false,
            voice_status: "Voice: ready (Alt+Space)".to_string(),
            voice_rx: None,
            onboard_provider_name: "Groq (OpenAI-compatible)".to_string(),
            onboard_base_url: "https://api.groq.com/openai/v1".to_string(),
            onboard_auth_ref: "env:GROQ_API_KEY".to_string(),
            onboard_model_id: "openai/gpt-oss-20b".to_string(),
            new_vault_name: String::new(),
            new_secret_vault_id: String::new(),
            new_secret_label: String::new(),
            new_secret_auth_ref: String::new(),
            link_vault_id: String::new(),
            selected_task_id: None,
            selected_agent_id: None,
            selected_agent_tasks: Vec::new(),
            selected_agent_events: Vec::new(),
        };
        app.bootstrap_groq_if_available();
        app.refresh();
        app
    }

    pub fn with_cc(self, _cc: &eframe::CreationContext<'_>) -> Self {
        self
    }

    fn refresh(&mut self) {
        match self.db.list_agents() {
            Ok(v) => self.agents = v,
            Err(e) => self.status_line = format!("Refresh error (agents): {e}"),
        }
        match self.db.list_tasks() {
            Ok(v) => self.tasks = v,
            Err(e) => self.status_line = format!("Refresh error (tasks): {e}"),
        }
        match self.db.list_events(100) {
            Ok(v) => self.events = v,
            Err(e) => self.status_line = format!("Refresh error (events): {e}"),
        }
        match self.db.list_providers() {
            Ok(v) => self.providers = v,
            Err(e) => self.status_line = format!("Refresh error (providers): {e}"),
        }
        match self.db.list_models() {
            Ok(v) => self.models = v,
            Err(e) => self.status_line = format!("Refresh error (models): {e}"),
        }
        match self.db.list_vaults() {
            Ok(v) => self.vaults = v,
            Err(e) => self.status_line = format!("Refresh error (vaults): {e}"),
        }
        match self.db.list_vault_secrets_all() {
            Ok(v) => self.vault_secrets = v,
            Err(e) => self.status_line = format!("Refresh error (vault secrets): {e}"),
        }
        match self.db.list_agent_vault_links() {
            Ok(v) => self.agent_vault_links = v,
            Err(e) => self.status_line = format!("Refresh error (vault links): {e}"),
        }

        // keep selections valid
        if let Some(id) = &self.selected_agent_id {
            if !self.agents.iter().any(|a| &a.id == id) {
                self.selected_agent_id = None;
            }
        }
        if self.selected_agent_id.is_none() {
            self.selected_agent_id = self.agents.first().map(|a| a.id.clone());
        }
        if !self.new_secret_vault_id.is_empty()
            && !self.vaults.iter().any(|v| v.id == self.new_secret_vault_id)
        {
            self.new_secret_vault_id.clear();
        }
        if !self.link_vault_id.is_empty()
            && !self.vaults.iter().any(|v| v.id == self.link_vault_id)
        {
            self.link_vault_id.clear();
        }
        if let Some(agent_id) = self.selected_agent_id.clone() {
            self.selected_agent_tasks = self.db.list_tasks_for_agent(&agent_id, 20).unwrap_or_default();
            self.selected_agent_events = self.db.list_events_for_agent(&agent_id, 30).unwrap_or_default();
        } else {
            self.selected_agent_tasks.clear();
            self.selected_agent_events.clear();
        }
        self.last_refresh = Some(Instant::now());
    }

    fn refresh_if_due(&mut self) {
        let due = self
            .last_refresh
            .map(|t| t.elapsed() >= Duration::from_secs(3))
            .unwrap_or(true);
        if due {
            self.refresh();
        }
    }

    fn create_agent(&mut self) {
        let name = self.new_agent_name.trim().to_string();
        if name.is_empty() {
            self.status_line = "Agent name is required.".to_string();
            return;
        }
        let desc = {
            let d = self.new_agent_description.trim();
            if d.is_empty() {
                None
            } else {
                Some(d.to_string())
            }
        };
        let mut agent = Agent::new(name.clone(), desc);
        let model = self.new_agent_model.trim();
        if !model.is_empty() {
            agent.model_id = Some(model.to_string());
        }
        match self.db.insert_agent(&agent) {
            Ok(()) => {
                let _ = self.db.insert_event(&EventRecord::new(
                    None,
                    Some(agent.id.clone()),
                    "info",
                    format!("Agent created: {name}"),
                ));
                self.status_line = format!("Agent created: {name}");
                self.new_agent_name.clear();
                self.new_agent_description.clear();
                self.new_agent_model.clear();
                self.refresh();
            }
            Err(e) => {
                self.status_line = format!("Failed to create agent: {e}");
            }
        }
    }

    fn add_onboarding_provider(&mut self) {
        let name = self.onboard_provider_name.trim().to_string();
        let base_url = self.onboard_base_url.trim().to_string();
        let auth_ref = self.onboard_auth_ref.trim().to_string();
        let model_id = self.onboard_model_id.trim().to_string();

        if name.is_empty() {
            self.status_line = "Provider name is required.".to_string();
            return;
        }
        if base_url.is_empty() {
            self.status_line = "Base URL is required (OpenAI-compatible endpoint).".to_string();
            return;
        }
        if !(auth_ref.starts_with("env:") && auth_ref.len() > 4) {
            self.status_line = "Auth ref must be an env ref like env:GROQ_API_KEY (no raw secrets).".to_string();
            return;
        }
        if model_id.is_empty() {
            self.status_line = "Model ID is required.".to_string();
            return;
        }

        let provider = Provider::new(
            name.clone(),
            ProviderKind::OpenAiCompatible,
            Some(base_url.clone()),
            Some(auth_ref.clone()),
        );
        if let Err(e) = self.db.insert_provider(&provider) {
            self.status_line = format!("Failed to save provider: {e}");
            return;
        }

        let model = Model {
            id: uuid::Uuid::new_v4().to_string(),
            provider_id: provider.id.clone(),
            model_id: model_id.clone(),
            display_name: model_id.clone(),
            context_window: None,
            supports_tools: false,
            supports_streaming: false,
            availability: "unknown".to_string(),
            enabled: true,
        };
        if let Err(e) = self.db.insert_model(&model) {
            self.status_line = format!("Provider saved, but model save failed: {e}");
            self.refresh();
            return;
        }

        // Auto-assign to orchestrator when it has no model yet (keeps first-run functional).
        if let Ok(agents) = self.db.list_agents() {
            if let Some(orch) = agents.iter().find(|a| a.name.eq_ignore_ascii_case("orchestrator")) {
                if orch.model_id.is_none() {
                    let _ = self.db.update_agent_model(&orch.id, Some(&provider.id), Some(&model.id));
                }
            }
        }

        let _ = self.db.insert_event(&EventRecord::new(
            None,
            None,
            "info",
            format!("Onboarding: provider configured ({name}, {auth_ref}) and model {model_id} added"),
        ));
        self.status_line = format!("Provider '{name}' connected (BYOA). Model '{model_id}' saved.");
        self.refresh();
    }

    fn bootstrap_groq_if_available(&mut self) {
        // Convenience: if user already set GROQ_API_KEY in env/.env, preconfigure Groq + model.
        // This stores only env ref, never the secret.
        if self.db.list_providers().ok().map(|v| !v.is_empty()).unwrap_or(false) {
            return;
        }
        if env_or_dotenv("GROQ_API_KEY").is_none() {
            return;
        }
        let provider = Provider::new(
            "Groq (OpenAI-compatible)".to_string(),
            ProviderKind::OpenAiCompatible,
            Some("https://api.groq.com/openai/v1".to_string()),
            Some("env:GROQ_API_KEY".to_string()),
        );
        if self.db.insert_provider(&provider).is_err() {
            return;
        }
        let model = Model {
            id: uuid::Uuid::new_v4().to_string(),
            provider_id: provider.id.clone(),
            model_id: "openai/gpt-oss-20b".to_string(),
            display_name: "openai/gpt-oss-20b".to_string(),
            context_window: None,
            supports_tools: false,
            supports_streaming: false,
            availability: "api_key".to_string(),
            enabled: true,
        };
        if self.db.insert_model(&model).is_err() {
            return;
        }
        if let Ok(agents) = self.db.list_agents() {
            if let Some(orch) = agents.iter().find(|a| a.name.eq_ignore_ascii_case("orchestrator")) {
                let _ = self.db.update_agent_model(&orch.id, Some(&provider.id), Some(&model.id));
            }
        }
        let _ = self.db.insert_event(&EventRecord::new(
            None,
            None,
            "info",
            "Bootstrap: GROQ_API_KEY detected; Groq provider/model preconfigured (env ref only)".to_string(),
        ));
        self.status_line = "Groq detected from env/.env (configured via env ref).".to_string();
    }

    fn dispatch_task(&mut self) {
        let prompt = self.dispatch_prompt.trim().to_string();
        if prompt.is_empty() {
            self.status_line = "Prompt is required to dispatch a task.".to_string();
            return;
        }

        let agent = match self.resolve_dispatch_agent() {
            Ok(a) => a,
            Err(e) => {
                self.status_line = format!("Dispatch failed (agent): {e}");
                return;
            }
        };

        let title = {
            let t = self.dispatch_title.trim();
            if !t.is_empty() {
                t.to_string()
            } else {
                prompt
                    .lines()
                    .next()
                    .unwrap_or("Task")
                    .chars()
                    .take(60)
                    .collect::<String>()
            }
        };

        let task = TaskRun::new(title.clone(), prompt.clone(), Some(agent.id.clone()), None);

        if let Err(e) = self.db.insert_task(&task) {
            self.status_line = format!("Failed to insert task: {e}");
            return;
        }
        let _ = self.db.insert_event(&EventRecord::new(
            Some(task.id.clone()),
            Some(agent.id.clone()),
            "info",
            format!("Task queued: {title} -> agent {}", agent.name),
        ));
        let _ = self
            .db
            .update_agent_status(&agent.id, &AgentStatus::Running);

        let db = Arc::clone(&self.db);
        let task_id = task.id.clone();
        let agent_id = agent.id.clone();
        std::thread::spawn(move || {
            run_task(db, task_id, agent_id);
        });

        self.status_line = format!("Dispatched task '{title}' to agent '{}'.", agent.name);
        self.dispatch_title.clear();
        self.dispatch_prompt.clear();
        self.selected_task_id = Some(task.id);
        self.refresh();
    }

    fn resolve_dispatch_agent(&mut self) -> anyhow::Result<Agent> {
        let selected = self.dispatch_agent_id.trim().to_string();
        if !selected.is_empty() && selected != "auto" {
            if let Some(agent) = self.db.get_agent(&selected)? {
                return Ok(agent);
            }
            // fall through to auto-pick if stale selection
        }

        // auto-pick: prefer an idle agent
        let agents = self.db.list_agents()?;
        if let Some(agent) = agents
            .iter()
            .find(|a| a.status == AgentStatus::Idle)
            .cloned()
        {
            return Ok(agent);
        }
        if let Some(agent) = agents.first().cloned() {
            return Ok(agent);
        }

        // no agents at all: create default
        let agent = Agent::new(
            "default-agent".to_string(),
            Some("Auto-created default agent".to_string()),
        );
        self.db.insert_agent(&agent)?;
        let _ = self.db.insert_event(&EventRecord::new(
            None,
            Some(agent.id.clone()),
            "info",
            "Default agent auto-created for dispatch",
        ));
        Ok(agent)
    }

    fn set_agent_status(&mut self, agent_id: &str, status: AgentStatus) {
        match self.db.update_agent_status(agent_id, &status) {
            Ok(()) => {
                let _ = self.db.insert_event(&EventRecord::new(
                    None,
                    Some(agent_id.to_string()),
                    "info",
                    format!("Agent status set to {}", status_label(&status)),
                ));
                self.status_line = format!("Agent {} -> {}", short_id(agent_id), status_label(&status));
                self.refresh();
            }
            Err(e) => {
                self.status_line = format!("Failed to update agent status: {e}");
            }
        }
    }

    fn dispatch_prompt_bar(&mut self) {
        let prompt = self.prompt_bar_text.trim().to_string();
        if prompt.is_empty() {
            self.status_line = "Prompt bar is empty.".to_string();
            return;
        }

        // Prefer selected agent; otherwise orchestrator; otherwise auto-pick.
        let target = if let Some(id) = self.selected_agent_id.clone() {
            self.db.get_agent(&id).ok().flatten()
        } else {
            None
        };
        let agent = if let Some(a) = target {
            a
        } else {
            // try orchestrator by name
            let orch = self
                .agents
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case("orchestrator"))
                .cloned();
            if let Some(a) = orch {
                a
            } else {
                match self.resolve_dispatch_agent() {
                    Ok(a) => a,
                    Err(e) => {
                        self.status_line = format!("Dispatch failed (agent): {e}");
                        return;
                    }
                }
            }
        };

        let title = prompt
            .lines()
            .next()
            .unwrap_or("Prompt")
            .chars()
            .take(60)
            .collect::<String>();
        let task = TaskRun::new(title.clone(), prompt.clone(), Some(agent.id.clone()), None);
        if let Err(e) = self.db.insert_task(&task) {
            self.status_line = format!("Failed to insert task: {e}");
            return;
        }
        let _ = self.db.insert_event(&EventRecord::new(
            Some(task.id.clone()),
            Some(agent.id.clone()),
            "info",
            format!("Prompt dispatched: {title} -> {}", agent.name),
        ));
        let _ = self
            .db
            .update_agent_status(&agent.id, &AgentStatus::Running);

        let db = Arc::clone(&self.db);
        let task_id = task.id.clone();
        let agent_id = agent.id.clone();
        let agent_id_for_thread = agent_id.clone();
        std::thread::spawn(move || {
            run_task(db, task_id, agent_id_for_thread);
        });

        self.status_line = format!("Dispatched prompt to '{}'.", agent.name);
        self.prompt_bar_text.clear();
        self.selected_task_id = Some(task.id);
        self.selected_agent_id = Some(agent_id);
        self.refresh();
    }

    fn create_vault(&mut self) {
        let name = self.new_vault_name.trim().to_string();
        if name.is_empty() {
            self.status_line = "Vault name is required.".to_string();
            return;
        }
        let vault = Vault::new(name.clone());
        match self.db.insert_vault(&vault) {
            Ok(()) => {
                let _ = self.db.insert_event(&EventRecord::new(
                    None,
                    None,
                    "info",
                    format!("Vault created: {name}"),
                ));
                self.status_line = format!("Vault created: {name}");
                self.new_vault_name.clear();
                self.refresh();
                if self.new_secret_vault_id.is_empty() {
                    self.new_secret_vault_id = vault.id;
                }
            }
            Err(e) => self.status_line = format!("Failed to create vault: {e}"),
        }
    }

    fn add_vault_secret(&mut self) {
        let vault_id = self.new_secret_vault_id.trim().to_string();
        let label = self.new_secret_label.trim().to_string();
        let auth_ref = self.new_secret_auth_ref.trim().to_string();
        if vault_id.is_empty() {
            self.status_line = "Select a vault for the secret.".to_string();
            return;
        }
        if label.is_empty() {
            self.status_line = "Secret label is required.".to_string();
            return;
        }
        if !(auth_ref.starts_with("env:") && auth_ref.len() > 4) {
            self.status_line =
                "Secret auth ref must be env:VAR_NAME (no raw secrets).".to_string();
            return;
        }
        let secret = VaultSecret::new(vault_id.clone(), label.clone(), auth_ref.clone());
        match self.db.insert_vault_secret(&secret) {
            Ok(()) => {
                let _ = self.db.insert_event(&EventRecord::new(
                    None,
                    None,
                    "info",
                    format!("Vault secret added: {label} ({auth_ref})"),
                ));
                self.status_line = format!("Secret '{label}' added (ref: {auth_ref}).");
                self.new_secret_label.clear();
                self.new_secret_auth_ref.clear();
                self.refresh();
            }
            Err(e) => self.status_line = format!("Failed to add secret: {e}"),
        }
    }

    fn poll_voice_result(&mut self) {
        let Some(rx) = &self.voice_rx else { return; };
        match rx.try_recv() {
            Ok(Ok(text)) => {
                let t = text.trim();
                if !t.is_empty() {
                    if !self.prompt_bar_text.trim().is_empty() {
                        self.prompt_bar_text.push(' ');
                    }
                    self.prompt_bar_text.push_str(t);
                    self.voice_status = "Voice: transcribed (ready)".to_string();
                    self.status_line = "Voice transcript added to prompt bar.".to_string();
                } else {
                    self.voice_status = "Voice: no speech detected".to_string();
                }
                self.voice_busy = false;
                self.voice_rx = None;
            }
            Ok(Err(e)) => {
                self.voice_status = format!("Voice error: {e}");
                self.status_line = "Voice capture/transcription failed.".to_string();
                self.voice_busy = false;
                self.voice_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.voice_status = "Voice: worker disconnected".to_string();
                self.voice_busy = false;
                self.voice_rx = None;
            }
        }
    }

    fn start_voice_capture(&mut self) {
        if self.voice_busy {
            return;
        }
        let api_key = match resolve_voice_api_key() {
            Ok(k) => k,
            Err(e) => {
                self.voice_status = format!("Voice unavailable: {e}");
                self.status_line = "Set GROQ_API_KEY in env/.env (env ref only).".to_string();
                return;
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.voice_rx = Some(rx);
        self.voice_busy = true;
        self.voice_status = "Voice: recording 6s... speak now".to_string();
        std::thread::spawn(move || {
            let res = record_and_transcribe_groq(&api_key, 6);
            let _ = tx.send(res);
        });
    }

    fn link_selected_agent_to_vault(&mut self) {
        let Some(agent_id) = self.selected_agent_id.clone() else {
            self.status_line = "Select an agent to link.".to_string();
            return;
        };
        let vault_id = self.link_vault_id.trim().to_string();
        if vault_id.is_empty() {
            self.status_line = "Select a vault to link.".to_string();
            return;
        }
        match self.db.link_agent_vault(&agent_id, &vault_id) {
            Ok(()) => {
                let agent_name = self
                    .agents
                    .iter()
                    .find(|a| a.id == agent_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| short_id(&agent_id));
                let vault_name = self
                    .vaults
                    .iter()
                    .find(|v| v.id == vault_id)
                    .map(|v| v.name.clone())
                    .unwrap_or_else(|| short_id(&vault_id));
                let _ = self.db.insert_event(&EventRecord::new(
                    None,
                    Some(agent_id.clone()),
                    "info",
                    format!("Linked agent '{agent_name}' to vault '{vault_name}'"),
                ));
                self.status_line = format!("Linked '{agent_name}' -> vault '{vault_name}'.");
                self.refresh();
            }
            Err(e) => self.status_line = format!("Failed to link agent/vault: {e}"),
        }
    }

    fn selected_agent(&self) -> Option<&Agent> {
        let id = self.selected_agent_id.as_ref()?;
        self.agents.iter().find(|a| &a.id == id)
    }

    fn stats(&self) -> (usize, usize, usize, usize, usize, usize) {
        let agents_total = self.agents.len();
        let agents_running = self
            .agents
            .iter()
            .filter(|a| a.status == AgentStatus::Running)
            .count();
        let agents_idle = self
            .agents
            .iter()
            .filter(|a| a.status == AgentStatus::Idle)
            .count();
        let tasks_total = self.tasks.len();
        let tasks_completed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();
        let tasks_failed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count();
        (
            agents_total,
            agents_running,
            agents_idle,
            tasks_total,
            tasks_completed,
            tasks_failed,
        )
    }

    fn render_top(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("JANUS-RS").strong().size(28.0));
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("local control plane / low-resource native app")
                            .color(Color32::from_rgb(150, 150, 150)),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Refresh").clicked() {
                        self.refresh();
                        self.status_line = "Refreshed.".to_string();
                    }
                    ui.label(
                        RichText::new("DB: local")
                            .color(Color32::from_rgb(140, 140, 140))
                            .small(),
                    );
                });
            });

            ui.add_space(4.0);
            let (agents_total, agents_running, agents_idle, tasks_total, tasks_completed, tasks_failed) =
                self.stats();
            ui.horizontal_wrapped(|ui| {
                stat_chip(ui, "Agents", &agents_total.to_string(), Color32::from_rgb(90, 140, 220));
                stat_chip(ui, "Running", &agents_running.to_string(), Color32::from_rgb(80, 170, 255));
                stat_chip(ui, "Idle", &agents_idle.to_string(), Color32::from_rgb(120, 190, 120));
                ui.separator();
                stat_chip(ui, "Tasks", &tasks_total.to_string(), Color32::from_rgb(200, 170, 90));
                stat_chip(ui, "Completed", &tasks_completed.to_string(), Color32::from_rgb(120, 200, 120));
                stat_chip(ui, "Failed", &tasks_failed.to_string(), Color32::from_rgb(230, 100, 100));
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Status:").color(Color32::from_rgb(160, 160, 160)));
                ui.label(&self.status_line);
            });
            ui.add_space(6.0);
        });
    }

    fn render_onboarding(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(30, 34, 42))
            .stroke(egui::Stroke::new(1.0, Color32::from_rgb(90, 140, 220)));
        frame.show(ui, |ui| {
            ui.label(RichText::new("Onboarding: connect a provider (BYOA)").strong().size(18.0));
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "No provider is configured yet. Add an OpenAI-compatible provider to enable real model calls. Janus-RS stores only an env var reference (e.g. env:GROQ_API_KEY), never the secret value.",
                )
                .color(Color32::from_rgb(185, 185, 185)),
            );
            ui.add_space(8.0);

            egui::Grid::new("onboarding_provider_grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Provider name");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.onboard_provider_name)
                            .hint_text("Groq (OpenAI-compatible)")
                            .desired_width(420.0),
                    );
                    ui.end_row();

                    ui.label("Base URL");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.onboard_base_url)
                            .hint_text("https://api.groq.com/openai/v1")
                            .desired_width(420.0),
                    );
                    ui.end_row();

                    ui.label("Auth ref (env only)");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.onboard_auth_ref)
                            .hint_text("env:GROQ_API_KEY")
                            .desired_width(420.0),
                    );
                    ui.end_row();

                    ui.label("Model ID");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.onboard_model_id)
                            .hint_text("openai/gpt-oss-20b")
                            .desired_width(420.0),
                    );
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Connect Provider (Save)").clicked() {
                    self.add_onboarding_provider();
                }
                ui.label(
                    RichText::new("Tip: set the env var in your shell before launching Janus-RS.")
                        .small()
                        .color(Color32::from_rgb(150, 150, 150)),
                );
            });

            if !self.models.is_empty() || !self.providers.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Configured: {} provider(s), {} model(s).",
                        self.providers.len(),
                        self.models.len()
                    ))
                    .small()
                    .color(Color32::from_rgb(140, 200, 140)),
                );
            }
        });
    }

    fn render_bottom(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_panel")
            .resizable(true)
            .default_height(320.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);

                // Prompt bar: "+" add agent + prompt dispatch + voice
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        let plus = ui.add_sized([32.0, 28.0], egui::Button::new(RichText::new("+").strong()));
                        if plus
                            .on_hover_text("Add an agent")
                            .clicked()
                        {
                            self.show_new_agent_form = !self.show_new_agent_form;
                        }

                        let target_label = self
                            .selected_agent()
                            .map(|a| format!("to {}", a.name))
                            .unwrap_or_else(|| "to orchestrator/auto".to_string());
                        let prompt_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.prompt_bar_text)
                                .hint_text(format!("Prompt ({target_label}) — type or use voice..."))
                                .desired_width(ui.available_width() - 170.0),
                        );

                        let mic_label = if self.voice_busy { "● Rec..." } else { "🎤 Voice" };
                        let mic = ui.add_enabled(!self.voice_busy, egui::Button::new(mic_label));
                        if mic.on_hover_text("Record 6s and transcribe with Groq Whisper (Alt+Space)").clicked() {
                            self.start_voice_capture();
                        }

                        let send_clicked = ui.button("Send").clicked();
                        let enter_pressed = prompt_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if send_clicked || enter_pressed {
                            self.dispatch_prompt_bar();
                        }
                    });
                    ui.label(RichText::new(&self.voice_status).small().color(Color32::from_rgb(140, 140, 140)));
                });

                ui.add_space(6.0);
                ui.columns(3, |cols| {
                    // Dispatch form
                    cols[0].group(|ui| {
                        ui.label(RichText::new("Orchestrate / Dispatch").strong());
                        ui.add_space(4.0);
                        egui::Grid::new("dispatch_grid")
                            .num_columns(2)
                            .spacing([8.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Title");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dispatch_title)
                                        .hint_text("optional short title")
                                        .desired_width(f32::INFINITY),
                                );
                                ui.end_row();

                                ui.label("Agent");
                                let selected_label = if self.dispatch_agent_id.is_empty() {
                                    "auto-pick".to_string()
                                } else {
                                    self.agents
                                        .iter()
                                        .find(|a| a.id == self.dispatch_agent_id)
                                        .map(|a| format!("{} ({})", a.name, short_id(&a.id)))
                                        .unwrap_or_else(|| "auto-pick".to_string())
                                };
                                egui::ComboBox::from_id_salt("dispatch_agent_combo")
                                    .selected_text(selected_label)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.dispatch_agent_id,
                                            String::new(),
                                            "auto-pick",
                                        );
                                        for a in &self.agents {
                                            ui.selectable_value(
                                                &mut self.dispatch_agent_id,
                                                a.id.clone(),
                                                format!("{} ({})", a.name, short_id(&a.id)),
                                            );
                                        }
                                    });
                                ui.end_row();
                            });

                        ui.label("Prompt");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.dispatch_prompt)
                                .hint_text("Describe the task for the agent...")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Dispatch").clicked() {
                                self.dispatch_task();
                            }
                            if ui.button("Clear").clicked() {
                                self.dispatch_title.clear();
                                self.dispatch_prompt.clear();
                                self.dispatch_agent_id.clear();
                            }
                        });
                    });

                    // New agent form (toggled by + but also visible for convenience)
                    cols[1].group(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("New Agent").strong());
                            if ui.small_button(if self.show_new_agent_form { "Hide" } else { "Show" }).clicked() {
                                self.show_new_agent_form = !self.show_new_agent_form;
                            }
                        });
                        if self.show_new_agent_form || self.new_agent_name.trim().len() > 0 {
                            ui.add_space(4.0);
                            egui::Grid::new("agent_grid")
                                .num_columns(2)
                                .spacing([8.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("Name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_agent_name)
                                            .hint_text("agent name")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.end_row();
                                    ui.label("Description");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_agent_description)
                                            .hint_text("what this agent does")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.end_row();
                                    ui.label("Model ID");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_agent_model)
                                            .hint_text("optional model id")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.end_row();
                                });
                            ui.add_space(4.0);
                            if ui.button("Create Agent").clicked() {
                                self.create_agent();
                            }
                        } else {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Press + to add an agent.")
                                    .small()
                                    .color(Color32::from_rgb(150, 150, 150)),
                            );
                        }
                    });

                    // Vault panel
                    cols[2].group(|ui| {
                        ui.label(RichText::new("Vaults (env-ref secrets)").strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_vault_name)
                                    .hint_text("new vault name")
                                    .desired_width(160.0),
                            );
                            if ui.button("Create Vault").clicked() {
                                self.create_vault();
                            }
                        });

                        ui.add_space(4.0);
                        ui.label(RichText::new("Add secret (label + env ref)").small());
                        egui::Grid::new("vault_secret_grid")
                            .num_columns(2)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("Vault");
                                let vault_label = self
                                    .vaults
                                    .iter()
                                    .find(|v| v.id == self.new_secret_vault_id)
                                    .map(|v| v.name.clone())
                                    .unwrap_or_else(|| "select vault".to_string());
                                egui::ComboBox::from_id_salt("secret_vault_combo")
                                    .selected_text(vault_label)
                                    .show_ui(ui, |ui| {
                                        for v in &self.vaults {
                                            ui.selectable_value(
                                                &mut self.new_secret_vault_id,
                                                v.id.clone(),
                                                v.name.clone(),
                                            );
                                        }
                                    });
                                ui.end_row();

                                ui.label("Label");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_secret_label)
                                        .hint_text("e.g. GROQ_API_KEY")
                                        .desired_width(f32::INFINITY),
                                );
                                ui.end_row();

                                ui.label("Auth ref");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_secret_auth_ref)
                                        .hint_text("env:GROQ_API_KEY")
                                        .desired_width(f32::INFINITY),
                                );
                                ui.end_row();
                            });
                        if ui.button("Add Secret").clicked() {
                            self.add_vault_secret();
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(RichText::new("Link selected agent to vault").small());
                        ui.horizontal(|ui| {
                            let vault_label = self
                                .vaults
                                .iter()
                                .find(|v| v.id == self.link_vault_id)
                                .map(|v| v.name.clone())
                                .unwrap_or_else(|| "select vault".to_string());
                            egui::ComboBox::from_id_salt("link_vault_combo")
                                .selected_text(vault_label)
                                .show_ui(ui, |ui| {
                                    for v in &self.vaults {
                                        ui.selectable_value(
                                            &mut self.link_vault_id,
                                            v.id.clone(),
                                            v.name.clone(),
                                        );
                                    }
                                });
                            if ui.button("Link Agent -> Vault").clicked() {
                                self.link_selected_agent_to_vault();
                            }
                        });

                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("vaults_scroll")
                            .max_height(120.0)
                            .show(ui, |ui| {
                                if self.vaults.is_empty() {
                                    ui.label(
                                        RichText::new("No vaults yet.")
                                            .small()
                                            .color(Color32::from_rgb(140, 140, 140)),
                                    );
                                }
                                for v in &self.vaults {
                                    ui.label(RichText::new(&v.name).strong().small());
                                    let secrets: Vec<_> = self
                                        .vault_secrets
                                        .iter()
                                        .filter(|s| s.vault_id == v.id)
                                        .collect();
                                    if secrets.is_empty() {
                                        ui.label(
                                            RichText::new("  (no secrets)")
                                                .small()
                                                .color(Color32::from_rgb(130, 130, 130)),
                                        );
                                    }
                                    for s in secrets {
                                        ui.label(
                                            RichText::new(format!("  - {} = {}", s.label, s.auth_ref))
                                                .small()
                                                .color(Color32::from_rgb(170, 200, 170)),
                                        );
                                    }
                                    let linked: Vec<_> = self
                                        .agent_vault_links
                                        .iter()
                                        .filter(|l| l.vault_id == v.id)
                                        .filter_map(|l| {
                                            self.agents.iter().find(|a| a.id == l.agent_id).map(|a| a.name.clone())
                                        })
                                        .collect();
                                    if !linked.is_empty() {
                                        ui.label(
                                            RichText::new(format!("  linked: {}", linked.join(", ")))
                                                .small()
                                                .color(Color32::from_rgb(150, 180, 230)),
                                        );
                                    }
                                }
                            });
                    });
                });

                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Event Log").strong());
                        ui.label(
                            RichText::new(format!("({} recent)", self.events.len()))
                                .small()
                                .color(Color32::from_rgb(150, 150, 150)),
                        );
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("events_scroll")
                        .max_height(120.0)
                        .stick_to_bottom(false)
                        .show(ui, |ui| {
                            if self.events.is_empty() {
                                ui.label(
                                    RichText::new("No events yet.")
                                        .color(Color32::from_rgb(140, 140, 140)),
                                );
                            }
                            for ev in &self.events {
                                ui.horizontal_wrapped(|ui| {
                                    let lvl_color = match ev.level.as_str() {
                                        "error" => Color32::from_rgb(230, 100, 100),
                                        "warn" | "warning" => Color32::from_rgb(230, 190, 90),
                                        _ => Color32::from_rgb(120, 180, 255),
                                    };
                                    ui.label(RichText::new(format!("[{}]", ev.level)).color(lvl_color).small());
                                    ui.label(
                                        RichText::new(ev.created_at.format("%H:%M:%S").to_string())
                                            .color(Color32::from_rgb(140, 140, 140))
                                            .small(),
                                    );
                                    if let Some(agent_id) = &ev.agent_id {
                                        ui.label(
                                            RichText::new(format!("agent:{}", short_id(agent_id)))
                                                .color(Color32::from_rgb(150, 150, 150))
                                                .small(),
                                        );
                                    }
                                    if let Some(task_id) = &ev.task_id {
                                        ui.label(
                                            RichText::new(format!("task:{}", short_id(task_id)))
                                                .color(Color32::from_rgb(150, 150, 150))
                                                .small(),
                                        );
                                    }
                                    ui.label(ev.message.clone());
                                });
                            }
                        });
                });
                ui.add_space(4.0);
            });
    }

    fn render_central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.providers.is_empty() {
                self.render_onboarding(ui);
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);
            }
            ui.columns(2, |cols| {
                // Left: agents
                cols[0].heading("Agents");
                cols[0].add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("agents_scroll")
                    .auto_shrink([false, false])
                    .show(&mut cols[0], |ui| {
                        if self.agents.is_empty() {
                            ui.label(
                                RichText::new("No agents yet. Create one below.")
                                    .color(Color32::from_rgb(150, 150, 150)),
                            );
                        }
                        let agents_snapshot: Vec<Agent> = self.agents.clone();
                        for agent in &agents_snapshot {
                            let frame = egui::Frame::group(ui.style())
                                .fill(Color32::from_rgb(28, 30, 36))
                                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(55, 60, 72)));
                            frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let is_selected = self.selected_agent_id.as_deref() == Some(agent.id.as_str());
                                    if ui.selectable_label(is_selected, RichText::new(&agent.name).strong().size(16.0)).clicked() {
                                        self.selected_agent_id = Some(agent.id.clone());
                                        self.refresh();
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            status_badge(ui, &agent.status);
                                        },
                                    );
                                });
                                if let Some(desc) = &agent.description {
                                    if !desc.trim().is_empty() {
                                        ui.label(
                                            RichText::new(desc)
                                                .color(Color32::from_rgb(180, 180, 180)),
                                        );
                                    }
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("id: {}", short_id(&agent.id)))
                                            .small()
                                            .color(Color32::from_rgb(130, 130, 130)),
                                    );
                                    if let Some(model) = &agent.model_id {
                                        ui.label(
                                            RichText::new(format!("model: {model}"))
                                                .small()
                                                .color(Color32::from_rgb(150, 190, 230)),
                                        );
                                    }
                                    if let Some(provider) = &agent.provider_id {
                                        ui.label(
                                            RichText::new(format!("provider: {}", short_id(provider)))
                                                .small()
                                                .color(Color32::from_rgb(150, 190, 230)),
                                        );
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.small_button("Set Idle").clicked() {
                                        self.set_agent_status(&agent.id, AgentStatus::Idle);
                                    }
                                    if ui.small_button("Set Offline").clicked() {
                                        self.set_agent_status(&agent.id, AgentStatus::Offline);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });

                // Right: tasks
                cols[1].heading("Task Feed");
                cols[1].add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("tasks_scroll")
                    .auto_shrink([false, false])
                    .show(&mut cols[1], |ui| {
                        if self.tasks.is_empty() {
                            ui.label(
                                RichText::new("No tasks yet. Dispatch one below.")
                                    .color(Color32::from_rgb(150, 150, 150)),
                            );
                        }

                        let tasks_snapshot: Vec<TaskRun> = self.tasks.clone();
                        let mut selected: Option<String> = self.selected_task_id.clone();

                        for task in &tasks_snapshot {
                            let is_selected = selected.as_deref() == Some(task.id.as_str());
                            let frame = egui::Frame::group(ui.style())
                                .fill(if is_selected {
                                    Color32::from_rgb(38, 46, 62)
                                } else {
                                    Color32::from_rgb(28, 30, 36)
                                })
                                .stroke(egui::Stroke::new(
                                    if is_selected { 1.5 } else { 1.0 },
                                    if is_selected {
                                        Color32::from_rgb(100, 160, 255)
                                    } else {
                                        Color32::from_rgb(55, 60, 72)
                                    },
                                ));
                            frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let title = if task.title.trim().is_empty() {
                                        "(untitled task)"
                                    } else {
                                        &task.title
                                    };
                                    if ui
                                        .selectable_label(is_selected, RichText::new(title).strong())
                                        .clicked()
                                    {
                                        if is_selected {
                                            selected = None;
                                        } else {
                                            selected = Some(task.id.clone());
                                        }
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            task_status_badge(ui, &task.status);
                                        },
                                    );
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("id: {}", short_id(&task.id)))
                                            .small()
                                            .color(Color32::from_rgb(130, 130, 130)),
                                    );
                                    if let Some(agent_id) = &task.agent_id {
                                        ui.label(
                                            RichText::new(format!("agent: {}", short_id(agent_id)))
                                                .small()
                                                .color(Color32::from_rgb(150, 190, 230)),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(task.created_at.format("%Y-%m-%d %H:%M:%S UTC").to_string())
                                            .small()
                                            .color(Color32::from_rgb(140, 140, 140)),
                                    );
                                });
                            });
                            ui.add_space(4.0);
                        }

                        self.selected_task_id = selected;

                        if let Some(task_id) = &self.selected_task_id {
                            if let Some(task) = tasks_snapshot.iter().find(|t| &t.id == task_id) {
                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(4.0);
                                ui.label(RichText::new("Task Detail").strong());
                                ui.label(RichText::new(format!("Title: {}", task.title)).strong());
                                ui.label(
                                    RichText::new(format!("Status: {}", task_status_label(&task.status)))
                                        .color(task_status_color(&task.status)),
                                );
                                ui.label(RichText::new("Prompt:").color(Color32::from_rgb(170, 170, 170)));
                                egui::ScrollArea::vertical()
                                    .id_salt("task_prompt_scroll")
                                    .max_height(100.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut task.prompt.clone())
                                                .desired_rows(4)
                                                .desired_width(f32::INFINITY)
                                                .interactive(false),
                                        );
                                    });

                                if let Some(output) = &task.output {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("Output:").color(Color32::from_rgb(140, 210, 140)));
                                    egui::ScrollArea::vertical()
                                        .id_salt("task_output_scroll")
                                        .max_height(160.0)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::TextEdit::multiline(&mut output.clone())
                                                    .desired_rows(6)
                                                    .desired_width(f32::INFINITY)
                                                    .interactive(false),
                                            );
                                        });
                                }
                                if let Some(error) = &task.error {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("Error:").color(Color32::from_rgb(230, 110, 110)));
                                    egui::ScrollArea::vertical()
                                        .id_salt("task_error_scroll")
                                        .max_height(120.0)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::TextEdit::multiline(&mut error.clone())
                                                    .desired_rows(4)
                                                    .desired_width(f32::INFINITY)
                                                    .interactive(false),
                                            );
                                        });
                                }
                            }
                        }

                        // Selected agent sidebar/detail (thinking/output/logs)
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(RichText::new("Selected Agent / Output").strong());
                        if let Some(agent) = self.selected_agent() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&agent.name).strong());
                                status_badge(ui, &agent.status);
                                if let Some(model) = &agent.model_id {
                                    ui.label(RichText::new(format!("model: {model}")).small().color(Color32::from_rgb(150, 190, 230)));
                                }
                            });
                            let linked: Vec<String> = self.agent_vault_links.iter()
                                .filter(|l| l.agent_id == agent.id)
                                .filter_map(|l| self.vaults.iter().find(|v| v.id == l.vault_id).map(|v| v.name.clone()))
                                .collect();
                            if !linked.is_empty() {
                                ui.label(RichText::new(format!("vault access: {}", linked.join(", "))).small().color(Color32::from_rgb(150, 180, 230)));
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new("Recent output / thinking").small().color(Color32::from_rgb(170,170,170)));
                            egui::ScrollArea::vertical().id_salt("agent_output_scroll").max_height(140.0).show(ui, |ui| {
                                if self.selected_agent_tasks.is_empty() {
                                    ui.label(RichText::new("No tasks for this agent yet.").small().color(Color32::from_rgb(140,140,140)));
                                }
                                for t in &self.selected_agent_tasks {
                                    ui.label(RichText::new(format!("[{}] {}", task_status_label(&t.status), t.title)).small().strong());
                                    if let Some(out) = &t.output {
                                        ui.label(RichText::new(truncate_for_status(out, 500)).small());
                                    } else if let Some(err) = &t.error {
                                        ui.label(RichText::new(format!("error: {}", truncate_for_status(err, 300))).small().color(Color32::from_rgb(230,110,110)));
                                    } else {
                                        ui.label(RichText::new("(no output yet)").small().color(Color32::from_rgb(140,140,140)));
                                    }
                                    ui.add_space(2.0);
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new("Recent logs").small().color(Color32::from_rgb(170,170,170)));
                            egui::ScrollArea::vertical().id_salt("agent_logs_scroll").max_height(100.0).show(ui, |ui| {
                                for ev in &self.selected_agent_events {
                                    ui.label(RichText::new(format!("{} [{}] {}", ev.created_at.format("%H:%M:%S"), ev.level, ev.message)).small());
                                }
                            });
                        } else {
                            ui.label(RichText::new("Select an agent to see output/logs.").color(Color32::from_rgb(140,140,140)));
                        }
                    });
            });
        });
    }
}

impl eframe::App for JanusApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_voice_result();
        self.refresh_if_due();
        let alt_space = ctx.input(|i| i.key_pressed(egui::Key::Space) && i.modifiers.alt);
        if alt_space && !self.voice_busy {
            self.start_voice_capture();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        self.render_top(ctx);
        self.render_bottom(ctx);
        self.render_central(ctx);
    }
}

fn run_task(db: Arc<Db>, task_id: String, agent_id: String) {
    let _ = db.update_task(&task_id, &TaskStatus::Running, None, None);
    let _ = db.update_agent_status(&agent_id, &AgentStatus::Running);
    let _ = db.insert_event(&EventRecord::new(
        Some(task_id.clone()),
        Some(agent_id.clone()),
        "info",
        "Task started",
    ));

    let result = execute_task(&db, &task_id, &agent_id);

    match result {
        Ok(output) => {
            let _ = db.update_task(&task_id, &TaskStatus::Completed, Some(&output), None);
            let _ = db.update_agent_status(&agent_id, &AgentStatus::Idle);
            let _ = db.insert_event(&EventRecord::new(
                Some(task_id.clone()),
                Some(agent_id.clone()),
                "info",
                "Task completed",
            ));
        }
        Err(err) => {
            let _ = db.update_task(&task_id, &TaskStatus::Failed, None, Some(&err));
            let _ = db.update_agent_status(&agent_id, &AgentStatus::Idle);
            let _ = db.insert_event(&EventRecord::new(
                Some(task_id.clone()),
                Some(agent_id.clone()),
                "error",
                format!("Task failed: {err}"),
            ));
        }
    }
}

fn execute_task(db: &Db, task_id: &str, agent_id: &str) -> Result<String, String> {
    let task = db
        .get_task(task_id)
        .map_err(|e| format!("db get_task: {e}"))?
        .ok_or_else(|| "task not found".to_string())?;
    let agent = db
        .get_agent(agent_id)
        .map_err(|e| format!("db get_agent: {e}"))?
        .ok_or_else(|| "agent not found".to_string())?;

    let providers = db.list_providers().map_err(|e| format!("db list_providers: {e}"))?;
    let models = db.list_models().map_err(|e| format!("db list_models: {e}"))?;

    let provider = agent
        .provider_id
        .as_ref()
        .and_then(|pid| providers.iter().find(|p| &p.id == pid).cloned());
    let model = agent
        .model_id
        .as_ref()
        .and_then(|mid| {
            models
                .iter()
                .find(|m| &m.id == mid || &m.model_id == mid)
                .cloned()
        })
        .or_else(|| {
            // If agent has a raw model_id string but no model record, try to use it directly
            // when a provider is present.
            None
        });

    let base_url = provider
        .as_ref()
        .and_then(|p| p.base_url.clone())
        .filter(|s| !s.trim().is_empty());

    let model_name = model
        .as_ref()
        .map(|m| m.model_id.clone())
        .or_else(|| agent.model_id.clone())
        .filter(|s| !s.trim().is_empty());

    if let (Some(base_url), Some(model_name)) = (base_url, model_name) {
        return call_openai_compatible(&base_url, &model_name, provider.as_ref(), &agent, &task);
    }

    Ok(format!(
        "[stub execution]\nagent: {} ({})\nmodel: {}\nprovider: {}\n\nPrompt:\n{}\n\n(No provider base_url configured; task recorded locally.)",
        agent.name,
        agent.id,
        agent.model_id.clone().unwrap_or_else(|| "(none)".to_string()),
        agent.provider_id.clone().unwrap_or_else(|| "(none)".to_string()),
        task.prompt
    ))
}

fn call_openai_compatible(
    base_url: &str,
    model_name: &str,
    provider: Option<&janus_core::Provider>,
    agent: &Agent,
    task: &TaskRun,
) -> Result<String, String> {
    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));

    let mut messages: Vec<serde_json::Value> = Vec::new();
    if let Some(system_prompt) = agent
        .system_prompt
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        messages.push(serde_json::json!({
            "role": "system",
            "content": system_prompt
        }));
    }
    messages.push(serde_json::json!({
        "role": "user",
        "content": task.prompt
    }));

    let body = serde_json::json!({
        "model": model_name,
        "messages": messages,
        "stream": false
    });

    let mut req = ureq::post(&endpoint).set("Content-Type", "application/json");
    if let Some(provider) = provider {
        if let Some(auth_ref) = provider.auth_ref.as_ref() {
            if let Some(env_name) = auth_ref.strip_prefix("env:") {
                let env_name = env_name.trim();
                if !env_name.is_empty() {
                    if let Some(value) = env_or_dotenv(env_name) {
                        req = req.set("Authorization", &format!("Bearer {}", value));
                    }
                }
            }
        }
    }

    let response = req.send_json(body).map_err(|e| match e {
        ureq::Error::Status(code, resp) => {
            let body_text = resp.into_string().unwrap_or_default();
            let snippet: String = body_text.chars().take(500).collect();
            format!("http {code} from provider: {snippet}")
        }
        other => format!("request error: {other}"),
    })?;

    let value: serde_json::Value = response
        .into_json()
        .map_err(|e| format!("invalid json response: {e}"))?;

    let content = value
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());

    if let Some(text) = content {
        return Ok(text);
    }

    // Fallback: some providers return choices[0].text
    if let Some(text) = value
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("text"))
        .and_then(|c| c.as_str())
    {
        return Ok(text.to_string());
    }

    Err(format!(
        "provider response missing choices[0].message.content: {}",
        truncate_for_status(&value.to_string(), 500)
    ))
}

fn env_or_dotenv(name: &str) -> Option<String> {
    if let Ok(v) = std::env::var(name) {
        let t = v.trim().to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    let content = std::fs::read_to_string(".env").ok()?;
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(&format!("{name}=")) {
            let val = rest.trim().trim_matches('"').trim_matches('\'').to_string();
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

fn resolve_voice_api_key() -> Result<String, String> {
    env_or_dotenv("GROQ_API_KEY").ok_or_else(|| "GROQ_API_KEY not found (set env or .env)".to_string())
}

fn record_and_transcribe_groq(api_key: &str, seconds: u32) -> Result<String, String> {
    let out = "/tmp/opencode/janus_voice.wav";
    let _ = std::fs::create_dir_all("/tmp/opencode");

    let rec = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "pulse",
            "-i",
            "default",
            "-t",
            &seconds.to_string(),
            "-ac",
            "1",
            "-ar",
            "16000",
            out,
        ])
        .output()
        .map_err(|e| format!("ffmpeg record failed: {e}"))?;
    if !rec.status.success() {
        let err = String::from_utf8_lossy(&rec.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "ffmpeg recording failed".to_string()
        } else {
            format!("ffmpeg: {err}")
        });
    }

    let curl = std::process::Command::new("curl")
        .args([
            "-sS",
            "https://api.groq.com/openai/v1/audio/transcriptions",
            "-H",
            &format!("Authorization: Bearer {api_key}"),
            "-F",
            &format!("file=@{out}"),
            "-F",
            "model=whisper-large-v3-turbo",
            "-F",
            "response_format=text",
        ])
        .output()
        .map_err(|e| format!("curl transcription failed: {e}"))?;

    if !curl.status.success() {
        let err = String::from_utf8_lossy(&curl.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "transcription request failed".to_string()
        } else {
            err
        });
    }
    let text = String::from_utf8_lossy(&curl.stdout).trim().to_string();
    if text.is_empty() {
        return Err("empty transcription response".to_string());
    }
    // Groq may return JSON error as text body; surface it plainly.
    if text.starts_with('{') && text.contains("\"error\"") {
        return Err(truncate_for_status(&text, 300));
    }
    Ok(text)
}

fn stat_chip(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgb(34, 36, 42))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(60, 64, 74)))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .rounding(egui::Rounding::same(6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).color(Color32::from_rgb(170, 170, 170)).small());
                ui.label(RichText::new(value).color(color).strong());
            });
        });
    ui.add_space(4.0);
}

fn status_badge(ui: &mut egui::Ui, status: &AgentStatus) {
    let (label, color) = match status {
        AgentStatus::Idle => ("IDLE", Color32::from_rgb(120, 200, 130)),
        AgentStatus::Running => ("RUNNING", Color32::from_rgb(90, 170, 255)),
        AgentStatus::Error => ("ERROR", Color32::from_rgb(235, 95, 95)),
        AgentStatus::Offline => ("OFFLINE", Color32::from_rgb(145, 145, 145)),
    };
    ui.label(
        RichText::new(label)
            .color(color)
            .strong()
            .small(),
    );
}

fn task_status_badge(ui: &mut egui::Ui, status: &TaskStatus) {
    let label = task_status_label(status);
    let color = task_status_color(status);
    ui.label(RichText::new(label).color(color).strong().small());
}

fn task_status_label(status: &TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "PENDING",
        TaskStatus::Running => "RUNNING",
        TaskStatus::Completed => "COMPLETED",
        TaskStatus::Failed => "FAILED",
        TaskStatus::Cancelled => "CANCELLED",
    }
}

fn task_status_color(status: &TaskStatus) -> Color32 {
    match status {
        TaskStatus::Pending => Color32::from_rgb(210, 180, 90),
        TaskStatus::Running => Color32::from_rgb(90, 170, 255),
        TaskStatus::Completed => Color32::from_rgb(120, 200, 130),
        TaskStatus::Failed => Color32::from_rgb(235, 95, 95),
        TaskStatus::Cancelled => Color32::from_rgb(160, 160, 160),
    }
}

fn status_label(status: &AgentStatus) -> &'static str {
    match status {
        AgentStatus::Idle => "idle",
        AgentStatus::Running => "running",
        AgentStatus::Error => "error",
        AgentStatus::Offline => "offline",
    }
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

fn truncate_for_status(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push_str("...");
        out
    }
}
