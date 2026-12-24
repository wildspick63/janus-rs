# Janus-RS Plan

Status: Phase 1 scaffold working (native egui app). Repo: https://github.com/wildspick63/janus-rs

## Done
- Native Rust GUI (`janus-app`, eframe/egui) + embedded SQLite (`rusqlite`) — no web server.
- Default Orchestrator agent seeded on first run.
- BYOA onboarding: OpenAI-compatible provider + model via env ref (`env:...`), no raw secrets stored.
- Groq bootstrap when `GROQ_API_KEY` exists in env/.env (env ref only); default model `openai/gpt-oss-20b`.
- Agent/task board: create agents, dispatch tasks, background execution thread, task output/error/logs.
- Voice: mic button + `Alt+Space` records 6s (ffmpeg/PulseAudio) -> Groq Whisper `whisper-large-v3-turbo` -> prompt bar. CLI: `scripts/voice_prompt.sh`.
- Vault: create vault, add env-ref secrets, link/unlink agent <-> vault, access map (agent → vault).
- Chat tab: persisted per-agent thread + chat box (dispatches a task); task feed and agent output/log sidebar.
- Schedules tab: interval schedules (minutes), enable/pause/delete, run now; scheduler ticks while GUI is open.
- Presets on onboarding: Groq, OpenAI, Gemini (OpenAI-compatible endpoint), env-ref keys only.
- Agent model assignment: model dropdown per selected agent (sets provider + model), agent emoji icons.
- Headless node: `janus-app node` runs due schedules with live model calls (systemd service updated).
- Docs/deploy: README, DEPLOY_VPS.md, docs/COMPATIBLE_ENDPOINTS.md, docs/VOICE.md, systemd template, VPS install script.
- Groq chat smoke script: `scripts/test_groq_chat.sh`.

## Next slices (in order)
1. **Real chat UX**: streaming responses/token-by-token updates, conversation history sent to model (multi-turn), clearer timeline.
2. **Harness registry**: real adapters for OpenCode/Claude Code/Pi/Antigravity/Hermes as sidebar nodes with live status; health checks; pricing metadata.
3. **Vault UX**: drag-and-drop arrows (currently click link + access map); per-tool/skill secret scopes; encrypted-at-rest option.
4. **Tunnels/remote access**: Tailscale/Cloudflare Tunnel setup controls (no exposed unauthenticated ports); node auth/API mode.
5. **Subagent orchestration**: split prompt into subtasks, assign models/agents, parallel runs, merge results.
6. **Safety/polish**: auth for node mode, secret redaction, tests, configurable hotkey/mic device, ARM64 release builds.

## Constraints
- Oracle Always Free target: ARM Ampere A1, 2 OCPU / 12 GB RAM / 200 GB disk (safe baseline).
- No secrets in git/UI/DB; env refs only.
- Only use endpoints/keys/tokens the user is authorized to use.
