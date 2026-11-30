#!/usr/bin/env bash
# Run several Whisper-family models over one corpus and compare each with the first.
#
#   scripts/bench-models.sh CORPUS_DIR small small.en distil-large-v3 large-v3-turbo
#
# Extra hams-bench `run` options go in BENCH_ARGS, e.g.
#   BENCH_ARGS="--pipeline raw --conditions clean,-30dB+fan" scripts/bench-models.sh ...
# Results: bench-results/<model>.json. Models that aren't downloaded are skipped.
set -euo pipefail
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
cd "$(dirname "$0")/.."

corpus="${1:?usage: bench-models.sh CORPUS_DIR MODEL [MODEL...]}"; shift
[ "$#" -ge 1 ] || { echo "give at least one model id" >&2; exit 2; }
models_dir="${HAMS_MODELS_DIR:-$HOME/Library/Application Support/Hams/models}"

cargo build --release -q -p hams-bench
bin=src-tauri/target/release/hams-bench
mkdir -p bench-results

first=""
for model in "$@"; do
  file="$(grep -A2 "id: \"$model\"" crates/hams-core/src/stt/models.rs | sed -n 's/.*file: "\(.*\)",/\1/p')"
  if [ -z "$file" ] || [ ! -f "$models_dir/$file" ]; then
    echo "skipping $model (not downloaded: ${file:-unknown id})" >&2
    continue
  fi
  out="bench-results/$model.json"
  # shellcheck disable=SC2086
  "$bin" run --corpus "$corpus" --engine "whisper:$model" --out "$out" ${BENCH_ARGS:-} | grep -E '^(engine|all )'
  if [ -z "$first" ]; then first="$out"; else "$bin" compare "$first" "$out" | sed -n '/^by /,/^all /p'; fi
done
