#!/usr/bin/env python3
"""Build an English benchmark corpus for hams-bench from LibriSpeech (CC BY 4.0).

    scripts/make-english-corpus.py OUT_DIR [--per-split 100] [--splits test-clean,test-other] [--cache DIR]

Downloads each split's archive from openslr.org (resumable, kept in --cache so a
second run is instant), picks `--per-split` utterances spread evenly across all
speakers, converts them to 16 kHz mono WAV and writes OUT_DIR/manifest.jsonl with
tags `split:<name>` and `speaker:<id>`. Clips over 20 s are skipped (dictation is
short). `test-other` is the harder half: noisier recordings, more accents.

LibriSpeech is read audiobooks, so it measures the model's acoustic robustness,
not dictation style. Add your own recordings to the same manifest for that.
Needs macOS `afconvert` or `ffmpeg` to decode FLAC.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import wave

URL = "https://www.openslr.org/resources/12/{split}.tar.gz"
MAX_SECONDS = 20.0


def download(split: str, cache: str) -> str:
    path = os.path.join(cache, f"{split}.tar.gz")
    if os.path.isfile(path) and not os.path.exists(path + ".part"):
        return path
    part = path + ".part"
    print(f"downloading {split} …", file=sys.stderr)
    request = urllib.request.Request(URL.format(split=split))
    done = os.path.getsize(part) if os.path.exists(part) else 0
    if done:
        request.add_header("Range", f"bytes={done}-")
    with urllib.request.urlopen(request) as response, open(part, "ab" if done else "wb") as out:
        shutil.copyfileobj(response, out)
    os.replace(part, path)
    return path


def convert(source: str, target: str) -> None:
    if shutil.which("afconvert"):
        command = ["afconvert", "-f", "WAVE", "-d", "LEI16@16000", "-c", "1", source, target]
    elif shutil.which("ffmpeg"):
        command = ["ffmpeg", "-loglevel", "error", "-y", "-i", source, "-ac", "1", "-ar", "16000", target]
    else:
        sys.exit("need afconvert (macOS) or ffmpeg to decode FLAC")
    subprocess.run(command, check=True)


def seconds(path: str) -> float:
    with wave.open(path) as w:
        return w.getnframes() / w.getframerate()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("out")
    parser.add_argument("--per-split", type=int, default=100)
    parser.add_argument("--splits", default="test-clean,test-other")
    parser.add_argument("--cache", default=None)
    args = parser.parse_args()

    cache = args.cache or os.path.join(args.out, ".cache")
    os.makedirs(cache, exist_ok=True)
    os.makedirs(os.path.join(args.out, "clips"), exist_ok=True)
    lines = []
    for split in args.splits.split(","):
        archive = download(split, cache)
        with tarfile.open(archive) as tar:
            members = {m.name: m for m in tar.getmembers() if m.isfile()}
            transcripts = {}
            for name, member in sorted(members.items()):
                if name.endswith(".trans.txt"):
                    for line in tar.extractfile(member).read().decode().splitlines():
                        utterance, _, text = line.partition(" ")
                        transcripts[utterance] = text
            ids = sorted(transcripts)
            # Evenly spaced through the sorted ids = spread across speakers and chapters.
            step = max(1, len(ids) // args.per_split)
            picked = ids[::step][: args.per_split]
            for utterance in picked:
                flac = next(n for n in members if n.endswith(f"/{utterance}.flac"))
                source = os.path.join(cache, f"{utterance}.flac")
                with open(source, "wb") as f:
                    f.write(tar.extractfile(members[flac]).read())
                target = os.path.join(args.out, "clips", f"{utterance}.wav")
                convert(source, target)
                os.remove(source)
                if seconds(target) > MAX_SECONDS:
                    os.remove(target)
                    continue
                speaker = utterance.split("-")[0]
                lines.append(json.dumps({"id": utterance, "audio": f"clips/{utterance}.wav", "text": transcripts[utterance].lower(), "lang": "en", "tags": [f"split:{split}", f"speaker:{speaker}"]}))
    with open(os.path.join(args.out, "manifest.jsonl"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {len(lines)} clips to {args.out}", file=sys.stderr)
    print(f"archives are kept in {cache}; delete them when done to free disk", file=sys.stderr)


if __name__ == "__main__":
    main()
