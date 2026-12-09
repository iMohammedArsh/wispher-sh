#!/usr/bin/env bash
# Run the Hams speech engine on this Mac and make it reachable from your phone.
#
#   scripts/run-speech-server.sh            # server + a public https address (Cloudflare quick tunnel)
#   LOCAL=1 scripts/run-speech-server.sh    # server only, on this computer (127.0.0.1:8787)
#   MODEL=small scripts/run-speech-server.sh
#
# The token lives in ~/.config/hams-server/token (made on first run). If a named tunnel
# "hams-stt" exists (cloudflared tunnel login; create hams-stt; route dns hams-stt HOST), the
# address is its fixed hostname, kept in ~/.config/hams-server/host. Otherwise a quick
# tunnel is used and its address changes every start. Keep the Mac awake and online.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
dir="$HOME/.config/hams-server"; mkdir -p "$dir"; chmod 700 "$dir"
[[ -s "$dir/token" ]] || { openssl rand -hex 24 > "$dir/token"; chmod 600 "$dir/token"; }
token="$(cat "$dir/token")"
bin="src-tauri/target/release/hams-server"
cargo build --release -p hams-server   # quick when nothing changed; never serve a stale build
# Every language needs a multilingual model: an ".en" one writes English whatever is said.
models="$HOME/Library/Application Support/Hams/models"
if [[ -z "${MODEL:-}" ]]; then
  if [[ -f "$models/ggml-large-v3-turbo-q5_0.bin" ]]; then MODEL=large-v3-turbo; else MODEL=small; fi
fi
[[ -f "$models/conformer-ml/vocab.txt" ]] || echo "Tip: scripts/get-malayalam-model.sh (480 MB) spells Malayalam better."
pkill -f "target/release/hams-server" 2>/dev/null || true
HAMS_SERVER_TOKEN="$token" HAMS_SERVER_MODEL="$MODEL" nohup "$bin" > "$dir/server.log" 2>&1 &
server=$!
# -i: no idle sleep. -s: no system sleep on power (a closed lid on battery still sleeps, and
# then the phone gets "your server isn't answering": plug the Mac in).
caffeinate -is -w "$server" >/dev/null 2>&1 &
for _ in $(seq 1 30); do curl -sf localhost:8787/health >/dev/null && break; sleep 1; done
curl -sf localhost:8787/health >/dev/null || { echo "The server didn't start: see $dir/server.log"; exit 1; }
echo "Server running on http://127.0.0.1:8787 with the $MODEL model (log: $dir/server.log)"
if [[ "${LOCAL:-}" == "1" ]]; then echo "Token: $token"; exit 0; fi
command -v cloudflared >/dev/null || { echo "Install cloudflared (brew install cloudflared) for a public address."; exit 1; }
pkill -f "cloudflared tunnel --no-autoupdate" 2>/dev/null || true
if [[ -s "$dir/host" ]] && cloudflared tunnel info hams-stt >/dev/null 2>&1; then
  host="$(cat "$dir/host")"
  nohup cloudflared tunnel --no-autoupdate run --url http://127.0.0.1:8787 hams-stt > "$dir/tunnel.log" 2>&1 &
  for _ in $(seq 1 30); do grep -q "Registered tunnel connection" "$dir/tunnel.log" && break; sleep 1; done
  grep -q "Registered tunnel connection" "$dir/tunnel.log" || { echo "The tunnel didn't connect: see $dir/tunnel.log"; exit 1; }
  echo; echo "Address: https://$host"; echo "Token:   $token"; echo "Test page (any phone browser): https://$host"
  exit 0
fi
nohup cloudflared tunnel --no-autoupdate --url http://127.0.0.1:8787 > "$dir/tunnel.log" 2>&1 &
for _ in $(seq 1 40); do url="$(grep -o 'https://[a-z0-9-]*\.trycloudflare\.com' "$dir/tunnel.log" | head -1 || true)"; [[ -n "$url" ]] && break; sleep 1; done
[[ -n "${url:-}" ]] || { echo "No tunnel address yet: see $dir/tunnel.log"; exit 1; }
echo
echo "Address: $url"
echo "Token:   $token"
echo "Test page (any phone browser): $url"
