#!/usr/bin/env bash
# Build a signed release and publish it as a GitHub Release that installed
# copies of Hams pick up as an update.
#
#   scripts/release-macos.sh            # build + create a *draft* release
#   scripts/release-macos.sh --publish  # build + publish right away
#
# Before running: bump "version" in src-tauri/tauri.conf.json, src-tauri/Cargo.toml
# and package.json, and commit. Needs the "Hams Local Signing" identity (the
# installer accepts no other), the GitHub CLI logged in (`gh auth login`) and the
# update key, which is asked for only after the build (scripts/sign-update.sh).
# Back the key and the identity up: without them, installs can't be updated.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

REPO="iMohammedArsh/wispher-sh"
# No build step may see the update key: dependencies run their own code while building.
unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PATH

# Tauri signs with the hardened runtime and src-tauri/Entitlements.plist, which
# the microphone needs, before it makes the DMG.
export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:-Hams Local Signing}"
# What the website's installer insists on, taken from the installer itself.
requirement=$(sed -n "s/^REQUIREMENT='\(.*\)'$/\1/p" site/public/install.sh)
[[ -n "$requirement" ]] || { echo "No REQUIREMENT line in site/public/install.sh" >&2; exit 1; }

version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
tag="v$version"
# People see "What's new" once after updating; it needs an entry for this version.
if ! grep -q "version: \"$version\"" src/lib/whatsnew.ts; then
  echo "No entry for $version in src/lib/whatsnew.ts. Add what changed for people, then run this again." >&2
  exit 1
fi
# One universal build (Apple Silicon + Intel) serves both updater platforms.
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
commit=$(git rev-parse HEAD)
# The tag is made on GitHub from this commit, so it has to be there already.
if ! git branch -r --contains "$commit" 2>/dev/null | grep -q .; then
  echo "Commit $commit isn't pushed. Push the branch first (git push -u origin $(git branch --show-current))." >&2
  exit 1
fi
if gh release view "$tag" --repo "$REPO" >/dev/null 2>&1; then
  echo "Release $tag already exists. Bump the version first." >&2
  exit 1
fi

echo "==> Building Hams $version, universal (signed with: $APPLE_SIGNING_IDENTITY)"
npm ci --silent
npm run tauri build -- --target universal-apple-darwin --bundles app,dmg \
  --config '{"bundle":{"createUpdaterArtifacts":false}}'

bundle="src-tauri/target/universal-apple-darwin/release/bundle"
[[ -d "$bundle/macos/Hams.app" ]] || { echo "Hams.app missing in $bundle/macos" >&2; exit 1; }
dmg=$(ls "$bundle"/dmg/*.dmg | head -1)
codesign --verify --deep --strict -R="$requirement" "$bundle/macos/Hams.app" \
  || { echo "The installer would refuse this build: sign it with the Hams Local Signing identity" >&2; exit 1; }
codesign -d --entitlements - "$bundle/macos/Hams.app" 2>&1 | grep -q com.apple.security.device.audio-input \
  || { echo "$bundle/macos/Hams.app was signed without the microphone entitlement (src-tauri/Entitlements.plist)" >&2; exit 1; }
grep -q NSAudioCaptureUsageDescription "$bundle/macos/Hams.app/Contents/Info.plist" \
  || { echo "$bundle/macos/Hams.app lacks NSAudioCaptureUsageDescription (src-tauri/Info.plist): call audio would be silent" >&2; exit 1; }

out="src-tauri/target/universal-apple-darwin/release/update"
rm -rf "$out" && mkdir -p "$out"
asset="Hams_${version}_universal.app.tar.gz"
# The update archive, in the shape the updater expects: Hams.app at the top.
COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$bundle/macos" -czf "$out/$asset" Hams.app
# A copy under a fixed name, so releases/latest/download/Hams-macOS.dmg (the website's
# download button) always points at the newest DMG.
cp "$dmg" "$out/Hams-macOS.dmg"
# The website serves the installer itself; this copy is for old links to the release.
cp site/public/install.sh "$out/install.sh"
# Last, with the build over: clean tools again (a build step could have changed them),
# then sign.
npm ci --silent --ignore-scripts
scripts/sign-update.sh "$out/$asset"
notes=$(git log -1 --pretty=%s)
node -e '
  const [version, asset, sigPath, repo, tag, notes, outPath] = process.argv.slice(1);
  const fs = require("fs");
  const entry = {
    signature: fs.readFileSync(sigPath, "utf8").trim(),
    url: `https://github.com/${repo}/releases/download/${tag}/${asset}`,
  };
  const manifest = {
    version,
    notes,
    pub_date: new Date().toISOString(),
    platforms: { "darwin-aarch64": entry, "darwin-x86_64": entry },
  };
  fs.writeFileSync(outPath, JSON.stringify(manifest, null, 2) + "\n");
' "$version" "$asset" "$out/$asset.sig" "$REPO" "$tag" "$notes" "$out/latest.json"

draft="--draft"
[[ "${1:-}" == "--publish" ]] && draft="--draft=false"
echo "==> Creating GitHub release $tag ($draft)"
gh release create "$tag" --repo "$REPO" "$draft" --target "$commit" --title "Hams $version" --notes "$notes" \
  "$out/$asset" "$out/latest.json" "$dmg" "$out/Hams-macOS.dmg" "$out/install.sh"
echo "==> Done. Installed copies check $tag's latest.json once it's published (not while it's a draft)."
