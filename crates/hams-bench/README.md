# hams-bench

Measures speech-to-text accuracy and speed, and compares models. Every claim about a
model ("fine-tune X is better for Malayalam") should be a `hams-bench compare` result.

```bash
cargo build --release -p hams-bench          # the binary: src-tauri/target/release/hams-bench
B=src-tauri/target/release/hams-bench

$B corpus  my-corpus/                                         # check a corpus: clips, minutes, words
$B run     --corpus my-corpus --engine whisper:small --out bench/baselines/small.json
$B run     --corpus my-corpus --engine whisper:large-v3-turbo --out /tmp/turbo.json
$B compare bench/baselines/small.json /tmp/turbo.json         # B − A with a 95% interval
$B compare A.json B.json --fail-on-regression --tolerance 0.5 # exit 1 if B is clearly worse
```

## Corpus

A folder with either `manifest.jsonl` (`{"audio":"a.wav","text":"…","lang":"ml","tags":["accent:regional"]}`
per line; see `src/corpus.rs`) or `name.wav` + `name.txt` pairs. Tags written `key:value` get their
own table in the report (accent, speaker, device, noise…). `scripts/make-quiet-fixtures.sh` writes a
small synthetic English corpus; real recordings and public sets (FLEURS, Common Voice, SMC Malayalam)
go in the same layout. Under about 1,000 reference words, small differences are noise.

## Engines

- `whisper:<model id>`: the in-process whisper.cpp engine, any id in `stt/models.rs`.
- `https://host` (or `http://127.0.0.1:8080`): a hosted server, through the same code the app's Settings →
  Speech → Hosted server uses, so what you score is what the app will do. Any server with the OpenAI
  transcription API. The token is read from `HAMS_STT_TOKEN`, the `model` field from `HAMS_STT_MODEL`
  (default `whisper-1`). Plain `http` is accepted only for this computer and private networks. The run
  starts with a one-second silence request, so a wrong address or token stops it before any clip is scored.
  RTF then includes the network, which is what a user would wait.
- `cmd:<command>`: any program. `{wav}` is a 16 kHz mono WAV, `{lang}` the language, `{id}` the clip id;
  the transcript is stdout. This is how a Python fine-tune, Parakeet or Moonshine is benchmarked before it
  has a Rust integration: `--engine "cmd:python3 infer.py {wav} {lang}"`.
- `oracle` (returns the reference, must score 0%) and `silence` (must score 100%): harness self-checks.

## What is measured

- **WER**: (substitutions + deletions + insertions) / reference words, over the whole corpus (not a mean of
  per-clip rates). **CER** is the same over characters, which matters for Malayalam and other agglutinative
  or unspaced scripts.
- Text is normalized the same way on both sides (`src/metrics.rs`): case, punctuation, apostrophes and
  hyphens ignored; Indic vowel signs and viramas kept; old and atomic Malayalam chillus unified.
- **95% interval**: bootstrap over clips (all conditions of a clip stay together). `compare` pairs clips by
  id and condition and only says "better" or "worse" when the interval of the difference excludes 0.
- **RTF**: processing time / audio time, including Hams' audio clean-up.

## Options worth knowing

- `--pipeline dsp` (default) runs Hams' `dsp::prepare` first, like a real dictation; `raw` is the model alone.
  Compare the two to see whether a DSP change helps.
- `--conditions clean,-30dB+fan` or `quiet-matrix`: quieter audio and room noise, deterministic.
- `--detect --languages ml,en`: ignore clip languages and measure language detection too.
- `--tag accent:regional`, `--only-lang ml`, `--limit 20`: subsets.
- `--pieces default` (or `first_s,min_s,pause_ms[,max_s]`): replay each clip as a live recording, cut at pauses
  the way "Write while I speak" does, and report the wait after release (what is left to do when the clip ends,
  counting a piece still being transcribed) next to WER. `--pieces 30,30,60000` is the plain 30 s chunks the app
  uses without that setting, so `compare` of the two is the honest before/after. For long dictations build clips
  by joining sentences with 0.3 to 1.2 s of faint noise between them; one-sentence clips never reach a cut.
  The Mac app has no IndicConformer: to score its Malayalam, run with a `HOME` whose `Library/Application
  Support/Hams/models` links only the Whisper files (the bench otherwise uses the Conformer when it is installed).
- Results go to `bench-results/` (git-ignored). Keep baselines you want to gate on in `bench/baselines/`.

## Not covered yet

Number/spelling normalization beyond the above, speaker-level resampling, streaming latency (time to
first word), and the `real_speech_*` / `language_bench` tests in hams-core, which still run on their own.
