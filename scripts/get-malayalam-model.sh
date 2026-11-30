#!/usr/bin/env bash
# Download the Malayalam spelling model the speech server uses (about 480 MB).
#
#   scripts/get-malayalam-model.sh
#
# AI4Bharat's IndicConformer Malayalam (MIT), as converted to ONNX by OpenVoiceOS.
# The revision and checksums are pinned, so what gets installed is what was tested.
# The repo's int8 copy is left out on purpose: it spells much worse (27.5% of words
# wrong on FLEURS against 21.6% for this one).
set -euo pipefail

revision=e3c79c0a33835432119fd27bf7d53a40138a6401
base="https://huggingface.co/OpenVoiceOS/ai4bharat-indicconformer-ml-onnx/resolve/$revision"
case "$(uname)" in
  Darwin) data="$HOME/Library/Application Support/Hams" ;;
  *) data="${XDG_DATA_HOME:-$HOME/.local/share}/Hams" ;;
esac
dir="$data/models/conformer-ml"
mkdir -p "$dir"

# vocab.txt last: the server treats the folder as installed once it is there.
while read -r sum file; do
  if [[ -f "$dir/$file" ]] && echo "$sum  $dir/$file" | shasum -a 256 -c - >/dev/null 2>&1; then
    echo "$file is already there"
    continue
  fi
  echo "Downloading $file"
  curl -fL --progress-bar -C - -o "$dir/$file.part" "$base/$file"
  echo "$sum  $dir/$file.part" | shasum -a 256 -c - >/dev/null || { echo "$file: checksum mismatch"; rm -f "$dir/$file.part"; exit 1; }
  mv "$dir/$file.part" "$dir/$file"
done <<'FILES'
3ed6bfab7afc58a7b6924c6f45c060c75e7d45172dd624e51c38482f882514cc model.onnx
7f4b93490adc0f3407da7f2407d6f885f339403407730dc28fafaebdbd6b05c9 model.onnx_data
6b025c3055708763a952d21b73556ed02c9abd88cc706ff42e3cb94a984bdb88 vocab.txt
FILES

echo "Installed in $dir. Restart the speech server (scripts/run-speech-server.sh) to use it."
