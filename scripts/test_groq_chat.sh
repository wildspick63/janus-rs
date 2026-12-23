#!/usr/bin/env bash
set -euo pipefail
# Quick Groq chat test for Janus-RS (uses env ref, no secrets printed).
# Usage: ./scripts/test_groq_chat.sh [model]

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
if [ -f .env ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env
  set +a
fi

: "${GROQ_API_KEY:?Set GROQ_API_KEY in env or .env (env ref only; never commit secrets)}"
MODEL="${1:-openai/gpt-oss-20b}"

curl -sS https://api.groq.com/openai/v1/chat/completions \
  -H "Authorization: Bearer $GROQ_API_KEY" \
  -H "Content-Type: application/json" \
  -d "{\"model\":\"$MODEL\",\"messages\":[{\"role\":\"user\",\"content\":\"Reply with exactly: JANUS-RS GROQ OK\"}],\"max_tokens\":32}" \
  | sed -n '1,40p'
echo
