use std::convert::Infallible;
use std::time::Duration;

use janus_core::{
    Agent, AgentStatus, EventRecord, Harness, Model, Provider, ProviderKind, TaskRun, TaskStatus, Workspace,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, Request, StatusCode},
    middleware::{self, Next},
    response::{sse::{Event, KeepAlive, Sse}, IntoResponse, Response},
    routing::{get, patch, post},
    Json, Router,
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::{cors::CorsLayer, services::{ServeDir, ServeFile}};

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/board", get(board))
        .route("/workspaces", get(list_workspaces).post(create_workspace))
        .route("/providers", get(list_providers).post(create_provider))
        .route("/models", get(list_models).post(create_model))
        .route("/harnesses", get(list_harnesses).post(create_harness))
        .route("/agents", get(list_agents).post(create_agent))
        .route("/agents/{id}/status", patch(set_agent_status))
        .route("/tasks", get(list_tasks).post(create_task))
        .route("/events", get(list_events))
        .route("/events/stream", get(events_stream))
        .route("/orchestrate", post(orchestrate))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));

    let static_dir = std::env::var("WEB_DIR").unwrap_or_else(|_| "./web".to_string());
    let serve = ServeDir::new(&static_dir).not_found_service(ServeFile::new(format!("{static_dir}/index.html")));

    Router::new()
        .nest("/api", api)
        .fallback_service(serve)
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn auth(State(state): State<AppState>, headers: HeaderMap, req: Request<axum::body::Body>, next: Next) -> Response {
    let Some(expected) = state.admin_token.as_deref() else { return next.run(req).await; };
    if req.uri().path() == "/health" { return next.run(req).await; }
    let provided = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| headers.get("x-api-key").and_then(|v| v.to_str().ok()));
    if provided == Some(expected) {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({"error":"unauthorized"}))).into_response()
    }
}

async fn health() -> impl IntoResponse {
    Json(json!({"ok": true, "service": "janus-swarm", "version": env!("CARGO_PKG_VERSION")}))
}

async fn board(State(state): State<AppState>) -> impl IntoResponse {
    let agents = state.db.list_agents().await.unwrap_or_default();
    let tasks = state.db.list_tasks().await.unwrap_or_default();
    let providers = state.db.list_providers().await.unwrap_or_default();
    let harnesses = state.db.list_harnesses().await.unwrap_or_default();
    let workspaces = state.db.list_workspaces().await.unwrap_or_default();
    let events = state.db.list_events(50).await.unwrap_or_default();
    let total = agents.len();
    let running = agents.iter().filter(|a| a.status == AgentStatus::Running).count();
    let idle = agents.iter().filter(|a| a.status == AgentStatus::Idle).count();
    let task_total = tasks.len();
    let completed = tasks.iter().filter(|t| t.status == TaskStatus::Completed).count();
    let failed = tasks.iter().filter(|t| t.status == TaskStatus::Failed).count();
    Json(json!({
        "agents": agents,
        "tasks": tasks,
        "providers": providers,
        "harnesses": harnesses,
        "workspaces": workspaces,
        "events": events,
        "stats": {
            "agents": { "total": total, "running": running, "idle": idle },
            "tasks": { "total": task_total, "completed": completed, "failed": failed }
        }
    }))
}

async fn list_workspaces(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_workspaces().await {
        Ok(v) => Json(json!(v)).into_response(),
        Err(e) => err500(e),
    }
}

#[derive(Deserialize)]
struct CreateWorkspace {
    name: String,
    description: Option<String>,
    instructions: Option<String>,
}

async fn create_workspace(State(state): State<AppState>, Json(body): Json<CreateWorkspace>) -> impl IntoResponse {
    let ws = Workspace::new(body.name, body.description, body.instructions);
    if let Err(e) = state.db.insert_workspace(&ws).await { return err500(e); }
    state.emit(record("info", format!("workspace created: {}", ws.name), None, None));
    (StatusCode::CREATED, Json(json!(ws))).into_response()
}

async fn list_providers(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_providers().await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateProvider {
    name: String,
    kind: Option<ProviderKind>,
    base_url: Option<String>,
    auth_ref: Option<String>,
}

async fn create_provider(State(state): State<AppState>, Json(body): Json<CreateProvider>) -> impl IntoResponse {
    let p = Provider::new(body.name, body.kind.unwrap_or(ProviderKind::OpenAiCompatible), body.base_url, body.auth_ref);
    if let Err(e) = state.db.insert_provider(&p).await { return err500(e); }
    state.emit(record("info", format!("provider registered: {}", p.name), None, None));
    (StatusCode::CREATED, Json(json!(p))).into_response()
}

async fn list_models(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_models().await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateModel {
    provider_id: String,
    model_id: String,
    display_name: Option<String>,
    context_window: Option<i64>,
    supports_tools: Option<bool>,
    supports_streaming: Option<bool>,
    availability: Option<String>,
}

async fn create_model(State(state): State<AppState>, Json(body): Json<CreateModel>) -> impl IntoResponse {
    let m = Model {
        id: uuid::Uuid::new_v4().to_string(),
        provider_id: body.provider_id,
        model_id: body.model_id.clone(),
        display_name: body.display_name.unwrap_or(body.model_id),
        context_window: body.context_window,
        supports_tools: body.supports_tools.unwrap_or(true),
        supports_streaming: body.supports_streaming.unwrap_or(true),
        availability: body.availability.unwrap_or_else(|| "unknown".to_string()),
        enabled: true,
    };
    if let Err(e) = state.db.insert_model(&m).await { return err500(e); }
    (StatusCode::CREATED, Json(json!(m))).into_response()
}

async fn list_harnesses(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_harnesses().await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateHarness {
    name: String,
    kind: String,
    endpoint: Option<String>,
    auth_ref: Option<String>,
}

async fn create_harness(State(state): State<AppState>, Json(body): Json<CreateHarness>) -> impl IntoResponse {
    let h = Harness::new(body.name, body.kind, body.endpoint, body.auth_ref);
    if let Err(e) = state.db.insert_harness(&h).await { return err500(e); }
    state.emit(record("info", format!("harness registered: {}", h.name), None, None));
    (StatusCode::CREATED, Json(json!(h))).into_response()
}

async fn list_agents(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_agents().await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateAgent {
    name: String,
    description: Option<String>,
    workspace_id: Option<String>,
    harness_id: Option<String>,
    provider_id: Option<String>,
    model_id: Option<String>,
    system_prompt: Option<String>,
}

async fn create_agent(State(state): State<AppState>, Json(body): Json<CreateAgent>) -> impl IntoResponse {
    let mut a = Agent::new(body.name, body.description);
    a.workspace_id = body.workspace_id;
    a.harness_id = body.harness_id;
    a.provider_id = body.provider_id;
    a.model_id = body.model_id;
    a.system_prompt = body.system_prompt;
    if let Err(e) = state.db.insert_agent(&a).await { return err500(e); }
    state.emit(record("info", format!("agent created: {}", a.name), Some(a.id.clone()), None));
    (StatusCode::CREATED, Json(json!(a))).into_response()
}

#[derive(Deserialize)]
struct StatusBody { status: AgentStatus }

async fn set_agent_status(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<StatusBody>) -> impl IntoResponse {
    if let Err(e) = state.db.update_agent_status(&id, &body.status).await { return err500(e); }
    state.emit(record("info", format!("agent {} -> {:?}", id, body.status), Some(id.clone()), None));
    Json(json!({"ok": true})).into_response()
}

async fn list_tasks(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_tasks().await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateTask {
    title: String,
    prompt: String,
    agent_id: Option<String>,
    workspace_id: Option<String>,
}

async fn create_task(State(state): State<AppState>, Json(body): Json<CreateTask>) -> impl IntoResponse {
    let t = TaskRun::new(body.title, body.prompt, body.agent_id, body.workspace_id);
    if let Err(e) = state.db.insert_task(&t).await { return err500(e); }
    let ev = record("info", format!("task queued: {}", t.title), t.agent_id.clone(), Some(t.id.clone()));
    let _ = state.db.insert_event(&ev).await;
    state.emit(ev);
    let t_id = t.id.clone();
    let st = state.clone();
    tokio::spawn(async move { execute_task(st, t_id).await; });
    (StatusCode::CREATED, Json(json!(t))).into_response()
}

#[derive(Deserialize)]
struct OrchestrateBody {
    prompt: String,
    title: Option<String>,
    workspace_id: Option<String>,
}

async fn orchestrate(State(state): State<AppState>, Json(body): Json<OrchestrateBody>) -> impl IntoResponse {
    // smallest routing: pick an idle agent, else first agent, else create a default native agent
    let agents = state.db.list_agents().await.unwrap_or_default();
    let chosen = agents.iter().find(|a| a.status == AgentStatus::Idle).or_else(|| agents.first()).cloned();
    let agent_id = match chosen {
        Some(a) => a.id,
        None => {
            let mut a = Agent::new("default-agent".to_string(), Some("Auto-created by orchestrator".to_string()));
            a.status = AgentStatus::Idle;
            if let Err(e) = state.db.insert_agent(&a).await { return err500(e); }
            state.emit(record("info", format!("agent created: {}", a.name), Some(a.id.clone()), None));
            a.id
        }
    };
    let title = body.title.unwrap_or_else(|| {
        let p = body.prompt.trim();
        if p.len() > 48 { format!("{}...", &p[..48]) } else { p.to_string() }
    });
    let t = TaskRun::new(title, body.prompt, Some(agent_id.clone()), body.workspace_id);
    if let Err(e) = state.db.insert_task(&t).await { return err500(e); }
    let ev = record("info", format!("orchestrator routed task to agent {}", agent_id), Some(agent_id), Some(t.id.clone()));
    let _ = state.db.insert_event(&ev).await;
    state.emit(ev);
    let t_id = t.id.clone();
    let st = state.clone();
    tokio::spawn(async move { execute_task(st, t_id).await; });
    (StatusCode::ACCEPTED, Json(json!({"task": t}))).into_response()
}

async fn execute_task(state: AppState, task_id: String) {
    let _ = state.db.update_task(&task_id, &TaskStatus::Running, None, None).await;
    let task = match state.db.get_task(&task_id).await {
        Ok(v) => v,
        Err(_) => None,
    };
    let Some(task) = task else { return; };
    if let Some(agent_id) = &task.agent_id {
        let _ = state.db.update_agent_status(agent_id, &AgentStatus::Running).await;
        let ev = record("info", format!("agent {} executing task {}", agent_id, task_id), Some(agent_id.clone()), Some(task_id.clone()));
        let _ = state.db.insert_event(&ev).await;
        state.emit(ev);
    }

    // Native execution path (minimal): if agent has provider+model+base_url+auth, call OpenAI-compatible chat completions.
    let result = run_native_or_stub(&state, &task).await;

    match result {
        Ok(output) => {
            let _ = state.db.update_task(&task_id, &TaskStatus::Completed, Some(&output), None).await;
            let ev = record("info", format!("task completed: {}", task.title), task.agent_id.clone(), Some(task_id.clone()));
            let _ = state.db.insert_event(&ev).await;
            state.emit(ev);
        }
        Err(e) => {
            let msg = e.to_string();
            let _ = state.db.update_task(&task_id, &TaskStatus::Failed, None, Some(&msg)).await;
            let ev = record("error", format!("task failed: {msg}"), task.agent_id.clone(), Some(task_id.clone()));
            let _ = state.db.insert_event(&ev).await;
            state.emit(ev);
        }
    }
    if let Some(agent_id) = &task.agent_id {
        let _ = state.db.update_agent_status(agent_id, &AgentStatus::Idle).await;
    }
}

async fn run_native_or_stub(state: &AppState, task: &TaskRun) -> anyhow::Result<String> {
    let Some(agent_id) = &task.agent_id else {
        return Ok(format!("[stub] no agent assigned. Prompt received: {}", task.prompt));
    };
    let Some(agent) = state.db.get_agent(agent_id).await? else {
        return Ok(format!("[stub] agent not found. Prompt received: {}", task.prompt));
    };

    // Resolve provider/model config if present.
    let (provider, model) = match (&agent.provider_id, &agent.model_id) {
        (Some(pid), Some(mid)) => {
            let providers = state.db.list_providers().await.unwrap_or_default();
            let models = state.db.list_models().await.unwrap_or_default();
            (providers.into_iter().find(|p| &p.id == pid), models.into_iter().find(|m| &m.id == mid))
        }
        _ => (None, None),
    };

    if let (Some(provider), Some(model)) = (provider, model) {
        if let Some(base_url) = provider.base_url.clone() {
            let api_key = resolve_auth_ref(provider.auth_ref.as_deref());
            return call_openai_compatible(&base_url, api_key.as_deref(), &model.model_id, agent.system_prompt.as_deref(), &task.prompt).await;
        }
    }

    // Stub execution: proves the orchestration path works without external credentials.
    Ok(format!(
        "[stub execution]\nagent: {}\nmodel: {}\n\nPrompt:\n{}\n\n(No provider base_url configured. Configure a provider+model on the agent to run real calls.)",
        agent.name,
        agent.model_id.as_deref().unwrap_or("none"),
        task.prompt
    ))
}

fn resolve_auth_ref(auth_ref: Option<&str>) -> Option<String> {
    let r = auth_ref?;
    if let Some(env_name) = r.strip_prefix("env:") {
        return std::env::var(env_name).ok().filter(|s| !s.is_empty());
    }
    // direct value is allowed for local dev but discouraged; never log it
    if r.is_empty() { None } else { Some(r.to_string()) }
}

async fn call_openai_compatible(base_url: &str, api_key: Option<&str>, model: &str, system: Option<&str>, prompt: &str) -> anyhow::Result<String> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut messages = Vec::new();
    if let Some(s) = system {
        messages.push(json!({"role":"system","content":s}));
    }
    messages.push(json!({"role":"user","content":prompt}));
    let body = json!({
        "model": model,
        "messages": messages,
        "stream": false
    });
    let client = reqwest::Client::builder().timeout(Duration::from_secs(120)).build()?;
    let mut req = client.post(&url).json(&body);
    if let Some(k) = api_key {
        req = req.bearer_auth(k);
    }
    let resp = req.send().await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        anyhow::bail!("provider error {}: {}", status, truncate(&text, 500));
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({"raw": text}));
    let out = v.pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
        .unwrap_or_else(|| "(no content in provider response)")
        .to_string();
    Ok(out)
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n { s.to_string() } else { format!("{}...", &s[..n]) }
}

async fn list_events(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.list_events(100).await { Ok(v) => Json(json!(v)).into_response(), Err(e) => err500(e) }
}

async fn events_stream(State(state): State<AppState>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| async move {
        match msg {
            Ok(ev) => Some(Ok(Event::default().data(serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string())))),
            Err(_) => None,
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn record(level: &str, message: String, agent_id: Option<String>, task_id: Option<String>) -> EventRecord {
    EventRecord::new(task_id, agent_id, level, message)
}

fn err500(e: anyhow::Error) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))).into_response()
}
