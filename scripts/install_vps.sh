#!/usr/bin/env bash
set -euo pipefail

# install_vps.sh - Install Janus RS on Ubuntu ARM64 (Oracle Free VPS).
# Usage: sudo ./scripts/install_vps.sh [BINARY_PATH] [CONFIG_DIR]
# BINARY_PATH should be the release janus-app binary (copied as janus-rs).
# Does NOT embed secrets. Provide runtime secrets via /etc/janus-rs/janus-rs.env.

if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
  echo "Run as root (use sudo)." >&2
  exit 1
fi

BINARY_PATH="${1:-./target/release/janus-app}"
CONFIG_DIR="${2:-./deploy}"
INSTALL_DIR="/opt/janus-rs"
ENV_DIR="/etc/janus-rs"
SERVICE_NAME="janus-rs-node.service"

echo "==> Installing Janus RS (Ubuntu ARM64 target)"
uname -m | grep -Eq 'aarch64|arm64' || echo "Warning: host arch is $(uname -m); expected arm64/aarch64."

# System user
if ! id -u janus >/dev/null 2>&1; then
  useradd --system --home "${INSTALL_DIR}" --shell /usr/sbin/nologin janus
fi

# Directories
install -d -o janus -g janus -m 0750 "${INSTALL_DIR}" "${INSTALL_DIR}/var"
install -d -o root -g root -m 0750 "${ENV_DIR}"

# Binary (if present)
if [[ -f "${BINARY_PATH}" ]]; then
  install -o root -g root -m 0755 "${BINARY_PATH}" "${INSTALL_DIR}/janus-rs"
  echo "Installed binary -> ${INSTALL_DIR}/janus-rs"
else
  echo "Binary not found at ${BINARY_PATH}; skipping binary copy (place it at ${INSTALL_DIR}/janus-rs)."
fi

# Config hints (no secrets)
if [[ -f "${CONFIG_DIR}/config.toml" ]]; then
  install -o root -g janus -m 0640 "${CONFIG_DIR}/config.toml" "${ENV_DIR}/config.toml"
  echo "Installed config -> ${ENV_DIR}/config.toml"
else
  echo "No config.toml in ${CONFIG_DIR}; create ${ENV_DIR}/config.toml on the host."
fi

# Env file template (secrets live here; never commit real values)
if [[ ! -f "${ENV_DIR}/janus-rs.env" ]]; then
  cat > "${ENV_DIR}/janus-rs.env" <<'ENV'
# /etc/janus-rs/janus-rs.env - runtime secrets/config (DO NOT COMMIT)
# Runtime env-ref secrets used by configured providers (set real values on host):
# GROQ_API_KEY=
# OPENAI_API_KEY=
# GEMINI_API_KEY=
# Schedules created in the GUI live in JANUS_DB_PATH; node mode executes due ones.
ENV
  chown root:janus "${ENV_DIR}/janus-rs.env"
  chmod 0640 "${ENV_DIR}/janus-rs.env"
  echo "Created env template -> ${ENV_DIR}/janus-rs.env (edit with real values)."
else
  echo "Env file exists -> ${ENV_DIR}/janus-rs.env (left untouched)."
fi

# Systemd unit
if [[ -f "${CONFIG_DIR}/janus-rs-node.service" ]]; then
  install -o root -g root -m 0644 "${CONFIG_DIR}/janus-rs-node.service" "/etc/systemd/system/${SERVICE_NAME}"
  systemctl daemon-reload
  systemctl enable "${SERVICE_NAME}"
  echo "Installed and enabled systemd unit ${SERVICE_NAME}."
  echo "Next: edit ${ENV_DIR}/janus-rs.env and ${ENV_DIR}/config.toml, then: sudo systemctl start ${SERVICE_NAME}"
else
  echo "Service file not found at ${CONFIG_DIR}/janus-rs-node.service; skipping unit install."
fi

echo "==> Done."
