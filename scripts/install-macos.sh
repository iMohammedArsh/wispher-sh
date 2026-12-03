#!/usr/bin/env bash
# Build a release Hams.app and install it into /Applications.
#
#   scripts/install-macos.sh
#
# Signing: if you ran scripts/create-signing-identity.sh, the app is signed with
# that stable identity, so macOS keeps the Accessibility / Microphone permission
# across rebuilds. Otherwise it is ad-hoc signed and you may need to re-grant
# Accessibility after each install.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

IDENTITY_NAME="Hams Local Signing"
if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]] && security find-identity -v -p codesigning | grep -q "$IDENTITY_NAME"; then
  export APPLE_SIGNING_IDENTITY="$IDENTITY_NAME"
fi
# Otherwise sign ad-hoc ("-"). Tauri then signs with the hardened runtime and
# src-tauri/Entitlements.plist, which the microphone needs.
export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
echo "==> Signing with: $APPLE_SIGNING_IDENTITY"

# A local install is not an update, so the update key stays out of the build.
unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PATH
build_args=(--bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}')

echo "==> Building release app (first build takes a few minutes)…"
npm ci --silent
npm run tauri build -- "${build_args[@]}"

app="src-tauri/target/release/bundle/macos/Hams.app"
[[ -d "$app" ]] || { echo "Build output not found at $app" >&2; exit 1; }
codesign -d --entitlements - "$app" 2>&1 | grep -q com.apple.security.device.audio-input \
  || { echo "$app was signed without the microphone entitlement (src-tauri/Entitlements.plist)" >&2; exit 1; }
grep -q NSAudioCaptureUsageDescription "$app/Contents/Info.plist" \
  || { echo "$app lacks NSAudioCaptureUsageDescription (src-tauri/Info.plist): call audio would be silent" >&2; exit 1; }

echo "==> Quitting the running Hams…"
osascript -e 'tell application id "com.wusla.hams" to quit' >/dev/null 2>&1 || true
pkill -x hams >/dev/null 2>&1 || true
sleep 1

if [[ -d /Applications/Hams.app ]]; then
  echo "==> Moving the previous /Applications/Hams.app to the Trash"
  osascript -e 'tell application "Finder" to delete POSIX file "/Applications/Hams.app"' >/dev/null
fi

ditto "$app" /Applications/Hams.app
echo "==> Installed /Applications/Hams.app"
open /Applications/Hams.app
