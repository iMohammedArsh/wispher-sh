#!/usr/bin/env bash
# Build a language pack (a model trained on one language) and install it for this Mac's
# Hams app and speech server. Needs git, cmake, python3, a multilingual model already
# downloaded in Hams (Small), and about 8 GB of free disk while it runs.
#
#   scripts/make-language-pack.sh ml
#
# Malayalam: thennal/whisper-medium-ml (Apache-2.0, fine-tuned from Whisper Medium), taken
# as the safetensors copy made by Hugging Face's converter bot.
set -euo pipefail
cd "$(dirname "$0")/.."
lang="${1:-}"
case "$lang" in
  ml) repo=thennal/whisper-medium-ml; rev='refs%2Fpr%2F4' ;;
  *) echo "usage: $0 ml"; exit 2 ;;
esac
models="$HOME/Library/Application Support/Hams/models"
donor="$models/ggml-small.bin"
[[ -f "$donor" ]] || { echo "Download the Small model in Hams first."; exit 1; }
work="${WORK_DIR:-src-tauri/target/language-packs}"; mkdir -p "$work/$lang"
get() { [[ -f "$2" ]] || { curl -fL --retry 5 -C - -o "$2.part" "$1" && mv "$2.part" "$2"; }; }
get "https://huggingface.co/$repo/resolve/main/config.json" "$work/$lang/config.json"
get "https://huggingface.co/$repo/resolve/$rev/model.safetensors" "$work/$lang/model.safetensors"
[[ -d "$work/whisper.cpp" ]] || git clone -q --depth 1 --branch v1.7.6 https://github.com/ggml-org/whisper.cpp.git "$work/whisper.cpp"
cmake -S "$work/whisper.cpp" -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF > "$work/cmake.log"
cmake --build "$work/build" -j 8 --target quantize >> "$work/cmake.log"
python3 -I scripts/hf-to-ggml.py "$work/$lang/model.safetensors" "$work/$lang/config.json" "$donor" "$work/$lang/f32.bin"
"$work/build/bin/quantize" "$work/$lang/f32.bin" "$work/$lang/pack.bin" q5_0 > "$work/$lang/quantize.log"
mv "$work/$lang/pack.bin" "$models/ggml-pack-$lang.bin"
rm "$work/$lang/f32.bin"
echo "Installed $models/ggml-pack-$lang.bin. Restart Hams (and the speech server) to use it."
