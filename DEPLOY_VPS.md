# Deploy Janus-RS node (Ubuntu Oracle Always Free VPS)

Concise, factual steps for running a headless Janus-RS node from this repo on an Ubuntu ARM VPS (Oracle Always Free: 2 OCPU / 12 GB RAM) over SSH. This repo currently builds the native `janus-app` binary (`crates/app`, eframe/egui GUI) and also contains a `janus-server` crate (Axum HTTP API, not currently in the workspace members). The env vars below match the `janus-app` configuration used by this repo.

## 1) SSH in

```bash
ssh ubuntu@<vps-ip>
```

## 2) Install system deps (Ubuntu ARM64)

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libssl-dev git curl
```

`janus-app` is a native GUI binary (eframe/glow). On a headless VPS, run it under a virtual display if you need the GUI process:

```bash
sudo apt-get install -y xvfb libx11-6 libxrandr2 libxi6 libxcursor1 libgl1
```

(If you only need the HTTP API, use the `janus-server` crate flow in section 4b instead.)

## 3) Get the binary

### Option A: Install Rust and build on the VPS (ARM64)

```bash
curl https://sh.rustup.rs -sSf | sh -s -- -y
source "$HOME/.cargo/env"
rustup target list --installed   # should include aarch64-unknown-linux-gnu on ARM

git clone <YOUR_REPO_URL> janus-swarm
cd janus-swarm
cargo build --release -p janus-app
# binary: ./target/release/janus-app
```

### Option B: Copy a prebuilt release binary

Build on a matching ARM64 Linux machine (or CI) with the same glibc baseline, then copy:

```bash
# on build machine:
cargo build --release -p janus-app --target aarch64-unknown-linux-gnu

# copy to VPS:
scp target/aarch64-unknown-linux-gnu/release/janus-app ubuntu@<vps-ip>:/opt/janus/janus-app
ssh ubuntu@<vps-ip> 'chmod +x /opt/janus/janus-app'
```

## 4) Configure environment (no secrets in files committed to git)

`janus-app` reads:

- `JANUS_DB_PATH` (optional): SQLite DB path. Default: `$XDG_DATA_HOME/janus-swarm/janus.db` or `~/.local/share/janus-swarm/janus.db`.
- `RUST_LOG` (optional): log filter, e.g. `info`.
- Provider key env var referenced by the app/provider config (OpenAI-compatible BYOA), e.g. `GROQ_API_KEY`, `OPENAI_API_KEY`. Set the real value only in the host environment / systemd drop-in; do not commit it.

Example env file (keep outside git, mode 600):

```bash
sudo mkdir -p /etc/janus /var/lib/janus
sudo tee /etc/janus/janus.env >/dev/null <<'ENV'
JANUS_DB_PATH=/var/lib/janus/janus.db
RUST_LOG=info
# Provider key (example name; use the env name your provider config references):
GROQ_API_KEY=<set-in-host-env-not-in-git>
# OPENAI_API_KEY=<set-in-host-env-not-in-git>
ENV
sudo chmod 600 /etc/janus/janus.env
```

Provider/model setup (as implemented): configure an OpenAI-compatible provider base URL and an env-based key reference (for example `env:GROQ_API_KEY`) in the app/config. The app reads the named env var at request time.

## 4b) Optional: run the headless HTTP server crate instead

The `crates/server` crate (`janus-server`) is a headless Axum API (not in workspace members). It uses different env vars:

- `DATABASE_URL` (default `sqlite:./data/janus-swarm.db?mode=rwc`)
- `HOST` (default `0.0.0.0`), `PORT` (default `8080`)
- `ADMIN_TOKEN` (optional; when set, API requires Bearer/x-api-key except `/api/health`)
- `WEB_DIR` (optional static web dir)

Build/run only if you intentionally add/target it:

```bash
cargo run --release --manifest-path crates/server/Cargo.toml
```

## 5) Run as a systemd service

Create `/etc/systemd/system/janus-app.service`:

```ini
[Unit]
Description=Janus-RS node (janus-app)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=ubuntu
Group=ubuntu
WorkingDirectory=/opt/janus
EnvironmentFile=/etc/janus/janus.env
# Headless GUI process (xvfb). Remove xvfb-run if using a real display or the janus-server binary.
ExecStart=/usr/bin/xvfb-run -a /opt/janus/janus-app
Restart=on-failure
RestartSec=5
# Hardening (adjust as needed)
NoNewPrivileges=true
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

Install and start:

```bash
sudo mkdir -p /opt/janus
sudo cp ./target/release/janus-app /opt/janus/janus-app   # or your copied binary
sudo systemctl daemon-reload
sudo systemctl enable --now janus-app
sudo systemctl status janus-app
journalctl -u janus-app -f
```

For the headless `janus-server` binary, use `ExecStart=/opt/janus/janus-server` and set `DATABASE_URL/HOST/PORT/ADMIN_TOKEN` in the env file instead of `JANUS_DB_PATH`.

## 6) Optional remote access

### Cloudflare Tunnel (no inbound port exposure)

```bash
# Install cloudflared (ARM64) per Cloudflare docs, then authenticate:
cloudflared tunnel login
cloudflared tunnel create janus-rs
cloudflared tunnel route dns janus-rs janus.example.com
```

Configure `~/.cloudflared/config.yml` to point to the local service (for `janus-server`, e.g. `http://localhost:8080`), then run as a service:

```bash
sudo cloudflared service install
sudo systemctl enable --now cloudflared
```

Only expose endpoints you intend to expose; protect with `ADMIN_TOKEN` / Cloudflare Access.

### Tailscale (private tailnet SSH/access)

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up --ssh
```

Use the tailnet IP/hostname for SSH or for reaching a private `janus-server` port. Do not expose admin endpoints publicly without auth.
