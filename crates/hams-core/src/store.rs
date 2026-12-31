//! Local SQLite storage: settings, history (with full-text search), dictionary,
//! snippets and learned suggestions. One connection behind a mutex; every write is
//! a single statement or transaction, so a crash never leaves half-written JSON.

use std::path::Path;

use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::error::AppResult;

const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);

    CREATE TABLE history (
        id          INTEGER PRIMARY KEY,
        created_at  INTEGER NOT NULL,
        text        TEXT    NOT NULL,
        raw         TEXT    NOT NULL DEFAULT '',
        app         TEXT    NOT NULL DEFAULT '',
        style       TEXT    NOT NULL DEFAULT '',
        delivery    TEXT    NOT NULL DEFAULT '',
        duration_ms INTEGER NOT NULL DEFAULT 0,
        words       INTEGER NOT NULL DEFAULT 0,
        pinned      INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX history_created ON history(created_at DESC);

    CREATE VIRTUAL TABLE history_fts USING fts5(text, content='history', content_rowid='id');
    CREATE TRIGGER history_ai AFTER INSERT ON history BEGIN
        INSERT INTO history_fts(rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER history_ad AFTER DELETE ON history BEGIN
        INSERT INTO history_fts(history_fts, rowid, text) VALUES ('delete', old.id, old.text);
    END;
    CREATE TRIGGER history_au AFTER UPDATE OF text ON history BEGIN
        INSERT INTO history_fts(history_fts, rowid, text) VALUES ('delete', old.id, old.text);
        INSERT INTO history_fts(rowid, text) VALUES (new.id, new.text);
    END;

    CREATE TABLE dictionary (
        id          INTEGER PRIMARY KEY,
        term        TEXT NOT NULL UNIQUE COLLATE NOCASE,
        replacement TEXT,
        source      TEXT NOT NULL DEFAULT 'user',
        created_at  INTEGER NOT NULL
    );

    CREATE TABLE snippets (
        id         INTEGER PRIMARY KEY,
        trigger    TEXT NOT NULL UNIQUE COLLATE NOCASE,
        expansion  TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE suggestions (
        id         INTEGER PRIMARY KEY,
        heard      TEXT NOT NULL,
        correct    TEXT NOT NULL,
        count      INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL,
        UNIQUE(heard, correct)
    );
    "#,
    // v2: voice notes (long recordings, transcribed in chunks, optionally summarised)
    r#"
    CREATE TABLE notes (
        id          INTEGER PRIMARY KEY,
        created_at  INTEGER NOT NULL,
        duration_ms INTEGER NOT NULL DEFAULT 0,
        title       TEXT    NOT NULL DEFAULT '',
        transcript  TEXT    NOT NULL,
        summary     TEXT    NOT NULL DEFAULT '',
        words       INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX notes_created ON notes(created_at DESC);
    "#,
    // v3: projects, meeting notes saved while they are recorded, full-text search
    r#"
    CREATE TABLE projects (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
        created_at INTEGER NOT NULL
    );

    ALTER TABLE notes ADD COLUMN project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL;
    ALTER TABLE notes ADD COLUMN kind TEXT NOT NULL DEFAULT 'voice';
    ALTER TABLE notes ADD COLUMN status TEXT NOT NULL DEFAULT 'done';
    ALTER TABLE notes ADD COLUMN suggested_project TEXT NOT NULL DEFAULT '';
    ALTER TABLE notes ADD COLUMN audio_sources TEXT NOT NULL DEFAULT 'mic';

    CREATE VIRTUAL TABLE notes_fts USING fts5(title, transcript, summary, content='notes', content_rowid='id');
    CREATE TRIGGER notes_ai AFTER INSERT ON notes BEGIN
        INSERT INTO notes_fts(rowid, title, transcript, summary) VALUES (new.id, new.title, new.transcript, new.summary);
    END;
    CREATE TRIGGER notes_ad AFTER DELETE ON notes BEGIN
        INSERT INTO notes_fts(notes_fts, rowid, title, transcript, summary) VALUES ('delete', old.id, old.title, old.transcript, old.summary);
    END;
    CREATE TRIGGER notes_au AFTER UPDATE OF title, transcript, summary ON notes BEGIN
        INSERT INTO notes_fts(notes_fts, rowid, title, transcript, summary) VALUES ('delete', old.id, old.title, old.transcript, old.summary);
        INSERT INTO notes_fts(rowid, title, transcript, summary) VALUES (new.id, new.title, new.transcript, new.summary);
    END;
    INSERT INTO notes_fts(notes_fts) VALUES ('rebuild');
    "#,
    // v4: finished messages kept on this device so Hams can learn how the person writes
    r#"
    CREATE TABLE style_samples (
        id         INTEGER PRIMARY KEY,
        created_at INTEGER NOT NULL,
        source     TEXT    NOT NULL DEFAULT 'typed',
        app        TEXT    NOT NULL DEFAULT '',
        text       TEXT    NOT NULL
    );
    CREATE INDEX style_samples_created ON style_samples(created_at DESC);
    "#,
    // v5: a style used outside a dictation (the keyboard's Mine button), for the weekly wrap.
    // Only when and which style; no text.
    r#"
    CREATE TABLE style_uses (
        created_at INTEGER NOT NULL,
        style      TEXT    NOT NULL
    );
    "#,
    // v6: who spoke in a meeting. The labels the transcript's paragraphs start with,
    // one per line. Only the names: nothing that describes a voice is ever saved.
    r#"
    ALTER TABLE notes ADD COLUMN speakers TEXT NOT NULL DEFAULT '';
    "#,
];

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn word_count(text: &str) -> i64 {
    text.split_whitespace().count() as i64
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryItem {
    pub id: i64,
    pub created_at: i64,
    pub text: String,
    /// What Whisper heard, before clean-up, polish and dictionary fixes.
    /// The same as `text` for rows saved before it was recorded.
    pub raw: String,
    pub app: String,
    pub style: String,
    pub delivery: String,
    pub duration_ms: i64,
    pub words: i64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewHistory<'a> {
    pub text: &'a str,
    pub raw: &'a str,
    pub app: &'a str,
    pub style: &'a str,
    pub delivery: &'a str,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DictionaryEntry {
    pub id: i64,
    pub term: String,
    /// When set, `term` is what Whisper hears and this is what gets written.
    pub replacement: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Snippet {
    pub id: i64,
    pub trigger: String,
    pub expansion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Suggestion {
    pub id: i64,
    pub heard: String,
    pub correct: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Stats {
    pub total_words: i64,
    pub total_dictations: i64,
    pub words_today: i64,
    pub average_wpm: i64,
    /// Typing at ~40 wpm vs speaking at the measured rate.
    pub minutes_saved: i64,
    pub current_streak: i64,
    pub longest_streak: i64,
    /// (local date "YYYY-MM-DD", words) for the last 120 days with activity.
    pub activity: Vec<(String, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Note {
    pub id: i64,
    pub created_at: i64,
    pub duration_ms: i64,
    pub title: String,
    pub transcript: String,
    /// Markdown-ish bullets from the AI, or empty when AI is off.
    pub summary: String,
    pub words: i64,
    pub project_id: Option<i64>,
    /// "voice" or "meeting".
    pub kind: String,
    /// The project the AI suggested, waiting for the user to accept it.
    pub suggested_project: String,
    /// "mic", or "mic+system" when the computer's audio was recorded too.
    pub audio_sources: String,
    /// Who spoke in a meeting ("Voice 1", or the name it was given): the transcript's
    /// paragraphs start with these. Empty when voices weren't told apart.
    pub speakers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Project {
    pub id: i64,
    pub name: String,
    /// How many notes are filed under it.
    pub notes: i64,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> AppResult<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // A deleted dictation is overwritten, not just unlinked.
        conn.pragma_update(None, "secure_delete", "ON")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(usize::try_from(version).unwrap_or(0)) {
            conn.execute_batch(&format!("BEGIN; {sql}; PRAGMA user_version = {}; COMMIT;", index + 1))?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    // ---- key/value -------------------------------------------------------

    pub fn get_json<T: DeserializeOwned>(&self, key: &str) -> AppResult<Option<T>> {
        let conn = self.conn.lock();
        let value: Option<String> = conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        Ok(match value {
            Some(json) => Some(serde_json::from_str(&json)?),
            None => None,
        })
    }

    pub fn set_json<T: Serialize>(&self, key: &str, value: &T) -> AppResult<()> {
        let json = serde_json::to_string(value)?;
        self.conn.lock().execute(
            "INSERT INTO kv(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        Ok(())
    }

    // ---- history ---------------------------------------------------------

    pub fn add_history(&self, item: &NewHistory) -> AppResult<i64> {
        self.add_history_at(item, now_ms())
    }

    pub fn add_history_at(&self, item: &NewHistory, created_at: i64) -> AppResult<i64> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO history(created_at, text, raw, app, style, delivery, duration_ms, words)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                created_at,
                item.text,
                item.raw,
                item.app,
                item.style,
                item.delivery,
                item.duration_ms,
                word_count(item.text)
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first. `query` uses SQLite full-text search (prefix match on each word).
    pub fn history(&self, query: &str, limit: i64) -> AppResult<Vec<HistoryItem>> {
        let fts_query = fts_prefix_query(query);
        if fts_query.is_empty() {
            self.history_rows("ORDER BY h.pinned DESC, h.created_at DESC LIMIT ?1", params![limit])
        } else {
            self.history_rows(
                "JOIN history_fts f ON h.id = f.rowid WHERE history_fts MATCH ?1 ORDER BY h.created_at DESC LIMIT ?2",
                params![fts_query, limit],
            )
        }
    }

    /// The newest dictations, pinned or not.
    pub fn recent_history(&self, limit: i64) -> AppResult<Vec<HistoryItem>> {
        self.history_rows("ORDER BY h.created_at DESC LIMIT ?1", params![limit])
    }

    fn history_rows(&self, tail: &str, args: impl rusqlite::Params) -> AppResult<Vec<HistoryItem>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT h.id, h.created_at, h.text, CASE WHEN h.raw = '' THEN h.text ELSE h.raw END,
                    h.app, h.style, h.delivery, h.duration_ms, h.words, h.pinned
             FROM history h {tail}"
        ))?;
        let rows = stmt
            .query_map(args, |r| {
                Ok(HistoryItem {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    text: r.get(2)?,
                    raw: r.get(3)?,
                    app: r.get(4)?,
                    style: r.get(5)?,
                    delivery: r.get(6)?,
                    duration_ms: r.get(7)?,
                    words: r.get(8)?,
                    pinned: r.get::<_, i64>(9)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Apps dictated into recently, most used first (for style rules).
    pub fn recent_apps(&self, limit: i64) -> AppResult<Vec<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT app FROM history WHERE app <> '' AND created_at > ?1
             GROUP BY app ORDER BY COUNT(*) DESC, MAX(created_at) DESC LIMIT ?2",
        )?;
        let since = now_ms() - 90 * 86_400_000;
        let rows = stmt.query_map(params![since, limit], |row| row.get(0))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn latest_text(&self) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .lock()
            .query_row("SELECT text FROM history ORDER BY created_at DESC LIMIT 1", [], |r| r.get(0))
            .optional()?)
    }

    pub fn history_text(&self, id: i64) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .lock()
            .query_row("SELECT text FROM history WHERE id = ?1", [id], |r| r.get(0))
            .optional()?)
    }

    /// What Whisper heard for an item (falls back to the final text for imported items).
    pub fn history_source(&self, id: i64) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .lock()
            .query_row("SELECT CASE WHEN raw = '' THEN text ELSE raw END FROM history WHERE id = ?1", [id], |r| r.get(0))
            .optional()?)
    }

    pub fn restyle_history(&self, id: i64, text: &str, style: &str) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE history SET text = ?2, style = ?3, words = ?4 WHERE id = ?1",
            params![id, text, style, word_count(text)],
        )?;
        Ok(())
    }

    pub fn update_history_text(&self, id: i64, text: &str) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE history SET text = ?2, words = ?3 WHERE id = ?1",
            params![id, text, word_count(text)],
        )?;
        Ok(())
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> AppResult<()> {
        self.conn
            .lock()
            .execute("UPDATE history SET pinned = ?2 WHERE id = ?1", params![id, pinned as i64])?;
        Ok(())
    }

    pub fn delete_history(&self, id: i64) -> AppResult<()> {
        self.conn.lock().execute("DELETE FROM history WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn clear_history(&self, keep_pinned: bool) -> AppResult<()> {
        let sql = if keep_pinned {
            "DELETE FROM history WHERE pinned = 0"
        } else {
            "DELETE FROM history"
        };
        let conn = self.conn.lock();
        conn.execute(sql, [])?;
        conn.execute("DELETE FROM style_uses", [])?;
        Ok(())
    }

    pub fn stats(&self) -> AppResult<Stats> {
        let conn = self.conn.lock();
        let (total_words, total_dictations, total_ms): (i64, i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(words),0), COUNT(*), COALESCE(SUM(duration_ms),0) FROM history WHERE delivery != 'imported'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let words_today: i64 = conn.query_row(
            "SELECT COALESCE(SUM(words),0) FROM history
             WHERE date(created_at/1000,'unixepoch','localtime') = date('now','localtime')",
            [],
            |r| r.get(0),
        )?;
        let mut stmt = conn.prepare(
            "SELECT date(created_at/1000,'unixepoch','localtime') AS day, SUM(words)
             FROM history GROUP BY day ORDER BY day DESC LIMIT 400",
        )?;
        let days: Vec<(String, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let today: String = conn.query_row("SELECT date('now','localtime')", [], |r| r.get(0))?;
        drop(stmt);
        drop(conn);

        let (current_streak, longest_streak) = streaks(&days, &today);
        let average_wpm = if total_ms > 0 {
            (total_words as f64 / (total_ms as f64 / 60_000.0)).round() as i64
        } else {
            0
        };
        let typing_minutes = total_words as f64 / 40.0;
        let speaking_minutes = total_ms as f64 / 60_000.0;
        Ok(Stats {
            total_words,
            total_dictations,
            words_today,
            average_wpm,
            minutes_saved: (typing_minutes - speaking_minutes).max(0.0).round() as i64,
            current_streak,
            longest_streak,
            activity: days.into_iter().take(120).collect(),
        })
    }

    // ---- dictionary ------------------------------------------------------

    pub fn dictionary(&self) -> AppResult<Vec<DictionaryEntry>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT id, term, replacement, source FROM dictionary ORDER BY term COLLATE NOCASE")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DictionaryEntry {
                    id: r.get(0)?,
                    term: r.get(1)?,
                    replacement: r.get(2)?,
                    source: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Insert or update by term (case-insensitive).
    pub fn upsert_dictionary(&self, term: &str, replacement: Option<&str>, source: &str) -> AppResult<()> {
        let term = term.trim();
        if term.is_empty() {
            return Ok(());
        }
        let replacement = replacement.map(str::trim).filter(|r| !r.is_empty());
        self.conn.lock().execute(
            "INSERT INTO dictionary(term, replacement, source, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(term) DO UPDATE SET term = excluded.term, replacement = excluded.replacement",
            params![term, replacement, source, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_dictionary(&self, id: i64) -> AppResult<()> {
        self.conn.lock().execute("DELETE FROM dictionary WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- snippets --------------------------------------------------------

    pub fn snippets(&self) -> AppResult<Vec<Snippet>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT id, trigger, expansion FROM snippets ORDER BY trigger COLLATE NOCASE")?;
        let rows = stmt
            .query_map([], |r| Ok(Snippet { id: r.get(0)?, trigger: r.get(1)?, expansion: r.get(2)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_snippet(&self, trigger: &str, expansion: &str) -> AppResult<()> {
        let trigger = trigger.trim();
        if trigger.is_empty() || expansion.is_empty() {
            return Ok(());
        }
        self.conn.lock().execute(
            "INSERT INTO snippets(trigger, expansion, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(trigger) DO UPDATE SET expansion = excluded.expansion",
            params![trigger, expansion, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_snippet(&self, id: i64) -> AppResult<()> {
        self.conn.lock().execute("DELETE FROM snippets WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- learned suggestions ---------------------------------------------

    pub fn add_suggestion(&self, heard: &str, correct: &str) -> AppResult<()> {
        self.conn.lock().execute(
            "INSERT INTO suggestions(heard, correct, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(heard, correct) DO UPDATE SET count = count + 1",
            params![heard, correct, now_ms()],
        )?;
        Ok(())
    }

    pub fn suggestions(&self) -> AppResult<Vec<Suggestion>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT id, heard, correct, count FROM suggestions ORDER BY count DESC, created_at DESC")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Suggestion { id: r.get(0)?, heard: r.get(1)?, correct: r.get(2)?, count: r.get(3)? })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Approving turns the suggestion into a dictionary replacement.
    pub fn resolve_suggestion(&self, id: i64, approve: bool) -> AppResult<()> {
        let found: Option<(String, String)> = self
            .conn
            .lock()
            .query_row("SELECT heard, correct FROM suggestions WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let (true, Some((heard, correct))) = (approve, found) {
            self.upsert_dictionary(&heard, Some(&correct), "learned")?;
        }
        self.conn.lock().execute("DELETE FROM suggestions WHERE id = ?1", [id])?;
        Ok(())
    }
}

impl Store {
    // ---- notes -------------------------------------------------------------

    pub fn add_note(&self, title: &str, transcript: &str, summary: &str, duration_ms: i64) -> AppResult<i64> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO notes(created_at, duration_ms, title, transcript, summary, words)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![now_ms(), duration_ms, title, transcript, summary, word_count(transcript)],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first; `query` searches title, transcript and summary. A note
    /// still being recorded isn't listed.
    pub fn notes(&self, query: &str) -> AppResult<Vec<Note>> {
        let fts_query = fts_prefix_query(query);
        if fts_query.is_empty() {
            self.note_rows("WHERE n.status = 'done' ORDER BY n.created_at DESC LIMIT 500", [])
        } else {
            self.note_rows(
                "JOIN notes_fts f ON n.id = f.rowid WHERE notes_fts MATCH ?1 AND n.status = 'done' ORDER BY n.created_at DESC LIMIT 500",
                [fts_query],
            )
        }
    }

    pub fn note(&self, id: i64) -> AppResult<Option<Note>> {
        Ok(self.note_rows("WHERE n.id = ?1", [id])?.pop())
    }

    fn note_rows(&self, tail: &str, args: impl rusqlite::Params) -> AppResult<Vec<Note>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT n.id, n.created_at, n.duration_ms, n.title, n.transcript, n.summary, n.words,
                    n.project_id, n.kind, n.suggested_project, n.audio_sources, n.speakers
             FROM notes n {tail}"
        ))?;
        let rows = stmt
            .query_map(args, |r| {
                Ok(Note {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    duration_ms: r.get(2)?,
                    title: r.get(3)?,
                    transcript: r.get(4)?,
                    summary: r.get(5)?,
                    words: r.get(6)?,
                    project_id: r.get(7)?,
                    kind: r.get(8)?,
                    suggested_project: r.get(9)?,
                    audio_sources: r.get(10)?,
                    speakers: r.get::<_, String>(11)?.lines().map(str::to_string).collect(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Create the row a recording is saved into as it goes.
    pub fn start_note(&self, meeting: bool, project_id: Option<i64>, audio_sources: &str) -> AppResult<i64> {
        let conn = self.conn.lock();
        // A project that no longer exists would break the foreign key.
        conn.execute(
            "INSERT INTO notes(created_at, transcript, kind, status, project_id, audio_sources)
             VALUES (?1, '', ?2, 'recording', (SELECT id FROM projects WHERE id = ?3), ?4)",
            params![now_ms(), if meeting { "meeting" } else { "voice" }, project_id, audio_sources],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// The transcript so far of a recording in progress.
    pub fn update_note_draft(&self, id: i64, transcript: &str, speakers: &[String], duration_ms: i64) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE notes SET transcript = ?2, words = ?3, duration_ms = ?4, speakers = ?5 WHERE id = ?1 AND status = 'recording'",
            params![id, transcript, crate::notes::words(transcript, speakers), duration_ms, speakers.join("\n")],
        )?;
        Ok(())
    }

    pub fn finish_note(&self, id: i64, title: &str, transcript: &str, speakers: &[String], summary: &str, duration_ms: i64, suggested_project: &str) -> AppResult<()> {
        let changed = self.conn.lock().execute(
            "UPDATE notes SET title = ?2, transcript = ?3, summary = ?4, words = ?5, duration_ms = ?6,
                    suggested_project = ?7, speakers = ?8, status = 'done' WHERE id = ?1",
            params![id, title, transcript, summary, crate::notes::words(transcript, speakers), duration_ms, suggested_project, speakers.join("\n")],
        )?;
        if changed == 0 {
            return Err(crate::error::AppError::Other("the note's row is gone".into()));
        }
        Ok(())
    }

    /// Recordings cut short by a crash or a quit: keep what was transcribed.
    pub fn recover_note_drafts(&self) -> AppResult<usize> {
        let drafts = self.note_rows("WHERE n.status = 'recording'", [])?;
        let mut recovered = 0;
        for note in drafts {
            if note.transcript.trim().is_empty() {
                self.delete_note(note.id)?;
                continue;
            }
            let title = format!("Recovered: {}", crate::notes::fallback_title(&crate::notes::without_labels(&note.transcript, &note.speakers)));
            self.conn.lock().execute("UPDATE notes SET status = 'done', title = ?2 WHERE id = ?1", params![note.id, title])?;
            recovered += 1;
        }
        Ok(recovered)
    }

    pub fn set_note_summary(&self, id: i64, title: &str, summary: &str, suggested_project: &str) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE notes SET title = ?2, summary = ?3, suggested_project = ?4 WHERE id = ?1",
            params![id, title, summary, suggested_project],
        )?;
        Ok(())
    }

    /// File a note (or unfile it with `None`). Either way the suggestion is answered.
    pub fn set_note_project(&self, id: i64, project_id: Option<i64>) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE notes SET project_id = ?2, suggested_project = '' WHERE id = ?1",
            params![id, project_id],
        )?;
        Ok(())
    }

    // ---- projects ------------------------------------------------------------

    /// By name.
    pub fn projects(&self) -> AppResult<Vec<Project>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, COUNT(n.id) FROM projects p
             LEFT JOIN notes n ON n.project_id = p.id AND n.status = 'done'
             GROUP BY p.id ORDER BY p.name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([], |r| Ok(Project { id: r.get(0)?, name: r.get(1)?, notes: r.get(2)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The project's id. A name that already exists (ignoring case) is reused.
    pub fn add_project(&self, name: &str) -> AppResult<i64> {
        let name = project_name(name)?;
        let conn = self.conn.lock();
        conn.execute("INSERT OR IGNORE INTO projects(name, created_at) VALUES (?1, ?2)", params![name, now_ms()])?;
        Ok(conn.query_row("SELECT id FROM projects WHERE name = ?1", [name], |r| r.get(0))?)
    }

    pub fn rename_project(&self, id: i64, name: &str) -> AppResult<()> {
        let name = project_name(name)?;
        let conn = self.conn.lock();
        let taken: Option<i64> = conn
            .query_row("SELECT id FROM projects WHERE name = ?1 AND id <> ?2", params![name, id], |r| r.get(0))
            .optional()?;
        if taken.is_some() {
            return Err(crate::error::AppError::Other(format!("There's already a project called {name}.")));
        }
        conn.execute("UPDATE projects SET name = ?2 WHERE id = ?1", params![id, name])?;
        Ok(())
    }

    /// Its notes are kept, unfiled.
    pub fn delete_project(&self, id: i64) -> AppResult<()> {
        let conn = self.conn.lock();
        conn.execute("UPDATE notes SET project_id = NULL WHERE project_id = ?1", [id])?;
        conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn rename_note(&self, id: i64, title: &str) -> AppResult<()> {
        self.conn.lock().execute("UPDATE notes SET title = ?2 WHERE id = ?1", params![id, title.trim()])?;
        Ok(())
    }

    /// Give a meeting's voice a name. Naming it as another voice joins the two, for when
    /// one person was taken for two. The summary's mentions are renamed with it.
    pub fn rename_speaker(&self, id: i64, from: &str, to: &str) -> AppResult<()> {
        let Some(note) = self.note(id)? else { return Ok(()) };
        let renamed = crate::notes::rename_speaker(&note, from, to)?;
        self.conn.lock().execute(
            "UPDATE notes SET transcript = ?2, summary = ?3, speakers = ?4, words = ?5 WHERE id = ?1",
            params![id, renamed.transcript, renamed.summary, renamed.speakers.join("\n"), crate::notes::words(&renamed.transcript, &renamed.speakers)],
        )?;
        Ok(())
    }

    pub fn delete_note(&self, id: i64) -> AppResult<()> {
        self.conn.lock().execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }
}

fn project_name(name: &str) -> AppResult<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(crate::error::AppError::Other("A project needs a name of up to 60 characters.".into()));
    }
    Ok(name)
}

/// Turn free text into a safe FTS5 query: each word quoted, with a prefix wildcard.
fn fts_prefix_query(query: &str) -> String {
    query
        .split_whitespace()
        .map(|word| word.replace('"', ""))
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `days` is sorted newest first ("YYYY-MM-DD"). A streak still counts if the
/// latest active day is yesterday (today isn't over yet).
fn streaks(days: &[(String, i64)], today: &str) -> (i64, i64) {
    fn ordinal(day: &str) -> Option<i64> {
        let mut parts = day.split('-').map(|p| p.parse::<i64>().ok());
        let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
        // Days since civil epoch (Howard Hinnant's algorithm).
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146_097 + doe)
    }
    let ordinals: Vec<i64> = days.iter().filter_map(|(day, _)| ordinal(day)).collect();
    let Some(today) = ordinal(today) else { return (0, 0) };

    let mut longest = 0;
    let mut run = 0;
    let mut previous: Option<i64> = None;
    for &day in &ordinals {
        run = match previous {
            Some(p) if p - day == 1 => run + 1,
            _ => 1,
        };
        longest = longest.max(run);
        previous = Some(day);
    }

    let mut current = 0;
    if let Some(&first) = ordinals.first() {
        if today - first <= 1 {
            current = 1;
            for pair in ordinals.windows(2) {
                if pair[0] - pair[1] == 1 {
                    current += 1;
                } else {
                    break;
                }
            }
        }
    }
    (current, longest)
}

impl Store {
    // ---- your data: retention, export, erase ------------------------------

    /// Delete dictations older than `days` days. Pinned ones stay, and so do notes (they are
    /// things the person made on purpose). Returns how many were removed.
    pub fn prune_history(&self, days: u32) -> AppResult<usize> {
        let cutoff = now_ms().saturating_sub(i64::from(days) * 86_400_000);
        let conn = self.conn.lock();
        let removed = conn.execute("DELETE FROM history WHERE pinned = 0 AND created_at < ?1", [cutoff])?;
        // Kept messages follow the same retention as dictations.
        conn.execute("DELETE FROM style_samples WHERE created_at < ?1", [cutoff])?;
        conn.execute("DELETE FROM style_uses WHERE created_at < ?1", [cutoff])?;
        Ok(removed)
    }

    /// Today's local date, `YYYY-MM-DD` (for an export's file name).
    pub fn today(&self) -> AppResult<String> {
        Ok(self.conn.lock().query_row("SELECT date('now','localtime')", [], |r| r.get(0))?)
    }

    /// Everything the person wrote or said that Hams keeps, as one readable file.
    /// `json` is for moving to another tool, Markdown for reading.
    pub fn export(&self, json: bool) -> AppResult<String> {
        let (notes, history): (Vec<[String; 5]>, Vec<[String; 4]>) = {
            let conn = self.conn.lock();
            let mut stmt = conn.prepare(
                "SELECT datetime(created_at/1000,'unixepoch','localtime'), kind, title, summary, transcript
                 FROM notes WHERE status = 'done' ORDER BY created_at",
            )?;
            let notes = stmt
                .query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))?
                .collect::<Result<_, _>>()?;
            let mut stmt = conn.prepare(
                "SELECT datetime(created_at/1000,'unixepoch','localtime'), app, text, CASE WHEN raw = '' THEN text ELSE raw END
                 FROM history ORDER BY created_at",
            )?;
            let history = stmt
                .query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]))?
                .collect::<Result<_, _>>()?;
            (notes, history)
        };
        if json {
            let words = self.dictionary()?;
            let snippets = self.snippets()?;
            return Ok(serde_json::to_string_pretty(&serde_json::json!({
                "exported_by": "Hams",
                "notes": notes.iter().map(|n| serde_json::json!({ "date": n[0], "kind": n[1], "title": n[2], "summary": n[3], "transcript": n[4] })).collect::<Vec<_>>(),
                "dictations": history.iter().map(|h| serde_json::json!({ "date": h[0], "app": h[1], "text": h[2], "heard": h[3] })).collect::<Vec<_>>(),
                "dictionary": words,
                "snippets": snippets,
            }))?);
        }
        let mut out = String::from("# Hams export\n");
        if !notes.is_empty() {
            out.push_str("\n## Notes\n");
            for [date, kind, title, summary, transcript] in &notes {
                let title = if title.trim().is_empty() { "Untitled" } else { title.trim() };
                out.push_str(&format!("\n### {title}\n{date} · {kind}\n"));
                if !summary.trim().is_empty() {
                    out.push_str(&format!("\n{}\n", summary.trim()));
                }
                out.push_str(&format!("\n**Transcript**\n\n{}\n", transcript.trim()));
            }
        }
        if !history.is_empty() {
            out.push_str("\n## Dictations\n");
            for [date, app, text, _] in &history {
                let app = if app.is_empty() { String::new() } else { format!(" · {app}") };
                out.push_str(&format!("\n**{date}{app}**\n\n{}\n", text.trim()));
            }
        }
        Ok(out)
    }

    /// Note a style used outside a dictation, so the weekly wrap counts it.
    pub fn add_style_use(&self, style: &str) -> AppResult<()> {
        self.conn.lock().execute("INSERT INTO style_uses(created_at, style) VALUES (?1, ?2)", params![now_ms(), style])?;
        Ok(())
    }

    /// This week's words and the weekly wrap. `spoken` are the person's languages
    /// ([`crate::insights::spoken`]). Counted from the newest 20 000 dictations; imported
    /// rows are left out like in `stats`.
    pub fn insights(&self, spoken: &[String]) -> AppResult<crate::insights::Insights> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT date(created_at/1000,'unixepoch','localtime'), text, style, words
             FROM history WHERE delivery != 'imported' ORDER BY created_at DESC LIMIT 20000",
        )?;
        let rows: Vec<crate::insights::Row> = stmt
            .query_map([], |r| {
                Ok(crate::insights::Row { day: r.get(0)?, text: r.get(1)?, style: r.get(2)?, words: r.get(3)? })
            })?
            .collect::<Result<_, _>>()?;
        let mut stmt_uses = conn.prepare("SELECT date(created_at/1000,'unixepoch','localtime'), style FROM style_uses")?;
        let uses: Vec<(String, String)> = stmt_uses.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        // Local dates for today and the 13 days before, oldest first.
        let mut dates = Vec::with_capacity(14);
        for back in (0..14).rev() {
            dates.push(conn.query_row("SELECT date('now','localtime', ?1)", [format!("-{back} days")], |r| r.get::<_, String>(0))?);
        }
        let weekday: i64 = conn.query_row("SELECT CAST(strftime('%w','now','localtime') AS INTEGER)", [], |r| r.get(0))?;
        Ok(crate::insights::compute(&rows, &uses, spoken, &dates, weekday.clamp(0, 6) as usize))
    }

    /// A copy of everything the person made, as one JSON file they can keep and restore
    /// later: dictations (with their style, app and pinned flag), notes, words and snippets.
    /// The day streak and stats are not stored: they are counted from the dictations again.
    /// Settings, keys and the account are not in it.
    pub fn backup(&self) -> AppResult<String> {
        let conn = self.conn.lock();
        let history = conn
            .prepare("SELECT created_at, text, raw, app, style, delivery, duration_ms, pinned FROM history ORDER BY created_at")?
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "created_at": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)?, "raw": r.get::<_, String>(2)?,
                    "app": r.get::<_, String>(3)?, "style": r.get::<_, String>(4)?, "delivery": r.get::<_, String>(5)?,
                    "duration_ms": r.get::<_, i64>(6)?, "pinned": r.get::<_, i64>(7)? != 0,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let notes = conn
            .prepare(
                "SELECT created_at, duration_ms, title, transcript, summary, kind, speakers FROM notes
                 WHERE status = 'done' ORDER BY created_at",
            )?
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "created_at": r.get::<_, i64>(0)?, "duration_ms": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?,
                    "transcript": r.get::<_, String>(3)?, "summary": r.get::<_, String>(4)?, "kind": r.get::<_, String>(5)?,
                    "speakers": r.get::<_, String>(6)?,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(conn);
        Ok(serde_json::to_string(&serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": BACKUP_VERSION,
            "saved_at": now_ms(),
            "history": history,
            "notes": notes,
            "dictionary": self.dictionary()?.iter().map(|d| serde_json::json!({ "term": d.term, "replacement": d.replacement, "source": d.source })).collect::<Vec<_>>(),
            "snippets": self.snippets()?.iter().map(|s| serde_json::json!({ "trigger": s.trigger, "expansion": s.expansion })).collect::<Vec<_>>(),
        }))?)
    }

    /// Put a [`backup`](Self::backup) back. Adds what is missing and never changes or deletes
    /// what is here: a dictation, note, word or snippet already present is skipped, so restoring
    /// the same file twice, or onto a phone that has some of it, doubles nothing.
    pub fn restore(&self, json: &str) -> AppResult<Restored> {
        let file: BackupFile = serde_json::from_str(json).map_err(|_| crate::error::AppError::Other(BACKUP_UNREADABLE.into()))?;
        if file.format != BACKUP_FORMAT {
            return Err(crate::error::AppError::Other(BACKUP_UNREADABLE.into()));
        }
        if file.version > BACKUP_VERSION {
            return Err(crate::error::AppError::Other("This backup is from a newer Hams. Update Hams, then try again.".into()));
        }
        let mut out = Restored::default();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        for h in &file.history {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM history WHERE created_at = ?1 AND text = ?2)",
                params![h.created_at, h.text],
                |r| r.get(0),
            )?;
            if exists || h.text.trim().is_empty() {
                out.skipped += 1;
                continue;
            }
            tx.execute(
                "INSERT INTO history(created_at, text, raw, app, style, delivery, duration_ms, words, pinned)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![h.created_at, h.text, h.raw, h.app, h.style, h.delivery, h.duration_ms, word_count(&h.text), h.pinned],
            )?;
            out.dictations += 1;
        }
        for n in &file.notes {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM notes WHERE created_at = ?1 AND transcript = ?2)",
                params![n.created_at, n.transcript],
                |r| r.get(0),
            )?;
            if exists || n.transcript.trim().is_empty() {
                out.skipped += 1;
                continue;
            }
            let kind = if n.kind.is_empty() { "voice" } else { n.kind.as_str() };
            tx.execute(
                "INSERT INTO notes(created_at, duration_ms, title, transcript, summary, words, kind, speakers)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![n.created_at, n.duration_ms, n.title, n.transcript, n.summary, crate::notes::words(&n.transcript, &n.speakers.lines().map(String::from).collect::<Vec<_>>()), kind, n.speakers],
            )?;
            out.notes += 1;
        }
        for d in &file.dictionary {
            let term = d.term.trim();
            if term.is_empty() {
                continue;
            }
            let added = tx.execute(
                "INSERT OR IGNORE INTO dictionary(term, replacement, source, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![term, d.replacement, if d.source.is_empty() { "user" } else { d.source.as_str() }, now_ms()],
            )?;
            out.words += added;
        }
        for s in &file.snippets {
            if s.trigger.trim().is_empty() || s.expansion.is_empty() {
                continue;
            }
            out.snippets += tx.execute(
                "INSERT OR IGNORE INTO snippets(trigger, expansion, created_at) VALUES (?1, ?2, ?3)",
                params![s.trigger.trim(), s.expansion, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(out)
    }

    /// Delete every dictation, note, project, word, snippet and suggestion, then make the
    /// database file forget them too (a deleted row's text can otherwise stay in the file's
    /// free pages and in its write-ahead log). Settings and the account stay: signing out and
    /// the settings are separate choices.
    pub fn erase_all(&self) -> AppResult<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "BEGIN;
             DELETE FROM history; DELETE FROM notes; DELETE FROM projects;
             DELETE FROM dictionary; DELETE FROM snippets; DELETE FROM suggestions;
             DELETE FROM style_samples; DELETE FROM style_uses;
             DELETE FROM kv WHERE key IN ('note_options', 'style_profile', 'style_since', 'style_synced', 'style_dirty', 'style_before', 'style_edited', 'style_auto_tried', 'style_scores', 'style_fixes', 'style_writing', 'usage_id');
             COMMIT;",
        )?;
        conn.execute_batch("INSERT INTO history_fts(history_fts) VALUES('rebuild'); INSERT INTO notes_fts(notes_fts) VALUES('rebuild');")?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
        Ok(())
    }
}

impl Store {
    // ---- style samples: finished messages, kept so Hams can learn how the person writes ----

    /// Keep one finished message. Messages too short to say anything, and repeats of one sent
    /// in the last day, are skipped. Old ones go (see `mystyle::KEEP_DAYS` and `MAX_SAMPLES`).
    /// Returns whether it was kept.
    pub fn add_style_sample(&self, source: &str, app: &str, text: &str) -> AppResult<bool> {
        use crate::mystyle::{KEEP_DAYS, MAX_SAMPLES, MAX_SAMPLE_CHARS, MIN_SAMPLE_WORDS, SINCE_KEY};
        let text = text.trim();
        let text = match text.char_indices().nth(MAX_SAMPLE_CHARS) {
            Some((at, _)) => &text[..at],
            None => text,
        };
        if text.split_whitespace().count() < MIN_SAMPLE_WORDS {
            return Ok(false);
        }
        let source = if source == "spoken" { "spoken" } else { "typed" };
        let now = now_ms();
        let conn = self.conn.lock();
        let repeat: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM style_samples WHERE text = ?1 AND created_at > ?2)",
            params![text, now - 86_400_000],
            |r| r.get(0),
        )?;
        if repeat {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO style_samples(created_at, source, app, text) VALUES (?1, ?2, ?3, ?4)",
            params![now, source, app, text],
        )?;
        // The week of learning counts from the first message, even if old ones are later pruned.
        conn.execute("INSERT OR IGNORE INTO kv(key, value) VALUES (?1, ?2)", params![SINCE_KEY, now.to_string()])?;
        conn.execute("DELETE FROM style_samples WHERE created_at < ?1", [now - KEEP_DAYS * 86_400_000])?;
        conn.execute(
            "DELETE FROM style_samples WHERE id NOT IN (SELECT id FROM style_samples ORDER BY created_at DESC, id DESC LIMIT ?1)",
            [MAX_SAMPLES as i64],
        )?;
        Ok(true)
    }

    /// The newest kept messages, newest first.
    pub fn style_samples(&self, limit: usize) -> AppResult<Vec<crate::mystyle::Sample>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT created_at, source, app, text FROM style_samples ORDER BY created_at DESC, id DESC LIMIT ?1")?;
        let rows = stmt
            .query_map([limit as i64], |r| {
                Ok(crate::mystyle::Sample { created_at: r.get(0)?, source: r.get(1)?, app: r.get(2)?, text: r.get(3)? })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// How many messages (and words) were kept since `since`.
    pub fn style_count_since(&self, since: i64) -> AppResult<u32> {
        Ok(self.conn.lock().query_row("SELECT COUNT(*) FROM style_samples WHERE created_at > ?1", [since], |r| r.get(0))?)
    }

    /// What is kept, for `mystyle::readiness`.
    pub fn style_summary(&self) -> AppResult<crate::mystyle::Summary> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT text FROM style_samples")?;
        let (mut messages, mut words) = (0u32, 0u32);
        for text in stmt.query_map([], |r| r.get::<_, String>(0))? {
            messages += 1;
            words += text?.split_whitespace().count() as u32;
        }
        let since: Option<String> = conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [crate::mystyle::SINCE_KEY], |r| r.get(0))
            .optional()?;
        Ok(crate::mystyle::Summary { messages, words, since: since.and_then(|s| s.parse().ok()) })
    }

    /// Test helper: say the learning began at `ms`.
    #[cfg(test)]
    pub(crate) fn conn_for_tests_set_since(&self, ms: i64) {
        self.conn
            .lock()
            .execute("INSERT OR REPLACE INTO kv(key, value) VALUES (?1, ?2)", params![crate::mystyle::SINCE_KEY, ms.to_string()])
            .unwrap();
    }

    /// Forget everything learned about how the person writes: the kept messages and the numbers.
    /// (The guide is a setting and is cleared by the caller.)
    pub fn forget_style(&self) -> AppResult<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "DELETE FROM style_samples; DELETE FROM kv WHERE key IN ('style_profile', 'style_since', 'style_synced', 'style_dirty', 'style_before', 'style_edited', 'style_auto_tried', 'style_scores', 'style_fixes', 'style_writing');",
        )?;
        Ok(())
    }
}

/// What a backup file is called inside, and the newest layout this build can read.
const BACKUP_FORMAT: &str = "hams-backup";
const BACKUP_VERSION: u32 = 1;
const BACKUP_UNREADABLE: &str = "That file isn't a Hams backup.";

#[derive(Deserialize)]
struct BackupFile {
    format: String,
    version: u32,
    #[serde(default)]
    history: Vec<BackupDictation>,
    #[serde(default)]
    notes: Vec<BackupNote>,
    #[serde(default)]
    dictionary: Vec<BackupWord>,
    #[serde(default)]
    snippets: Vec<BackupSnippet>,
}

#[derive(Deserialize)]
struct BackupDictation {
    created_at: i64,
    text: String,
    #[serde(default)]
    raw: String,
    #[serde(default)]
    app: String,
    #[serde(default)]
    style: String,
    #[serde(default)]
    delivery: String,
    #[serde(default)]
    duration_ms: i64,
    #[serde(default)]
    pinned: bool,
}

#[derive(Deserialize)]
struct BackupNote {
    created_at: i64,
    #[serde(default)]
    duration_ms: i64,
    #[serde(default)]
    title: String,
    transcript: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    kind: String,
    /// Newline-separated, as stored.
    #[serde(default)]
    speakers: String,
}

#[derive(Deserialize)]
struct BackupWord {
    term: String,
    #[serde(default)]
    replacement: Option<String>,
    #[serde(default)]
    source: String,
}

#[derive(Deserialize)]
struct BackupSnippet {
    trigger: String,
    expansion: String,
}

/// What [`Store::restore`] added (and how many it skipped because they were already here).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Restored {
    pub dictations: i64,
    pub notes: i64,
    pub words: usize,
    pub snippets: usize,
    pub skipped: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_roundtrip_and_search() {
        let store = Store::open_in_memory().unwrap();
        store
            .add_history(&NewHistory { text: "hello world from hams", delivery: "pasted", duration_ms: 3000, ..Default::default() })
            .unwrap();
        let id = store
            .add_history(&NewHistory { text: "second note about groceries", ..Default::default() })
            .unwrap();
        assert_eq!(store.history("", 10).unwrap().len(), 2);
        let found = store.history("groc", 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, id);

        store.update_history_text(id, "edited text").unwrap();
        assert!(store.history("groc", 10).unwrap().is_empty());
        assert_eq!(store.history("edited", 10).unwrap().len(), 1);

        store.set_pinned(id, true).unwrap();
        assert!(store.history("", 10).unwrap()[0].pinned);
        store.delete_history(id).unwrap();
        assert_eq!(store.history("", 10).unwrap().len(), 1);
    }

    #[test]
    fn recent_history_is_newest_first_and_carries_what_was_heard() {
        let store = Store::open_in_memory().unwrap();
        let old = store
            .add_history_at(&NewHistory { text: "Older one.", ..Default::default() }, 1_000)
            .unwrap();
        store
            .add_history_at(&NewHistory { text: "See you on Tauri.", raw: "um see you on tory", ..Default::default() }, 2_000)
            .unwrap();
        store.set_pinned(old, true).unwrap();
        // The History list puts pins first; Home wants the newest dictation.
        assert_eq!(store.history("", 10).unwrap()[0].id, old);
        let recent = store.recent_history(10).unwrap();
        assert_eq!(recent[0].raw, "um see you on tory");
        assert_eq!(recent[0].text, "See you on Tauri.");
        // Rows saved without a transcript fall back to their text.
        assert_eq!(recent[1].raw, "Older one.");
    }

    #[test]
    fn search_tolerates_fts_syntax() {
        let store = Store::open_in_memory().unwrap();
        store.add_history(&NewHistory { text: "quote \"me\" AND or", ..Default::default() }).unwrap();
        assert!(store.history("\"AND (", 10).is_ok());
    }

    #[test]
    fn dictionary_upsert_is_case_insensitive() {
        let store = Store::open_in_memory().unwrap();
        store.upsert_dictionary("Tauri", None, "user").unwrap();
        store.upsert_dictionary("tauri", Some("Tauri 2"), "user").unwrap();
        assert_eq!(store.dictionary().unwrap()[0].term, "tauri", "the spelling given last is the one kept");
        let entries = store.dictionary().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].replacement.as_deref(), Some("Tauri 2"));
    }

    #[test]
    fn notes_round_trip_and_search() {
        let store = Store::open_in_memory().unwrap();
        let id = store.add_note("Standup", "We shipped the overlay today.", "- Overlay shipped", 61_000).unwrap();
        store.add_note("", "Groceries: milk and eggs.", "", 9_000).unwrap();
        assert_eq!(store.notes("").unwrap().len(), 2);
        let found = store.notes("overlay").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].words, 5);
        store.rename_note(id, " Daily standup ").unwrap();
        assert_eq!(store.notes("standup").unwrap()[0].title, "Daily standup");
        store.delete_note(id).unwrap();
        assert_eq!(store.notes("").unwrap().len(), 1);
    }

    #[test]
    fn older_notes_gain_the_new_columns_and_are_searchable() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..2] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch("INSERT INTO notes(created_at, title, transcript) VALUES (1, 'Old', 'from before projects'); PRAGMA user_version = 2;").unwrap();
        let store = Store::init(conn).unwrap();
        let note = &store.notes("projects").unwrap()[0];
        assert_eq!((note.title.as_str(), note.kind.as_str(), note.project_id), ("Old", "voice", None));
    }

    #[test]
    fn projects_hold_notes_and_deleting_one_keeps_them() {
        let store = Store::open_in_memory().unwrap();
        let launch = store.add_project(" Launch ").unwrap();
        assert_eq!(store.add_project("launch").unwrap(), launch, "the same project");
        store.add_project("Hiring").unwrap();
        assert!(store.rename_project(launch, "hiring").is_err());
        assert!(store.add_project("  ").is_err());

        let id = store.add_note("Sync", "we talked", "", 1_000).unwrap();
        store.set_note_project(id, Some(launch)).unwrap();
        let projects = store.projects().unwrap();
        assert_eq!(projects.iter().map(|p| (p.name.as_str(), p.notes)).collect::<Vec<_>>(), [("Hiring", 0), ("Launch", 1)]);

        store.delete_project(launch).unwrap();
        assert_eq!(store.note(id).unwrap().unwrap().project_id, None);
    }

    #[test]
    fn a_recording_cut_short_is_recovered() {
        let store = Store::open_in_memory().unwrap();
        let kept = store.start_note(true, Some(999), "mic").unwrap();
        store.update_note_draft(kept, "we agreed to ship", &[], 30_000).unwrap();
        store.start_note(false, None, "mic").unwrap(); // nothing was said yet
        assert!(store.notes("").unwrap().is_empty(), "drafts aren't listed");
        assert_eq!(store.recover_note_drafts().unwrap(), 1);
        let notes = store.notes("ship").unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].title.as_str(), notes[0].kind.as_str()), ("Recovered: we agreed to ship", "meeting"));
    }

    #[test]
    fn style_samples_are_kept_pruned_and_forgotten() {
        let store = Store::open_in_memory().unwrap();
        assert!(!store.add_style_sample("typed", "chat", "ok").unwrap(), "too short to say anything");
        assert!(store.add_style_sample("typed", "chat", "  see you at the usual place  ").unwrap());
        assert!(!store.add_style_sample("typed", "chat", "see you at the usual place").unwrap(), "a repeat");
        assert!(store.add_style_sample("spoken", "mail", "please send the file when you can").unwrap());
        let kept = store.style_samples(10).unwrap();
        assert_eq!(kept.len(), 2);
        assert_eq!((kept[1].source.as_str(), kept[1].text.as_str()), ("typed", "see you at the usual place"));

        let summary = store.style_summary().unwrap();
        assert_eq!((summary.messages, summary.words), (2, 13));
        assert!(summary.since.is_some());

        // Past the cap, the oldest go first.
        for i in 0..crate::mystyle::MAX_SAMPLES + 5 {
            store.add_style_sample("typed", "chat", &format!("message number {i} is here")).unwrap();
        }
        assert_eq!(store.style_samples(10_000).unwrap().len(), crate::mystyle::MAX_SAMPLES);

        store.forget_style().unwrap();
        assert!(store.style_samples(10).unwrap().is_empty());
        assert!(store.style_summary().unwrap().since.is_none());
    }

    #[test]
    fn retention_and_erase_cover_style_samples() {
        let store = Store::open_in_memory().unwrap();
        store.add_style_sample("typed", "chat", "see you at the usual place").unwrap();
        // Dictations a day old are removed by a retention of zero days; so are the messages.
        std::thread::sleep(std::time::Duration::from_millis(3));
        store.prune_history(0).unwrap();
        assert!(store.style_samples(10).unwrap().is_empty());

        store.add_style_sample("typed", "chat", "see you at the usual place").unwrap();
        crate::mystyle::save_profile(&store, &crate::mystyle::StyleProfile::default()).unwrap();
        store.erase_all().unwrap();
        assert!(store.style_samples(10).unwrap().is_empty());
        assert!(crate::mystyle::profile(&store).unwrap().is_none());
    }

    #[test]
    fn approving_a_suggestion_creates_a_replacement() {
        let store = Store::open_in_memory().unwrap();
        store.add_suggestion("hams", "Hams").unwrap();
        store.add_suggestion("hams", "Hams").unwrap();
        let suggestion = &store.suggestions().unwrap()[0];
        assert_eq!(suggestion.count, 2);
        store.resolve_suggestion(suggestion.id, true).unwrap();
        assert!(store.suggestions().unwrap().is_empty());
        assert_eq!(store.dictionary().unwrap()[0].replacement.as_deref(), Some("Hams"));
    }

    #[test]
    fn streak_counting() {
        let days = |list: &[&str]| list.iter().map(|d| (d.to_string(), 1)).collect::<Vec<_>>();
        assert_eq!(streaks(&days(&["2026-11-05", "2026-11-04", "2026-11-03"]), "2026-11-05"), (3, 3));
        assert_eq!(streaks(&days(&["2026-11-04", "2026-11-03"]), "2026-11-05"), (2, 2));
        assert_eq!(streaks(&days(&["2026-11-02", "2026-11-01"]), "2026-11-05"), (0, 2));
        assert_eq!(streaks(&days(&["2026-03-01", "2026-02-28"]), "2026-03-01"), (2, 2));
        assert_eq!(streaks(&[], "2026-11-05"), (0, 0));
    }

    #[test]
    fn kv_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.get_json::<u32>("x").unwrap(), None);
        store.set_json("x", &7u32).unwrap();
        store.set_json("x", &8u32).unwrap();
        assert_eq!(store.get_json::<u32>("x").unwrap(), Some(8));
    }

    #[test]
    fn old_dictations_are_pruned_but_pinned_and_notes_stay() {
        let store = Store::open_in_memory().unwrap();
        let day = 86_400_000;
        let old = store.add_history_at(&NewHistory { text: "ancient", ..Default::default() }, now_ms() - 40 * day).unwrap();
        let pinned = store.add_history_at(&NewHistory { text: "pinned and old", ..Default::default() }, now_ms() - 40 * day).unwrap();
        store.set_pinned(pinned, true).unwrap();
        store.add_history(&NewHistory { text: "fresh", ..Default::default() }).unwrap();
        let note = store.add_note("Plan", "the plan", "", 1000).unwrap();
        assert_eq!(store.prune_history(30).unwrap(), 1);
        let left: Vec<String> = store.history("", 10).unwrap().into_iter().map(|h| h.text).collect();
        assert!(left.contains(&"fresh".to_string()) && left.contains(&"pinned and old".to_string()));
        assert!(!left.iter().any(|t| t == "ancient"), "{old} should be gone");
        assert!(store.note(note).unwrap().is_some());
        assert!(store.history("ancient", 10).unwrap().is_empty(), "the search index forgot it too");
    }

    #[test]
    fn export_holds_what_was_said_in_both_formats() {
        let store = Store::open_in_memory().unwrap();
        store.add_history(&NewHistory { text: "Send the report.", raw: "send the report", app: "Mail", ..Default::default() }).unwrap();
        store.add_note("Weekly sync", "we talked about launch", "- Launch Friday", 5000).unwrap();
        let markdown = store.export(false).unwrap();
        assert!(markdown.contains("Send the report.") && markdown.contains("Weekly sync") && markdown.contains("Launch Friday"));
        let json: serde_json::Value = serde_json::from_str(&store.export(true).unwrap()).unwrap();
        assert_eq!(json["dictations"][0]["text"], "Send the report.");
        assert_eq!(json["dictations"][0]["heard"], "send the report");
        assert_eq!(json["notes"][0]["title"], "Weekly sync");
        assert_eq!(store.today().unwrap().len(), 10);
    }

    #[test]
    fn erase_all_removes_everything_and_keeps_settings() {
        let dir = std::env::temp_dir().join(format!("hams-erase-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hams.db");
        let store = Store::open(&path).unwrap();
        store.set_json("settings", &1u32).unwrap();
        store.add_history(&NewHistory { text: "needle-in-the-database-file", ..Default::default() }).unwrap();
        store.add_note("n", "needle-in-the-database-file", "", 1).unwrap();
        store.erase_all().unwrap();
        assert!(store.history("", 10).unwrap().is_empty() && store.notes("").unwrap().is_empty());
        assert_eq!(store.get_json::<u32>("settings").unwrap(), Some(1));
        drop(store);
        for file in ["hams.db", "hams.db-wal"] {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                assert!(!bytes.windows(28).any(|w| w == b"needle-in-the-database-file"), "{file} still holds the text");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_restores_onto_a_fresh_phone_with_the_streak_and_everything() {
        let old = Store::open_in_memory().unwrap();
        let day = 86_400_000;
        let now = now_ms();
        for back in 0..3 {
            let id = old
                .add_history_at(&NewHistory { text: "Send the notes to Anna", raw: "send the notes to anna", app: "Mail", style: "casual", delivery: "typed", duration_ms: 2000 }, now - back * day)
                .unwrap();
            if back == 0 {
                old.set_pinned(id, true).unwrap();
            }
        }
        let note = old.add_note("Standup", "Voice 1: we shipped it", "Shipped", 5000).unwrap();
        old.conn.lock().execute("UPDATE notes SET speakers = 'Voice 1' WHERE id = ?1", [note]).unwrap();
        old.upsert_dictionary("Hams", Some("Hams"), "user").unwrap();
        old.upsert_snippet("addr", "1 Main Street").unwrap();
        let file = old.backup().unwrap();

        let fresh = Store::open_in_memory().unwrap();
        let restored = fresh.restore(&file).unwrap();
        assert_eq!((restored.dictations, restored.notes, restored.words, restored.snippets, restored.skipped), (3, 1, 1, 1, 0));
        assert_eq!(fresh.stats().unwrap().current_streak, 3, "the streak is counted from the restored dictations");
        let newest = fresh.recent_history(1).unwrap().remove(0);
        assert_eq!((newest.style.as_str(), newest.app.as_str(), newest.raw.as_str(), newest.pinned), ("casual", "Mail", "send the notes to anna", true));
        let notes = fresh.notes("").unwrap();
        assert_eq!((notes.len(), notes[0].speakers.clone(), notes[0].words), (1, vec!["Voice 1".to_string()], 3));
        assert_eq!(fresh.snippets().unwrap()[0].expansion, "1 Main Street");
    }

    #[test]
    fn restoring_twice_adds_nothing_and_keeps_what_is_here() {
        let store = Store::open_in_memory().unwrap();
        store.add_history(&NewHistory { text: "Hello there", ..Default::default() }).unwrap();
        store.upsert_dictionary("Anna", Some("Anna S."), "user").unwrap();
        let file = store.backup().unwrap();
        store.upsert_dictionary("Anna", Some("Changed"), "user").unwrap();

        let again = store.restore(&file).unwrap();
        assert_eq!((again.dictations, again.words), (0, 0));
        assert_eq!(again.skipped, 1);
        assert_eq!(store.dictionary().unwrap()[0].replacement.as_deref(), Some("Changed"), "what is here wins");
        assert_eq!(store.history("", 10).unwrap().len(), 1);
    }

    #[test]
    fn a_file_that_is_not_a_backup_is_refused_without_changing_anything() {
        let store = Store::open_in_memory().unwrap();
        for bad in ["", "not json", "{}", r#"{"format":"something-else","version":1}"#, r#"{"format":"hams-backup","version":99}"#] {
            assert!(store.restore(bad).is_err(), "{bad}");
        }
        assert!(store.history("", 10).unwrap().is_empty());
        let message = store.restore("not json").unwrap_err().to_string();
        assert!(!message.contains("not json"), "the file's content is not echoed");
    }

    #[test]
    fn insights_count_this_weeks_words_and_the_wrap_from_the_store() {
        let store = Store::open_in_memory().unwrap();
        let (now, day) = (now_ms(), 86_400_000);
        store.add_history_at(&NewHistory { text: "budget review budget", style: "email", ..Default::default() }, now).unwrap();
        store.add_history_at(&NewHistory { text: "budget review old", ..Default::default() }, now - 20 * day).unwrap();
        // Somewhere inside the wrapped week, whatever day the test runs on.
        let out = store.insights(&[]).unwrap();
        let back = (1..=13).find(|n| {
            let date: String = store.conn.lock().query_row("SELECT date('now','localtime', ?1)", [format!("-{n} days")], |r| r.get(0)).unwrap();
            date == out.wrap.to
        });
        store.add_history_at(&NewHistory { text: "launch plan launch", style: "mine", ..Default::default() }, now - back.unwrap() * day).unwrap();

        let out = store.insights(&[]).unwrap();
        assert!(out.week_words >= 3);
        assert_eq!(out.wrap.dictations, 1);
        assert_eq!(out.wrap.languages[0].words, vec!["launch"]);
        assert_eq!(out.wrap.styles[0].name, "mine");

        store.add_style_use("mine").unwrap();
        store.clear_history(false).unwrap();
        let count: i64 = store.conn.lock().query_row("SELECT COUNT(*) FROM style_uses", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0, "clearing history forgets the style uses too");
    }
}
