//! Local dictation history: SQLite with an FTS5 index.

pub mod audio_store;

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::Serialize;

pub use audio_store::AudioStore;

use crate::pipeline::TranscriptStatus;
use crate::text::{fold, is_word_char};

const SCHEMA_VERSION: i64 = 7;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS dictations (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at_ms INTEGER NOT NULL,
    profile_id    TEXT    NOT NULL,
    raw_text      TEXT    NOT NULL,
    text          TEXT    NOT NULL,
    status        TEXT    NOT NULL,
    audio_ms      INTEGER NOT NULL,
    latency_ms    INTEGER NOT NULL,
    audio_path    TEXT,
    error_code    TEXT,
    language      TEXT,
    -- Turkish-folded copies (see text::fold) that the FTS index is built from.
    search_text   TEXT    NOT NULL,
    search_raw    TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS dictations_created ON dictations(created_at_ms);
CREATE VIRTUAL TABLE IF NOT EXISTS dictations_fts USING fts5(
    search_text, search_raw,
    content = 'dictations', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS dictations_ai AFTER INSERT ON dictations BEGIN
    INSERT INTO dictations_fts(rowid, search_text, search_raw) VALUES (new.id, new.search_text, new.search_raw);
END;
CREATE TRIGGER IF NOT EXISTS dictations_ad AFTER DELETE ON dictations BEGIN
    INSERT INTO dictations_fts(dictations_fts, rowid, search_text, search_raw)
    VALUES ('delete', old.id, old.search_text, old.search_raw);
END;
CREATE TRIGGER IF NOT EXISTS dictations_au AFTER UPDATE OF search_text, search_raw ON dictations BEGIN
    INSERT INTO dictations_fts(dictations_fts, rowid, search_text, search_raw)
    VALUES ('delete', old.id, old.search_text, old.search_raw);
    INSERT INTO dictations_fts(rowid, search_text, search_raw) VALUES (new.id, new.search_text, new.search_raw);
END;
";

const COLUMNS: &str = "id, created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, audio_path, error_code, language, cleanup_status, cleanup_model, mode, agent, cleanup_style_id, source_text, instruction";

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("history database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("history file error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dictation {
    pub id: i64,
    pub created_at_ms: i64,
    pub profile_id: String,
    pub raw_text: String,
    pub text: String,
    pub status: TranscriptStatus,
    pub audio_ms: u64,
    pub latency_ms: u64,
    pub audio_path: Option<String>,
    pub error_code: Option<String>,
    pub language: Option<String>,
    pub cleanup_status: Option<crate::cleanup::CleanupStatus>,
    pub cleanup_model: Option<String>,
    pub cleanup_style_id: Option<String>,
    pub source_text: Option<String>,
    pub instruction: Option<String>,
    pub mode: String,
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewDictation<'a> {
    pub created_at_ms: i64,
    pub profile_id: &'a str,
    pub raw_text: &'a str,
    pub text: &'a str,
    pub status: TranscriptStatus,
    pub audio_ms: u64,
    pub latency_ms: u64,
    pub error_code: Option<&'a str>,
    pub language: Option<&'a str>,
    pub cleanup_status: Option<crate::cleanup::CleanupStatus>,
    pub cleanup_model: Option<&'a str>,
    pub cleanup_style_id: Option<&'a str>,
    pub source_text: Option<&'a str>,
    pub instruction: Option<&'a str>,
    pub mode: &'a str,
    pub agent: Option<&'a str>,
}

pub struct HistoryStore {
    conn: Connection,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UsageStats {
    pub dictations: u64,
    pub successful: u64,
    pub audio_ms: u64,
    pub characters: u64,
    pub average_latency_ms: f64,
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, HistoryError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, HistoryError> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < SCHEMA_VERSION {
            // Serialize migrations and recheck after a concurrent opener finishes.
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if version >= SCHEMA_VERSION {
                tx.commit()?;
                return Ok(Self { conn });
            }
            let existing: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'dictations')",
                [],
                |r| r.get(0),
            )?;
            if existing && version >= 2 {
                if version < 3 {
                    tx.execute_batch("ALTER TABLE dictations ADD COLUMN language TEXT;")?;
                }
            } else {
                if existing {
                    tx.execute_batch(
                        "DROP TRIGGER IF EXISTS dictations_ai;
                    DROP TRIGGER IF EXISTS dictations_ad; DROP TRIGGER IF EXISTS dictations_au;
                    DROP TABLE IF EXISTS dictations_fts; DROP INDEX IF EXISTS dictations_created;
                    ALTER TABLE dictations RENAME TO dictations_v1;",
                    )?;
                }
                tx.execute_batch(SCHEMA)?;
                if existing {
                    tx.execute_batch("INSERT INTO dictations
                    (id, created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, audio_path, search_text, search_raw)
                    SELECT id, created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, audio_path, search_text, search_raw FROM dictations_v1;
                    DROP TABLE dictations_v1;")?;
                }
            }
            if version < 4 {
                tx.execute_batch("ALTER TABLE dictations ADD COLUMN cleanup_status TEXT; ALTER TABLE dictations ADD COLUMN cleanup_model TEXT;")?;
            }
            if version < 5 {
                tx.execute_batch("ALTER TABLE dictations ADD COLUMN mode TEXT NOT NULL DEFAULT 'dictation'; ALTER TABLE dictations ADD COLUMN agent TEXT;")?;
            }
            if version < 6 {
                tx.execute_batch("ALTER TABLE dictations ADD COLUMN cleanup_style_id TEXT;")?;
            }
            tx.execute_batch("ALTER TABLE dictations ADD COLUMN source_text TEXT; ALTER TABLE dictations ADD COLUMN instruction TEXT;")?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        Ok(Self { conn })
    }

    pub fn insert(&self, d: &NewDictation<'_>) -> Result<i64, HistoryError> {
        let (raw_text, text) = if d.status == TranscriptStatus::Failed { ("", "") } else { (d.raw_text, d.text) };
        self.conn.execute(
            "INSERT INTO dictations
               (created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, search_text, search_raw, error_code, language, cleanup_status, cleanup_model, mode, agent, cleanup_style_id, source_text, instruction)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                d.created_at_ms,
                d.profile_id,
                raw_text,
                text,
                d.status.as_str(),
                d.audio_ms as i64,
                d.latency_ms as i64,
                fold(text),
                fold(raw_text),
                safe_error_code(d.error_code),
                d.language,
                d.cleanup_status.map(|s| s.as_str()),
                d.cleanup_model,
                d.mode,
                d.agent,
                d.cleanup_style_id,
                d.source_text,
                d.instruction
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_audio_path(&self, id: i64, path: &str) -> Result<(), HistoryError> {
        self.conn.execute("UPDATE dictations SET audio_path = ?1 WHERE id = ?2", params![path, id])?;
        Ok(())
    }

    /// Edits only the displayed transcript and its search index. The recognized
    /// `raw_text`, audio, timestamps and processing metadata remain retrievable.
    /// Failed/filtered rows must be recovered rather than edited into successes.
    pub fn update_text(&self, id: i64, text: &str) -> Result<Option<Dictation>, HistoryError> {
        if self.conn.execute(
            "UPDATE dictations SET text=?2, search_text=?3 WHERE id=?1 AND status='ok'",
            params![id, text, fold(text)],
        )? == 0
        {
            return Ok(None);
        }
        self.get(id)
    }

    /// Replaces content in place; id and original recording time remain unchanged.
    /// Returns false if the user deleted the row while a retry was running.
    pub fn replace(&self, id: i64, d: &NewDictation<'_>, keep_audio: bool) -> Result<bool, HistoryError> {
        let (raw_text, text) = if d.status == TranscriptStatus::Failed { ("", "") } else { (d.raw_text, d.text) };
        Ok(self.conn.execute(
            "UPDATE dictations SET profile_id=?2, raw_text=?3, text=?4, status=?5, audio_ms=?6,
             latency_ms=?7, search_text=?8, search_raw=?9, error_code=?10,
             audio_path=CASE WHEN ?11 THEN audio_path ELSE NULL END, language=?12, cleanup_status=?13, cleanup_model=?14, mode=?15, agent=?16, cleanup_style_id=?17, source_text=?18, instruction=?19 WHERE id=?1",
            params![
                id,
                d.profile_id,
                raw_text,
                text,
                d.status.as_str(),
                d.audio_ms as i64,
                d.latency_ms as i64,
                fold(text),
                fold(raw_text),
                safe_error_code(d.error_code),
                keep_audio,
                d.language,
                d.cleanup_status.map(|s| s.as_str()),
                d.cleanup_model,
                d.mode,
                d.agent,
                d.cleanup_style_id,
                d.source_text,
                d.instruction
            ],
        )? != 0)
    }

    /// Aggregates all retained history, without returning transcript content to the caller.
    /// `since_ms` is inclusive and `until_ms` is exclusive (local-day bounds supplied by the UI).
    pub fn usage(&self, since_ms: Option<i64>, until_ms: i64) -> Result<UsageStats, HistoryError> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(status = 'ok'), 0), COALESCE(SUM(audio_ms), 0),
             COALESCE(SUM(CASE WHEN status = 'ok' THEN LENGTH(text) ELSE 0 END), 0),
             COALESCE(AVG(CASE WHEN status = 'ok' THEN latency_ms END), 0)
             FROM dictations WHERE created_at_ms >= ?1 AND created_at_ms < ?2",
            params![since_ms.unwrap_or(i64::MIN), until_ms],
            |row| {
                Ok(UsageStats {
                    dictations: row.get::<_, i64>(0)?.max(0) as u64,
                    successful: row.get::<_, i64>(1)?.max(0) as u64,
                    audio_ms: row.get::<_, i64>(2)?.max(0) as u64,
                    characters: row.get::<_, i64>(3)?.max(0) as u64,
                    average_latency_ms: row.get(4)?,
                })
            },
        )?)
    }

    pub fn get(&self, id: i64) -> Result<Option<Dictation>, HistoryError> {
        let sql = format!("SELECT {COLUMNS} FROM dictations WHERE id = ?1");
        Ok(self.conn.query_row(&sql, [id], from_row).optional()?)
    }

    pub fn recent(&self, limit: usize, before_id: Option<i64>) -> Result<Vec<Dictation>, HistoryError> {
        let sql = format!("SELECT {COLUMNS} FROM dictations WHERE id < ?1 ORDER BY id DESC LIMIT ?2");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![before_id.unwrap_or(i64::MAX), limit as i64], from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Dictation>, HistoryError> {
        let Some(fts) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM dictations
             WHERE id IN (SELECT rowid FROM dictations_fts WHERE dictations_fts MATCH ?1)
             ORDER BY id DESC LIMIT ?2"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![fts, limit as i64], from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn delete(&self, id: i64) -> Result<Option<String>, HistoryError> {
        let path = self
            .conn
            .query_row("SELECT audio_path FROM dictations WHERE id = ?1", [id], |row| row.get::<_, Option<String>>(0))
            .optional()?
            .flatten();
        self.conn.execute("DELETE FROM dictations WHERE id = ?1", [id])?;
        Ok(path)
    }

    pub fn clear(&self) -> Result<Vec<String>, HistoryError> {
        let paths = self.audio_paths_before(i64::MAX)?;
        self.conn.execute("DELETE FROM dictations", [])?;
        Ok(paths)
    }

    /// Deletes the oldest recording dates first (id breaks ties), including failures.
    /// Returns detached audio paths for the caller to delete. Zero means unlimited.
    pub fn trim_to_max_entries(&mut self, max_entries: u32) -> Result<Vec<String>, HistoryError> {
        if max_entries == 0 {
            return Ok(Vec::new());
        }
        let tx = self.conn.transaction()?;
        let paths = {
            let mut stmt = tx.prepare(
                "SELECT audio_path FROM dictations WHERE id IN (
                    SELECT id FROM dictations ORDER BY created_at_ms DESC, id DESC LIMIT -1 OFFSET ?1
                ) AND audio_path IS NOT NULL ORDER BY created_at_ms, id",
            )?;
            stmt.query_map([max_entries], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?
        };
        tx.execute(
            "DELETE FROM dictations WHERE id IN (
                SELECT id FROM dictations ORDER BY created_at_ms DESC, id DESC LIMIT -1 OFFSET ?1
            )",
            [max_entries],
        )?;
        tx.commit()?;
        Ok(paths)
    }

    /// Detaches audio files of dictations created before `older_than_ms` and
    /// returns their paths for deletion.
    pub fn take_expired_audio(&self, older_than_ms: i64) -> Result<Vec<String>, HistoryError> {
        let mut stmt = self.conn.prepare(
            "SELECT audio_path FROM dictations
            WHERE audio_path IS NOT NULL AND created_at_ms < ?1 AND status != 'failed' ORDER BY id",
        )?;
        let paths = stmt.query_map([older_than_ms], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        self.conn.execute(
            "UPDATE dictations SET audio_path = NULL WHERE audio_path IS NOT NULL AND created_at_ms < ?1 AND status != 'failed'",
            [older_than_ms],
        )?;
        Ok(paths)
    }

    fn audio_paths_before(&self, before_ms: i64) -> Result<Vec<String>, HistoryError> {
        let mut stmt = self.conn.prepare(
            "SELECT audio_path FROM dictations WHERE audio_path IS NOT NULL AND created_at_ms < ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([before_ms], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Dictation> {
    let status: String = row.get(5)?;
    Ok(Dictation {
        id: row.get(0)?,
        created_at_ms: row.get(1)?,
        profile_id: row.get(2)?,
        raw_text: row.get(3)?,
        text: row.get(4)?,
        status: TranscriptStatus::parse(&status).unwrap_or(TranscriptStatus::Ok),
        audio_ms: row.get::<_, i64>(6)? as u64,
        latency_ms: row.get::<_, i64>(7)? as u64,
        audio_path: row.get(8)?,
        error_code: row.get(9)?,
        language: row.get(10)?,
        cleanup_status: row.get::<_, Option<String>>(11)?.as_deref().and_then(crate::cleanup::CleanupStatus::parse),
        cleanup_model: row.get(12)?,
        mode: row.get(13)?,
        agent: row.get(14)?,
        cleanup_style_id: row.get(15)?,
        source_text: row.get(16)?,
        instruction: row.get(17)?,
    })
}

fn safe_error_code(code: Option<&str>) -> Option<&str> {
    code.map(|code| match code {
        "invalid_key"
        | "payment_required"
        | "too_large"
        | "rate_limited"
        | "server"
        | "network"
        | "timeout"
        | "bad_response"
        | "rejected"
        | "audio"
        | "cancelled"
        | "local_runtime_integrity"
        | "ask_directory" => code,
        _ => "rejected",
    })
}

/// Turns free text into an FTS5 query of quoted prefix terms, so user input can
/// never be parsed as FTS5 syntax. Returns `None` when nothing searchable is left.
pub fn fts_query(input: &str) -> Option<String> {
    let cleaned: String = fold(input).chars().map(|c| if is_word_char(c) { c } else { ' ' }).collect();
    let terms: Vec<String> = cleaned.split_whitespace().map(|t| format!("\"{t}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_opens_migrate_a_database_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let lock = Connection::open(&path).unwrap();
        lock.execute_batch("PRAGMA journal_mode=WAL; BEGIN IMMEDIATE;").unwrap();
        let barrier = std::sync::Barrier::new(5);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        assert_eq!(HistoryStore::open(&path).unwrap().recent(10, None).unwrap().len(), 0);
                    })
                })
                .collect();
            barrier.wait();
            std::thread::sleep(std::time::Duration::from_millis(60));
            lock.execute_batch("COMMIT").unwrap();
            for worker in workers {
                worker.join().unwrap();
            }
        });
    }

    #[test]
    fn correcting_text_preserves_recognition_and_updates_fts_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let store = HistoryStore::open(&path).unwrap();
        let id = store.insert(&entry("Displayed original", "Recognized original", 1)).unwrap();
        let original = store.get(id).unwrap().unwrap();
        let updated = store.update_text(id, "Corrected İstanbul").unwrap().unwrap();
        let mut expected = original;
        expected.text = "Corrected İstanbul".into();
        assert_eq!(updated, expected);
        assert!(store.search("Displayed", 10).unwrap().is_empty());
        assert_eq!(store.search("ıstanbul", 10).unwrap()[0].id, id);
        assert_eq!(store.search("Recognized", 10).unwrap()[0].id, id);
        assert!(store.update_text(i64::MAX, "Missing").unwrap().is_none());
        let mut failed = entry("", "", 2);
        failed.status = TranscriptStatus::Failed;
        let failed_id = store.insert(&failed).unwrap();
        assert!(store.update_text(failed_id, "Not a recovery").unwrap().is_none());
        drop(store);
        let reopened = HistoryStore::open(&path).unwrap();
        assert_eq!(reopened.get(id).unwrap().unwrap(), expected);
    }

    #[test]
    fn version_six_migrates_modes_and_preserves_originals_on_failed_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v6.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch("ALTER TABLE dictations ADD COLUMN cleanup_status TEXT;
            ALTER TABLE dictations ADD COLUMN cleanup_model TEXT;
            ALTER TABLE dictations ADD COLUMN mode TEXT NOT NULL DEFAULT 'dictation';
            ALTER TABLE dictations ADD COLUMN agent TEXT;
            ALTER TABLE dictations ADD COLUMN cleanup_style_id TEXT;
            PRAGMA user_version=6;
            INSERT INTO dictations (id,created_at_ms,profile_id,raw_text,text,status,audio_ms,latency_ms,audio_path,search_text,search_raw,cleanup_style_id)
            VALUES (9,1,'old','Original','Retained','ok',100,10,'old.wav','retained','original','formal');").unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let old = store.get(9).unwrap().unwrap();
        assert_eq!(old.source_text, None);
        assert_eq!(old.instruction, None);
        assert_eq!(old.mode, "dictation");
        assert_eq!(old.cleanup_style_id.as_deref(), Some("formal"));
        assert_eq!(store.search("retained", 10).unwrap()[0].id, 9);
        let mut next = entry("Result", "Instruction", 10);
        next.mode = "edit";
        next.source_text = Some("Selected original");
        next.instruction = Some("Make this polite");
        let id = store.insert(&next).unwrap();
        assert!(id > 9);
        next.status = TranscriptStatus::Failed;
        next.error_code = Some("rejected");
        store.replace(id, &next, false).unwrap();
        let failed = store.get(id).unwrap().unwrap();
        assert!(failed.text.is_empty());
        assert_eq!(failed.mode, "edit");
        assert_eq!(failed.source_text.as_deref(), next.source_text);
        assert_eq!(failed.instruction.as_deref(), next.instruction);
        next.status = TranscriptStatus::Ok;
        next.mode = "translate";
        next.instruction = None;
        store.replace(id, &next, false).unwrap();
        let translated = store.get(id).unwrap().unwrap();
        assert_eq!(translated.mode, "translate");
        assert_eq!(translated.text, "Result");
        assert_eq!(translated.source_text.as_deref(), Some("Selected original"));
        drop(store);
        assert_eq!(HistoryStore::open(&path).unwrap().get(id).unwrap().unwrap(), translated);
    }

    #[test]
    fn version_five_adds_nullable_style_and_preserves_search_audio_and_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v5.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch("ALTER TABLE dictations ADD COLUMN cleanup_status TEXT;
            ALTER TABLE dictations ADD COLUMN cleanup_model TEXT;
            ALTER TABLE dictations ADD COLUMN mode TEXT NOT NULL DEFAULT 'dictation';
            ALTER TABLE dictations ADD COLUMN agent TEXT; PRAGMA user_version=5;
            INSERT INTO dictations (created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, audio_path, search_text, search_raw)
            VALUES (10, 'old', 'original', 'retained', 'ok', 100, 10, 'old.wav', 'retained', 'original');").unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let old = store.get(1).unwrap().unwrap();
        assert_eq!(old.cleanup_style_id, None);
        assert_eq!(old.audio_path.as_deref(), Some("old.wav"));
        assert_eq!(store.search("retained", 10).unwrap().len(), 1);
        let mut next = entry("new result", "original", 20);
        next.cleanup_style_id = Some("raw");
        let id = store.insert(&next).unwrap();
        assert_eq!(store.get(id).unwrap().unwrap().cleanup_style_id.as_deref(), Some("raw"));
        next.cleanup_style_id = Some("formal");
        store.replace(1, &next, true).unwrap();
        let replaced = store.get(1).unwrap().unwrap();
        assert_eq!(replaced.created_at_ms, 10);
        assert_eq!(replaced.cleanup_style_id.as_deref(), Some("formal"));
        assert_eq!(replaced.audio_path.as_deref(), Some("old.wav"));
        drop(store);
        assert_eq!(HistoryStore::open(&path).unwrap().get(1).unwrap().unwrap(), replaced);
    }

    #[test]
    fn version_four_migration_preserves_dictations_and_round_trips_ask() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v4.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch("ALTER TABLE dictations ADD COLUMN cleanup_status TEXT; ALTER TABLE dictations ADD COLUMN cleanup_model TEXT; PRAGMA user_version=4;").unwrap();
        conn.execute("INSERT INTO dictations (created_at_ms, profile_id, raw_text, text, status, audio_ms, latency_ms, search_text, search_raw) VALUES (1, 'old', 'original', 'retained', 'ok', 100, 10, 'retained', 'original')", []).unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let row = store.get(1).unwrap().unwrap();
        assert_eq!((row.mode.as_str(), row.agent), ("dictation", None));
        assert_eq!(row.text, "retained");
        let mut ask = entry("answer", "request", 2);
        ask.mode = "ask";
        ask.agent = Some("Codex");
        let id = store.insert(&ask).unwrap();
        let row = store.get(id).unwrap().unwrap();
        assert_eq!(
            (row.raw_text.as_str(), row.text.as_str(), row.mode.as_str(), row.agent.as_deref()),
            ("request", "answer", "ask", Some("Codex"))
        );
        assert_eq!(store.search("request", 10).unwrap().len(), 1);
        drop(store);
        assert_eq!(HistoryStore::open(&path).unwrap().recent(10, None).unwrap().len(), 2);
    }

    #[test]
    fn cap_removes_oldest_dates_then_ids_including_failed_audio_and_fts() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let newer = store.insert(&entry("retained", "retained", 300)).unwrap();
        let older = store.insert(&entry("removed", "removed", 100)).unwrap();
        store.set_audio_path(older, "old.wav").unwrap();
        let mut failed = entry("", "", 100);
        failed.status = TranscriptStatus::Failed;
        let failure = store.insert(&failed).unwrap();
        store.set_audio_path(failure, "failed.wav").unwrap();
        let newest = store.insert(&entry("latest", "latest", 400)).unwrap();
        assert!(store.trim_to_max_entries(0).unwrap().is_empty());
        assert_eq!(store.recent(10, None).unwrap().len(), 4);
        assert_eq!(store.trim_to_max_entries(3).unwrap(), ["old.wav"]);
        assert!(store.get(older).unwrap().is_none());
        assert!(store.search("removed", 10).unwrap().is_empty());
        assert_eq!(store.trim_to_max_entries(2).unwrap(), ["failed.wav"]);
        assert_eq!(ids(&store.recent(10, None).unwrap()), [newest, newer]);
        assert!(store.trim_to_max_entries(2).unwrap().is_empty());
        assert!(store.trim_to_max_entries(1000).unwrap().is_empty());
        assert!(store.insert(&entry("next", "next", 500)).unwrap() > newest);
    }

    #[test]
    fn version_three_migration_keeps_raw_final_and_search_and_round_trips_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v3.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch("PRAGMA user_version=3;
            INSERT INTO dictations VALUES (10, 123, 'old', 'raw words', 'final words', 'ok', 1000, 10, NULL, NULL, 'en', 'final words', 'raw words');").unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let old = store.get(10).unwrap().unwrap();
        assert_eq!(old.raw_text, "raw words");
        assert_eq!(old.text, "final words");
        assert_eq!((old.cleanup_status, old.cleanup_model), (None, None));
        assert_eq!(store.search("final", 5).unwrap()[0].id, 10);
        let mut next = entry("edited text", "original input", 456);
        next.cleanup_status = Some(crate::cleanup::CleanupStatus::Ok);
        next.cleanup_model = Some("custom-model");
        let id = store.insert(&next).unwrap();
        assert!(id > 10);
        assert_eq!(store.get(id).unwrap().unwrap().cleanup_status, next.cleanup_status);
        assert_eq!(store.get(id).unwrap().unwrap().cleanup_model.as_deref(), next.cleanup_model);
        next.cleanup_status = Some(crate::cleanup::CleanupStatus::Failed);
        store.replace(10, &next, false).unwrap();
        drop(store);
        let store = HistoryStore::open(&path).unwrap();
        let row = store.get(10).unwrap().unwrap();
        assert_eq!(row.created_at_ms, 123);
        assert_eq!(row.cleanup_status, next.cleanup_status);
        assert_eq!(row.cleanup_model.as_deref(), next.cleanup_model);
        assert_eq!(store.search("edited", 5).unwrap().len(), 2);
    }

    #[test]
    fn version_two_migration_keeps_failures_search_audio_and_id_sequence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(&SCHEMA.replace("    language      TEXT,", "")).unwrap();
        conn.execute_batch("PRAGMA user_version=2;
            INSERT INTO dictations VALUES (42, 123, 'old', '', '', 'failed', 1000, 10, 'audio/42.wav', 'timeout', '', '');
            INSERT INTO dictations VALUES (99, 124, 'old', 'original', 'retained', 'ok', 1000, 10, NULL, NULL, 'retained', 'original');
            DELETE FROM dictations WHERE id=99;").unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let row = store.get(42).unwrap().unwrap();
        assert_eq!(row.language, None);
        assert_eq!(row.error_code.as_deref(), Some("timeout"));
        assert_eq!(row.audio_path.as_deref(), Some("audio/42.wav"));
        let mut replacement = entry("retained", "original", 999);
        replacement.language = Some("tr");
        store.replace(42, &replacement, true).unwrap();
        assert_eq!(store.get(42).unwrap().unwrap().language.as_deref(), Some("tr"));
        assert_eq!(store.get(42).unwrap().unwrap().created_at_ms, 123);
        assert_eq!(ids(&store.search("retained", 10).unwrap()), [42]);
        assert!(store.insert(&replacement).unwrap() > 99);
        drop(store);
        let store = HistoryStore::open(&path).unwrap();
        assert_eq!(store.get(42).unwrap().unwrap().language.as_deref(), Some("tr"));
        assert_eq!(store.recent(10, None).unwrap()[0].language.as_deref(), Some("tr"));
    }

    #[test]
    fn version_one_migration_preserves_rows_fts_and_never_reuses_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let legacy = SCHEMA
            .replace("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER PRIMARY KEY")
            .replace("    error_code    TEXT,", "");
        let legacy = legacy.replace("    language      TEXT,", "");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(&legacy).unwrap();
        conn.execute_batch("PRAGMA user_version=1;
            INSERT INTO dictations VALUES (42, 123, 'old', 'original', 'retained', 'ok', 500, 10, '42.wav', 'retained', 'original');").unwrap();
        drop(conn);
        let store = HistoryStore::open(&path).unwrap();
        let row = store.get(42).unwrap().unwrap();
        assert_eq!(row.created_at_ms, 123);
        assert_eq!(row.audio_path.as_deref(), Some("42.wav"));
        assert_eq!(row.error_code, None);
        assert_eq!(ids(&store.search("retained", 10).unwrap()), [42]);
        store.delete(42).unwrap();
        let next = store.insert(&entry("new", "new", 200)).unwrap();
        assert!(next > 42);
        store.clear().unwrap();
        drop(store);
        let store = HistoryStore::open(&path).unwrap();
        assert!(store.insert(&entry("after reopen", "", 300)).unwrap() > next);
    }

    #[test]
    fn failures_are_sanitized_retained_and_replaced_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let store = HistoryStore::open(&path).unwrap();
        let mut failed = entry("private provider body", "private key", 123);
        failed.status = TranscriptStatus::Failed;
        failed.error_code = Some("timeout");
        let id = store.insert(&failed).unwrap();
        store.set_audio_path(id, "audio.wav").unwrap();
        assert!(store.take_expired_audio(1000).unwrap().is_empty());
        drop(store);
        let store = HistoryStore::open(&path).unwrap();
        let row = store.get(id).unwrap().unwrap();
        assert_eq!(row.status, TranscriptStatus::Failed);
        assert_eq!(row.error_code.as_deref(), Some("timeout"));
        assert!(row.text.is_empty() && row.raw_text.is_empty());
        let recovered = entry("recovered", "raw", 999);
        assert!(store.replace(id, &recovered, false).unwrap());
        let row = store.get(id).unwrap().unwrap();
        assert_eq!((row.id, row.created_at_ms), (id, 123));
        assert_eq!(row.error_code, None);
        assert_eq!(row.audio_path, None);
        assert_eq!(ids(&store.search("recovered", 10).unwrap()), [id]);
        store.delete(id).unwrap();
        assert!(!store.replace(id, &recovered, false).unwrap());
        failed.error_code = Some("private provider body");
        let id = store.insert(&failed).unwrap();
        assert_eq!(store.get(id).unwrap().unwrap().error_code.as_deref(), Some("rejected"));
    }

    #[test]
    fn payment_required_round_trips_through_sqlite_insert_and_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let store = HistoryStore::open(&path).unwrap();
        let mut failed = entry("", "", 123);
        failed.status = TranscriptStatus::Failed;
        failed.error_code = Some("payment_required");
        let inserted = store.insert(&failed).unwrap();
        let replaced = store.insert(&entry("", "", 456)).unwrap();
        assert!(store.replace(replaced, &failed, false).unwrap());
        drop(store);

        let store = HistoryStore::open(&path).unwrap();
        for id in [inserted, replaced] {
            assert_eq!(store.get(id).unwrap().unwrap().error_code.as_deref(), Some("payment_required"));
        }
    }

    #[test]
    fn usage_aggregates_all_rows_with_inclusive_start_and_exclusive_end() {
        let store = HistoryStore::open_in_memory().unwrap();
        for i in 0..12 {
            store.insert(&entry("üç", "x", i)).unwrap();
        }
        let mut empty = entry("", "", 12);
        empty.status = TranscriptStatus::Empty;
        empty.latency_ms = 9_000;
        store.insert(&empty).unwrap();
        let stats = store.usage(Some(5), 13).unwrap();
        assert_eq!(stats.dictations, 8);
        assert_eq!(stats.successful, 7);
        assert_eq!(stats.characters, 14);
        assert_eq!(stats.audio_ms, 8_000);
        assert_eq!(stats.average_latency_ms, 800.0);
        assert_eq!(store.usage(None, 12).unwrap().dictations, 12);
        store.clear().unwrap();
        assert_eq!(store.usage(None, 13).unwrap(), UsageStats::default());
    }

    fn entry<'a>(text: &'a str, raw_text: &'a str, created_at_ms: i64) -> NewDictation<'a> {
        NewDictation {
            source_text: None,
            instruction: None,
            mode: "dictation",
            agent: None,
            created_at_ms,
            profile_id: "groq",
            raw_text,
            text,
            status: TranscriptStatus::Ok,
            audio_ms: 1_000,
            latency_ms: 800,
            error_code: None,
            language: None,
            cleanup_status: None,
            cleanup_model: None,
            cleanup_style_id: None,
        }
    }

    fn ids(list: &[Dictation]) -> Vec<i64> {
        list.iter().map(|d| d.id).collect()
    }

    #[test]
    fn insert_and_get_round_trip() {
        let store = HistoryStore::open_in_memory().unwrap();
        let id = store.insert(&entry("Claude Code'u aç", "cloud code'u aç", 1_000)).unwrap();
        let d = store.get(id).unwrap().unwrap();
        assert_eq!(d.text, "Claude Code'u aç");
        assert_eq!(d.raw_text, "cloud code'u aç");
        assert_eq!((d.status, d.audio_ms, d.latency_ms, d.audio_path), (TranscriptStatus::Ok, 1_000, 800, None));
        assert!(store.get(id + 1).unwrap().is_none());
    }

    #[test]
    fn recent_is_newest_first_and_pages() {
        let store = HistoryStore::open_in_memory().unwrap();
        for i in 0..5 {
            store.insert(&entry("x", "x", i)).unwrap();
        }
        assert_eq!(ids(&store.recent(2, None).unwrap()), [5, 4]);
        assert_eq!(ids(&store.recent(2, Some(4)).unwrap()), [3, 2]);
    }

    #[test]
    fn search_covers_text_raw_text_prefixes_and_diacritics() {
        let store = HistoryStore::open_in_memory().unwrap();
        let a = store.insert(&entry("Claude Code'u aç", "cloud code'u aç", 1)).unwrap();
        let b = store.insert(&entry("o hâlâ burada", "o hala burada", 2)).unwrap();
        assert_eq!(ids(&store.search("claude", 10).unwrap()), [a]);
        assert_eq!(ids(&store.search("cloud", 10).unwrap()), [a]);
        assert_eq!(ids(&store.search("burad", 10).unwrap()), [b]);
        assert_eq!(ids(&store.search("hâlâ", 10).unwrap()), [b]);
        assert_eq!(ids(&store.search("code'u", 10).unwrap()), [a]);
        let c = store.insert(&entry("kalıcı ayar", "kalıcı ayar", 3)).unwrap();
        assert_eq!(ids(&store.search("KALICI", 10).unwrap()), [c]);
        assert_eq!(ids(&store.search("kalici", 10).unwrap()), [c]);
    }

    #[test]
    fn search_tolerates_fts_syntax_and_empty_input() {
        let store = HistoryStore::open_in_memory().unwrap();
        store.insert(&entry("merhaba", "merhaba", 1)).unwrap();
        for query in ["", "   ", "\"(*", "AND OR NOT", "merhaba\" OR \"x"] {
            store.search(query, 10).unwrap_or_else(|e| panic!("{query:?}: {e}"));
        }
        assert!(store.search("\"(*", 10).unwrap().is_empty());
    }

    #[test]
    fn delete_and_clear_return_audio_paths() {
        let store = HistoryStore::open_in_memory().unwrap();
        let a = store.insert(&entry("bir", "bir", 1)).unwrap();
        let b = store.insert(&entry("iki", "iki", 2)).unwrap();
        store.insert(&entry("üç", "üç", 3)).unwrap();
        store.set_audio_path(a, "a.wav").unwrap();
        store.set_audio_path(b, "b.wav").unwrap();

        assert_eq!(store.delete(a).unwrap().as_deref(), Some("a.wav"));
        assert!(store.search("bir", 10).unwrap().is_empty());
        assert_eq!(store.clear().unwrap(), ["b.wav"]);
        assert!(store.recent(10, None).unwrap().is_empty());
    }

    #[test]
    fn expired_audio_is_detached_once() {
        let store = HistoryStore::open_in_memory().unwrap();
        let old = store.insert(&entry("eski", "eski", 100)).unwrap();
        let new = store.insert(&entry("yeni", "yeni", 900)).unwrap();
        store.set_audio_path(old, "old.wav").unwrap();
        store.set_audio_path(new, "new.wav").unwrap();
        assert_eq!(store.take_expired_audio(500).unwrap(), ["old.wav"]);
        assert_eq!(store.get(old).unwrap().unwrap().audio_path, None);
        assert_eq!(store.get(new).unwrap().unwrap().audio_path.as_deref(), Some("new.wav"));
        assert!(store.take_expired_audio(500).unwrap().is_empty());
    }

    #[test]
    fn file_database_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("history.db");
        {
            let store = HistoryStore::open(&path).unwrap();
            store.insert(&entry("kalıcı", "kalıcı", 1)).unwrap();
        }
        let store = HistoryStore::open(&path).unwrap();
        assert_eq!(store.recent(10, None).unwrap().len(), 1);
        assert_eq!(store.search("kalıcı", 10).unwrap().len(), 1);
    }

    #[test]
    fn fts_query_quotes_word_tokens() {
        assert_eq!(fts_query("Claude code'u").as_deref(), Some("\"claude\"* \"code\"* \"u\"*"));
        assert_eq!(fts_query(" \"(* "), None);
    }

    #[test]
    fn half_created_schema_is_repaired_on_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE dictations (id INTEGER PRIMARY KEY, created_at_ms INTEGER NOT NULL,
                 profile_id TEXT NOT NULL, raw_text TEXT NOT NULL, text TEXT NOT NULL, status TEXT NOT NULL,
                 audio_ms INTEGER NOT NULL, latency_ms INTEGER NOT NULL, audio_path TEXT,
                 search_text TEXT NOT NULL, search_raw TEXT NOT NULL);",
            )
            .unwrap();
        }
        let store = HistoryStore::open(&path).unwrap();
        store.insert(&entry("merhaba", "merhaba", 1)).unwrap();
        assert_eq!(store.search("merhaba", 10).unwrap().len(), 1);
    }
}
