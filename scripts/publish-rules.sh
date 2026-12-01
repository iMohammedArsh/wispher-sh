#!/usr/bin/env bash
# Send rules/rules.json to every Hams app, with no app update.
#
#   scripts/publish-rules.sh            # production (api.wusla.co); asks first
#   scripts/publish-rules.sh --local    # the dev account server on 127.0.0.1:8788
#
# It checks the file with the app's own parser, gives it the next version number, signs
# it with the update key (~/.tauri/hams.key), stores it and reads it back. Apps pick it
# up within six hours, or at their next launch. Commit rules/rules.json afterwards.
# To roll back: restore the older file and publish again (it gets a higher number).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

target="--remote"; url="https://api.wusla.co"; yes=""
for arg in "$@"; do
  case "$arg" in
    --local) target="--local"; url="http://127.0.0.1:8788" ;;
    --yes) yes=1 ;;
    *) echo "unknown option $arg" >&2; exit 2 ;;
  esac
done
file="rules/rules.json"
key="${HAMS_UPDATE_KEY:-$HOME/.tauri/hams.key}"
[[ -f "$key" && -f "$key.pub" ]] || { echo "No update key at $key" >&2; exit 1; }
# Signed with any other key, every app would ignore it.
grep -qF "$(tr -d '\n' < "$key.pub")" crates/hams-core/src/rules.rs || { echo "$key is not the key the apps trust" >&2; exit 1; }

echo "==> Checking $file"
cargo test -q -p hams-core --no-default-features the_file_in_the_repository_is_valid >/dev/null ||
  { echo "The file doesn't pass: cargo test -p hams-core the_file_in_the_repository_is_valid" >&2; exit 1; }

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
status="$(curl -sS -o /dev/null -D "$work/headers" -w '%{http_code}' "$url/v1/rules?schema=1")"
[[ "$status" == 200 || "$status" == 404 ]] || { echo "$url answered $status" >&2; exit 1; }
published="$(sed -n 's/^[Ee][Tt]ag: *\(W\/\)\{0,1\}"1-\([0-9]*\)".*/\2/p' "$work/headers")"

# Next number: above what is published and what is in the file, and never before today.
version="$(node -e '
  const fs = require("node:fs");
  const [file, out, published] = process.argv.slice(1);
  const text = fs.readFileSync(file, "utf8");
  const today = Number(new Date().toISOString().slice(0, 10).replaceAll("-", "")) * 100;
  const version = Math.max(today, Number(published || 0), JSON.parse(text).version) + 1;
  const stamped = text.replace(/("version":\s*)\d+/, `$1${version}`);
  if (JSON.parse(stamped).version !== version) throw new Error("could not set the version");
  // D1 takes statements up to 100 KB.
  if (Buffer.byteLength(stamped) > 90_000) throw new Error("the file is too big to publish this way");
  fs.writeFileSync(out, stamped);
  console.log(version);
' "$file" "$work/rules.json" "$published")"

echo "==> Signing version $version"
env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PATH \
  npx tauri signer sign -f "$key" -p "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" "$work/rules.json" >/dev/null

node -e '
  const fs = require("node:fs");
  const [body, signature, version, out] = process.argv.slice(1);
  const q = (s) => `\x27${s.replaceAll("\x27", "\x27\x27")}\x27`;
  fs.writeFileSync(out, `INSERT INTO rules(schema, version, body, signature, published_at) VALUES (1, ${version}, ` +
    `${q(fs.readFileSync(body, "utf8"))}, ${q(fs.readFileSync(signature, "utf8").trim())}, unixepoch());\n`);
' "$work/rules.json" "$work/rules.json.sig" "$version" "$work/publish.sql"

if [[ "$target" == "--remote" && -z "$yes" ]]; then
  read -r -p "Publish version $version to every Hams app? [y/N] " answer
  [[ "$answer" == y || "$answer" == Y ]] || { echo "Nothing published."; exit 1; }
fi

echo "==> Publishing to $url"
(cd workers/accounts && npx wrangler d1 execute hams-accounts "$target" --file "$work/publish.sql" >/dev/null)

echo "==> Reading it back as an app would"
HAMS_RULES_URL="$url" cargo test -q -p hams-core --no-default-features published_rules_are_accepted -- --ignored >/dev/null \
  || { echo "Published, but an app would not accept it. Publish a good file over it." >&2; exit 1; }

if [[ "$target" == "--remote" ]]; then
  # The next app build carries the same version.
  cp "$work/rules.json" "$file"
  echo "Done: version $version is live. Commit $file."
else
  echo "Done: version $version is on the dev server ($file is unchanged)."
fi
