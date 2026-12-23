#!/usr/bin/env bash
set -euo pipefail
# Push-to-talk voice prompt for Janus-RS / Groq Whisper.
# Usage: ./scripts/voice_prompt.sh [seconds]
# Reads GROQ_API_KEY from environment or ./.env (gitignored).

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
if [ -f .env ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env
  set +a
fi

: "${GROQ_API_KEY:?Set GROQ_API_KEY in env or .env (env ref only; never commit secrets)}"
SECS="${1:-6}"
OUT="/tmp/opencode/janus_voice.wav"
mkdir -p /tmp/opencode

echo "Recording ${SECS}s... speak now" >&2
ffmpeg -y -hide_banner -loglevel error -f pulse -i default -t "$SECS" -ac 1 -ar 16000 "$OUT"

echo "Transcribing..." >&2
curl -sS https://api.groq.com/openai/v1/audio/transcriptions \
  -H "Authorization: Bearer $GROQ_API_KEY" \
  -F file=@"$OUT" \
  -F model=whisper-large-v3-turbo \
  -F response_format=text
echo
