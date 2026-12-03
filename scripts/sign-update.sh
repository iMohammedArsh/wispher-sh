#!/usr/bin/env bash
# Sign one file with the Hams update key, then check the signature against the key the
# apps trust.
#
#   scripts/sign-update.sh FILE        # writes FILE.sig
#
# The update key can put code on every user's Mac, so keep it away from builds: a build
# script of any dependency can read your files. Keep ~/.tauri/hams.key on an encrypted
# disk that is open only while this runs (or set HAMS_UPDATE_KEY to its path there), and
# give it a password.
set -euo pipefail
[[ $# == 1 && -f "$1" ]] || { echo "usage: scripts/sign-update.sh FILE" >&2; exit 2; }
file="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

# Compile the signature check before the key is within reach: building runs the
# dependencies' own code, running the finished test doesn't.
verify=(cargo test -q -p hams-core --no-default-features a_signed_file_checks_out)
"${verify[@]}" --no-run

key="${HAMS_UPDATE_KEY:-$HOME/.tauri/hams.key}"
if [[ ! -f "$key" ]]; then
  read -r -p "No update key at $key. Open the disk that holds it, then press Enter… "
  [[ -f "$key" ]] || { echo "Still no key at $key" >&2; exit 1; }
fi
if [[ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD+set}" ]]; then
  read -r -s -p "Password for the update key (just Enter if it has none): " password; echo
else
  password="$TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
fi

rm -f "$file.sig"
# The password goes in the environment of this one command, not on its command line.
env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PATH TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" \
  npx --no-install tauri signer sign -f "$key" "$file" >/dev/null
[[ -s "$file.sig" ]] || { echo "No signature was written" >&2; exit 1; }
[[ -n "${HAMS_UPDATE_KEY:-}" ]] || echo "Signed. You can close the disk with the key now."

HAMS_VERIFY_FILE="$file" "${verify[@]}" -- --ignored >/dev/null \
  || { echo "The signature doesn't match the key the apps trust: wrong key?" >&2; rm -f "$file.sig"; exit 1; }
echo "Signature checked: $file.sig"
