# Janus-RS Plan

Status: Phase 1 scaffold working (native egui app). Repo: https://github.com/wildspick63/janus-rs

## Done
- Native Rust GUI (`janus-app`, eframe/egui) + embedded SQLite (`rusqlite`) — no web server.
- Default Orchestrator agent seeded on first run.
- BYOA onboarding: OpenAI-compatible provider + model via env ref (`env:...`), no raw secrets stored.
- Groq bootstrap when `GROQ_API_KEY` exists in env/.env (env ref only); default model `openai/gpt-oss-20b`.
- Agent/task board: create agents, dispatch tasks, background execution thread, task output/error/logs.
- Voice: mic button + `Alt+Space` records 6s (ffmpeg/PulseAudio) -> Groq Whisper `whisper-large-v3-turbo` -> prompt bar. CLI: `scripts/voice_prompt.sh`.
- Vault: create vault, add env-ref secrets, link agent <-> vault (explicit link).
- Docs/deploy: README, DEPLOY_VPS.md, docs/COMPATIBLE_ENDPOINTS.md, docs/VOICE.md, systemd template, VPS install script.
- Groq chat smoke script: `scripts/test_groq_chat.sh`.

## Next slices (in order)
1. **Real chat UX**: conversation thread per agent/workspace (persisted), streaming-style status, clearer "thinking/output" timeline.
2. **Provider/harness registry**: Gemini/OpenAI/Claude/OpenCode/Hermes/Pi/Antigravity adapters; health checks; model/pricing metadata.
3. **Vault UX**: drag-arrow agent<->vault mapping; per-tool/skill secret scopes; encrypted-at-rest option.
4. **Cron/scheduler**: move task to schedule (cron/interval) for Ubuntu VPS node; run when user away; execution history.
5. **Headless VPS node**: API/service mode for schedules/tunnels; pair with desktop GUI.
6. **Tunnels/remote access**: Tailscale/Cloudflare Tunnel setup controls (no exposed unauthenticated ports).
7. **Subagent orchestration**: split prompt into tasks, assign models/agents, parallel runs, merge results.
8. **Safety/polish**: auth for node mode, secret redaction, tests, configurable hotkey/mic device, ARM64 release builds.

## Constraints
- Oracle Always Free target: ARM Ampere A1, 2 OCPU / 12 GB RAM / 200 GB disk (safe baseline).
- No secrets in git/UI/DB; env refs only.
- Only use endpoints/keys/tokens the user is authorized to use.
