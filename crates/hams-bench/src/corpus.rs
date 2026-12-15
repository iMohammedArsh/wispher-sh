//! A benchmark corpus is a folder with audio and references.
//!
//! Either a `manifest.jsonl` (one JSON object per line):
//!
//! ```json
//! {"audio":"clips/a1.wav","text":"what was said","lang":"ml","tags":["accent:regional","noise:fan"],"id":"a1"}
//! ```
//!
//! `audio` is relative to the folder; `id` defaults to the file name, `lang` to the
//! run's `--lang`, `tags` to none. Or, with no manifest, every `name.wav` next to a
//! `name.txt` holding its reference. That is the layout `scripts/make-quiet-fixtures.sh`
//! writes: the part of the name before the first dash becomes the tag `voice:<part>`.
//! Tags written `key:value` become their own report table.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: String,
    pub audio: PathBuf,
    pub text: String,
    pub lang: String,
    pub tags: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Line {
    audio: String,
    text: String,
    id: Option<String>,
    lang: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

pub fn load(dir: &Path, default_lang: &str) -> Result<Vec<Clip>, String> {
    let manifest = dir.join("manifest.jsonl");
    let mut clips = if manifest.is_file() { from_manifest(dir, &manifest, default_lang)? } else { from_pairs(dir, default_lang)? };
    if clips.is_empty() {
        return Err(format!("{}: no clips found (expected manifest.jsonl, or name.wav + name.txt pairs)", dir.display()));
    }
    let mut seen = std::collections::HashSet::new();
    for clip in &clips {
        if !seen.insert(clip.id.clone()) {
            return Err(format!("duplicate clip id \"{}\"", clip.id));
        }
    }
    clips.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(clips)
}

fn from_manifest(dir: &Path, manifest: &Path, default_lang: &str) -> Result<Vec<Clip>, String> {
    let text = std::fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let mut clips = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let parsed: Line = serde_json::from_str(line).map_err(|e| format!("manifest.jsonl line {}: {e}", n + 1))?;
        let audio = dir.join(&parsed.audio);
        let id = parsed.id.unwrap_or_else(|| audio.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        clips.push(Clip { id, audio, text: parsed.text, lang: parsed.lang.unwrap_or_else(|| default_lang.to_string()), tags: parsed.tags });
    }
    Ok(clips)
}

fn from_pairs(dir: &Path, default_lang: &str) -> Result<Vec<Clip>, String> {
    let mut clips = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "wav") {
            continue;
        }
        let text = std::fs::read_to_string(path.with_extension("txt")).map_err(|_| format!("{}: no .txt reference next to it", path.display()))?;
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();
        let tags = id.split_once('-').map(|(voice, _)| vec![format!("voice:{voice}")]).unwrap_or_default();
        clips.push(Clip { id, audio: path, text: text.trim().to_string(), lang: default_lang.to_string(), tags });
    }
    Ok(clips)
}

/// Keep clips that carry every `wanted` tag (and are in `lang`, if given), then at most `limit`.
pub fn filter(clips: Vec<Clip>, wanted: &[String], lang: Option<&str>, limit: Option<usize>) -> Vec<Clip> {
    let mut kept: Vec<Clip> = clips
        .into_iter()
        .filter(|c| wanted.iter().all(|t| c.tags.contains(t)) && lang.is_none_or(|l| c.lang == l))
        .collect();
    if let Some(limit) = limit {
        kept.truncate(limit);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hams-bench-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_a_manifest() {
        let dir = temp("manifest");
        std::fs::write(
            dir.join("manifest.jsonl"),
            "{\"audio\":\"a.wav\",\"text\":\"hello there\",\"lang\":\"en\",\"tags\":[\"accent:in\"]}\n\n{\"audio\":\"b/b.wav\",\"text\":\"x\",\"id\":\"second\"}\n",
        )
        .unwrap();
        let clips = load(&dir, "ml").unwrap();
        assert_eq!(clips.len(), 2);
        let a = clips.iter().find(|c| c.id == "a").unwrap();
        assert_eq!((a.lang.as_str(), a.tags.as_slice()), ("en", ["accent:in".to_string()].as_slice()));
        let b = clips.iter().find(|c| c.id == "second").unwrap();
        assert_eq!(b.lang, "ml");
        assert!(b.audio.ends_with("b/b.wav"));
    }

    #[test]
    fn reads_wav_txt_pairs_and_tags_the_voice() {
        let dir = temp("pairs");
        std::fs::write(dir.join("whisper-1.wav"), b"x").unwrap();
        std::fs::write(dir.join("whisper-1.txt"), "Please send it.\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "no audio for this").unwrap();
        let clips = load(&dir, "en").unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].text, "Please send it.");
        assert_eq!(clips[0].tags, ["voice:whisper"]);
    }

    #[test]
    fn a_missing_reference_is_an_error_naming_the_file() {
        let dir = temp("missing");
        std::fs::write(dir.join("a.wav"), b"x").unwrap();
        assert!(load(&dir, "en").unwrap_err().contains("a.wav"));
    }

    #[test]
    fn bad_manifest_line_reports_its_number() {
        let dir = temp("bad");
        std::fs::write(dir.join("manifest.jsonl"), "{\"audio\":\"a.wav\",\"text\":\"ok\"}\nnot json\n").unwrap();
        assert!(load(&dir, "en").unwrap_err().contains("line 2"));
    }

    #[test]
    fn duplicate_ids_are_refused() {
        let dir = temp("dup");
        std::fs::write(dir.join("manifest.jsonl"), "{\"audio\":\"a.wav\",\"text\":\"x\"}\n{\"audio\":\"x/a.wav\",\"text\":\"y\"}\n").unwrap();
        assert!(load(&dir, "en").unwrap_err().contains("duplicate"));
    }

    #[test]
    fn filters_by_tag_language_and_limit() {
        let clip = |id: &str, lang: &str, tags: &[&str]| Clip { id: id.into(), audio: PathBuf::new(), text: String::new(), lang: lang.into(), tags: tags.iter().map(|t| t.to_string()).collect() };
        let clips = vec![clip("a", "en", &["x:1"]), clip("b", "ml", &["x:1", "y:2"]), clip("c", "ml", &["x:1", "y:2"])];
        assert_eq!(filter(clips.clone(), &["y:2".into()], None, None).len(), 2);
        assert_eq!(filter(clips.clone(), &[], Some("en"), None).len(), 1);
        assert_eq!(filter(clips, &["x:1".into()], None, Some(2)).len(), 2);
    }
}
