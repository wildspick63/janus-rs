# Janus-RS

Lightweight native Rust desktop app (Phase 1 scaffold) for a unified AI harness / agent orchestration control plane.

- **Native GUI:** egui/eframe desktop app, single binary.
- **Cross-platform:** Linux, Windows, macOS (Rust/eframe target).
- **Local-first:** embedded SQLite for local state.
- **Low-resource goal:** no web server, no browser frontend, no container runtime required.

This is a standalone scaffold (not a fork of any existing harness). The workspace builds the native app (`janus-app`) with the Janus-RS display name.

## Run

```bash
cargo run --release -p janus-app
```

## Build

```bash
cargo build --release -p janus-app
```

The release binary is produced by Cargo under `target/release/`.

## Headless scheduler node (VPS)

```bash
JANUS_DB_PATH=/opt/janus-rs/var/janus.db cargo run --release -p janus-app -- node
# Test once: runs due/first-time enabled schedules synchronously then exits
JANUS_DB_PATH=/opt/janus-rs/var/janus.db cargo run --release -p janus-app -- node --once
```

Schedules are created in the GUI Schedules tab (interval in minutes). The node checks every 15s and dispatches due schedules to their agent (or the orchestrator). Provider keys are resolved from env refs (e.g. `env:GROQ_API_KEY`) in the process environment or `.env`.

## Features

- Swarm Board: agents (with icons, status, model), task feed/detail, event log, selected-agent output/log pane.
- Chat tab: persisted per-agent conversation thread and send box (dispatches as a task).
- Schedules tab: interval schedules, enable/pause/delete, run now.
- BYOA onboarding presets: Groq, OpenAI, Gemini (OpenAI-compatible endpoint); env-ref secrets only.
- Vaults: create vaults, add env-ref secrets, link/unlink agent↔vault and view the access map.
- Voice: `🎤 Voice` button / `Alt+Space`, Groq Whisper transcription into the prompt bar (see `docs/VOICE.md`).

## Configuration

- `JANUS_DB_PATH` (optional): local SQLite database path.
- `RUST_LOG` (optional): Rust log filter.
- Provider keys (optional, e.g. `GROQ_API_KEY`): set in the environment when using an OpenAI-compatible provider.

Provider/model setup (BYOA): on first run, if no provider is configured, Janus-RS shows an onboarding panel to add an OpenAI-compatible provider (name, base URL, env auth ref like `env:GROQ_API_KEY`) and a model ID. The app stores only the env ref, never raw secrets.

## OpenCode-compatible endpoint note

If you use an OpenAI-compatible gateway, point the provider base URL at that endpoint and use your own key/token via an env var you are authorized to use.

- Use only endpoints and credentials you are authorized to use; follow the provider’s terms.
- Do **not** bypass provider authentication, subscription restrictions, or access controls.
- Only reuse tokens/endpoints externally when the provider’s terms explicitly allow that use.

## Security notes

- Keep real API keys in environment variables / local config; do not commit `.env`.
- Local SQLite data may contain task/prompt history; treat the data directory as sensitive.

## Project layout

```text
.
├── Cargo.toml      # Rust workspace
├── crates/         # workspace crates (native app target: janus-app)
├── migrations/     # SQLite migrations
├── .env.example
└── README.md
```
