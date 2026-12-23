# Voice input (Janus-RS)

Janus-RS supports voice-to-prompt transcription using Groq Whisper. Audio is recorded locally, sent to Groq's OpenAI-compatible transcription endpoint, and the returned text is appended to the prompt bar. No secrets are stored in the repo; the API key is referenced by environment variable name only.

## Requirements

- **API key (env ref only):** set `GROQ_API_KEY` in your process environment or in a local `.env` file (gitignored). Use `env:GROQ_API_KEY` as the auth reference; never commit or paste the key value.
- **Groq Whisper model:** `whisper-large-v3-turbo` (used by both the app and the CLI script).
- **Local tools:** `ffmpeg` (records audio from the default PulseAudio source) and `curl` (sends the transcription request).
- **Audio capture:** records 6 seconds, mono, 16 kHz WAV (`/tmp/opencode/janus_voice.wav`).

## Use voice in the Janus-RS app (GUI)

1. Ensure `GROQ_API_KEY` is available in the environment (or `.env`) before/when running the app.
2. Focus the prompt bar and either:
   - press **Alt+Space**, or
   - click the **🎤 Voice** mic button next to the prompt bar.
3. The status shows `Voice: recording 6s... speak now`; speak your prompt.
4. When transcription completes, the transcript is appended to the prompt bar (`Voice: transcribed (ready)`). You can edit it, then send the prompt as usual.

Notes:
- While recording/transcribing the mic button shows `● Rec...` and voice capture is disabled until it finishes.
- If the key is missing, the UI reports that `GROQ_API_KEY` must be set in env/.env (env ref only).
- Errors from recording or transcription are shown in the voice status/status line.

## Use the CLI script (`scripts/voice_prompt.sh`)

The script performs the same record-then-transcribe flow from the terminal:

```bash
# from the janus-swarm repo root
./scripts/voice_prompt.sh        # record 6 seconds (default)
./scripts/voice_prompt.sh 10     # record 10 seconds
```

What it does:
- Loads `.env` if present (without printing secrets) and requires `GROQ_API_KEY` to be set (`env:GROQ_API_KEY` / environment).
- Records from the default PulseAudio input with `ffmpeg` for the requested duration.
- Transcribes via `POST https://api.groq.com/openai/v1/audio/transcriptions` with `model=whisper-large-v3-turbo` and `response_format=text`.
- Prints the transcript text to stdout.

Security: provide the key only via environment/`.env` (env ref). Do not hardcode, log, or commit secrets.
