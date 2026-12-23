# Janus-RS compatible endpoints / integration targets

Factual compatibility notes for this repo's Janus-RS node (`janus-app`, OpenAI-compatible provider client). No secrets; use env refs only.

## How Janus-RS connects (this repo)

- **Protocol:** OpenAI-compatible Chat Completions (`POST {base_url}/chat/completions`).
- **Config shape (app/provider config):**
  - `base_url`: OpenAI-compatible API base (example: `https://api.groq.com/openai/v1`)
  - `model`: model name/id as expected by the provider (example: `llama-3.3-70b-versatile`)
  - `auth_ref`: env reference, not a literal secret (example: `env:GROQ_API_KEY`)
- **Runtime env:** the named variable must be set in the process environment (example: `GROQ_API_KEY=<set-in-env>`). The app reads it when making provider calls. Do not store real keys in repo files.

## Compatible integration targets

| Target | Compatibility | Auth/config shape (env ref only) |
|---|---|---|
| OpenAI-compatible BYOA provider (e.g. Groq) | Direct: Janus-RS calls the provider's OpenAI-compatible `/chat/completions` endpoint. | `base_url=https://api.groq.com/openai/v1` (Groq example), `model=<provider-model>`, `auth_ref=env:GROQ_API_KEY` (or provider-specific env name). Set `GROQ_API_KEY` in env. |
| OpenCode CLI harness | Compatible as an OpenAI-compatible client/harness target when pointed at the same OpenAI-compatible endpoint/model you configure for BYOA. | Use the same `base_url` + model; supply key via env ref (`env:GROQ_API_KEY` / `env:OPENAI_API_KEY`) per the harness config. No inline secrets. |
| Claude Code CLI | Compatible as a coding harness in workflows where an OpenAI-compatible endpoint is used; configure endpoint/model per Claude Code's supported provider settings. | Endpoint/model as configured by the tool; API key via env ref (e.g. `env:ANTHROPIC_API_KEY` or provider-specific env name). Do not paste secrets. |
| Pi | Compatible as an agent/harness that can target OpenAI-compatible endpoints (BYOA). | `base_url=<openai-compatible-base-url>`, `model=<model>`, key via env ref (e.g. `env:GROQ_API_KEY` / `env:OPENAI_API_KEY`). |
| Antigravity / IDE-style agents | Compatible where the IDE agent supports OpenAI-compatible base URL + model selection. | Configure provider base URL + model in IDE settings; auth via env ref / env-injected key name (e.g. `env:OPENAI_API_KEY`). No secrets in config files. |
| Hermes | Compatible as an agent framework when configured with an OpenAI-compatible endpoint. | `base_url=<openai-compatible-base-url>`, `model=<model>`, auth via env ref (e.g. `env:GROQ_API_KEY` / `env:OPENAI_API_KEY`). |

## Notes

- "OpenAI-compatible" means the endpoint accepts the standard `/chat/completions` request/response shape used by this repo.
- Use only endpoints/credentials you are authorized to use; follow provider terms. Do not bypass provider auth, subscription restrictions, or access controls.
- For local/self-hosted OpenAI-compatible servers (e.g. vLLM/Ollama gateways exposing OpenAI-compatible API), use their base URL and an env-ref key only if required.
