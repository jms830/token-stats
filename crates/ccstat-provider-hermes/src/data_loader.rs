//! Hermes Agent data loader
//!
//! Reads usage from Hermes' SQLite state databases: `<home>/state.db` plus one
//! `<home>/profiles/<name>/state.db` per profile, where `<home>` is
//! `$HERMES_HOME`, else Hermes' platform default: `~/.hermes` on macOS and
//! Linux, `%LOCALAPPDATA%\hermes` on Windows (or the legacy
//! `%USERPROFILE%\.hermes` when only that one exists). Hermes'
//! `HERMES_DATA_DIR_SUFFIX` is appended to the default, as Hermes does.
//!
//! The finest grain Hermes records is `session_model_usage`: one row per
//! session, model, billing route and task, holding cumulative token counts and
//! a `first_seen` timestamp. Each row is attributed to the day it was first
//! seen; Hermes does not keep per-call timestamps. Main-loop calls (no task,
//! or one of [`SESSION_TASKS`]) add to both that table and the session's own
//! `sessions` totals, while auxiliary calls (title generation, compression,
//! vision, ...) are only in `session_model_usage`. So every row is counted,
//! plus whatever a session's totals hold beyond the sum of its main-loop rows
//! (usage recorded before Hermes kept per-model rows), per column, on the
//! session's start day.
//!
//! A positive recorded cost always counts: the actual cost, else the estimate
//! (an `included` call can still carry paid mixture-of-agents advisor spend).
//! Without one, a per-model row Hermes marks `included` (a subscription) is a
//! known zero. Neither the session's `cost_status` (its latest call's) nor its
//! billing route (filled by whichever call first set one) describes the usage
//! left over beyond its per-model rows, so the residual keeps a positive
//! recorded cost and otherwise leaves the cost for ccstat to price.
//!
//! Databases are opened read-only and never written to, and each is read in a
//! single snapshot. A missing home, a missing database or a database without
//! the expected tables yields no entries and no output.

use async_trait::async_trait;
use ccstat_core::error::Result;
use ccstat_core::provider::ProviderDataLoader;
use ccstat_core::types::{ISOTimestamp, ModelName, SessionId, TokenCounts, UsageEntry};
use chrono::DateTime;
use futures::stream::Stream;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;
use tracing::{debug, warn};

const DB_FILE: &str = "state.db";

/// Counter and cost columns, read from both tables; a missing one reads as 0.
const COUNTERS: [&str; 7] = [
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_write_tokens",
    "reasoning_tokens",
    "estimated_cost_usd",
    "actual_cost_usd",
];

/// Non-empty `session_model_usage.task` values whose calls Hermes also adds to
/// the session's own totals (voice turns and mixture-of-agents calls run in the
/// main loop). Every other task is auxiliary and kept off the session totals.
const SESSION_TASKS: [&str; 3] = ["voice_chat", "moa_reference", "moa_aggregator"];

/// Data loader for Hermes Agent usage data.
pub struct DataLoader {
    databases: Vec<PathBuf>,
}

impl DataLoader {
    /// Create a loader for the databases found under `home`.
    pub fn from_home(home: &Path) -> Self {
        let databases = discover_databases(home);
        debug!("Found {} Hermes databases", databases.len());
        DataLoader { databases }
    }
}

#[async_trait]
impl ProviderDataLoader for DataLoader {
    async fn new() -> Result<Self> {
        Ok(match hermes_home() {
            Some(home) => Self::from_home(&home),
            None => DataLoader {
                databases: Vec::new(),
            },
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        Box::pin(async_stream::try_stream! {
            // Session ids seen in earlier databases; a session that shows up in
            // more than one database is counted once, from the first.
            let mut seen: HashSet<String> = HashSet::new();

            for db in &self.databases {
                let path = db.clone();
                let rows = match tokio::task::spawn_blocking(move || read_database(&path)).await {
                    Ok(Ok(rows)) => rows,
                    Ok(Err(e)) => {
                        warn!("Failed to read Hermes database {}: {}", db.display(), e);
                        continue;
                    }
                    Err(e) => {
                        warn!("Failed to read Hermes database {}: {}", db.display(), e);
                        continue;
                    }
                };

                let mut ids = HashSet::new();
                for (session_id, entry) in rows {
                    if seen.contains(&session_id) {
                        continue;
                    }
                    ids.insert(session_id);
                    yield entry;
                }
                seen.extend(ids);
            }
        })
    }
}

/// Whether any Hermes database exists. Cheap; lets callers skip the provider
/// entirely when Hermes is not installed.
pub fn has_data() -> bool {
    hermes_home().is_some_and(|home| !discover_databases(&home).is_empty())
}

fn hermes_home() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    // Hermes' own user home: `%USERPROFILE%` on Windows, `$HOME` elsewhere.
    let user_home = if cfg!(windows) {
        var("USERPROFILE").map(PathBuf::from)
    } else {
        None
    }
    .or_else(dirs::home_dir);
    if let Some(home) = var("HERMES_HOME") {
        return Some(expand_home(
            &home,
            user_home.as_deref(),
            cfg!(windows),
            |name| std::env::var(name).ok(),
        ));
    }
    let suffix = std::env::var("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
    if cfg!(windows) {
        let local = var("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| user_home.as_ref().map(|h| h.join("AppData").join("Local")))?;
        let current = local.join(format!("hermes{suffix}"));
        // Older Windows builds kept their data in `%USERPROFILE%\.hermes`.
        let legacy = user_home.map(|h| h.join(format!(".hermes{suffix}")));
        return Some(match legacy {
            Some(legacy) if !current.exists() && legacy.exists() => legacy,
            _ => current,
        });
    }
    user_home.map(|h| h.join(format!(".hermes{suffix}")))
}

/// Expands `HERMES_HOME` as Hermes does with Python's `expandvars` then
/// `expanduser`, following the rules of the platform (`windows`). Undefined
/// variables are left as written. `~user` forms other than the current user's
/// `~` are left literal, as no account database is consulted.
fn expand_home(
    raw: &str,
    user_home: Option<&Path>,
    windows: bool,
    lookup: impl Fn(&str) -> Option<String>,
) -> PathBuf {
    let out = if windows {
        expand_vars_nt(raw, &lookup)
    } else {
        expand_vars_posix(raw, &lookup)
    };
    let separators: &[char] = if windows { &['/', '\\'] } else { &['/'] };
    match (out.strip_prefix('~'), user_home) {
        (Some(tail), Some(home)) if tail.is_empty() || tail.starts_with(separators) => {
            home.join(tail.trim_start_matches(separators))
        }
        _ => PathBuf::from(out),
    }
}

/// `posixpath.expandvars`: `$name` (ASCII word characters) and `${name}`;
/// an unclosed `${` leaves the rest literal.
fn expand_vars_posix(raw: &str, lookup: &impl Fn(&str) -> Option<String>) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let (name, len) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                None => ("", after.len()),
            }
        } else {
            let end = after.find(|c: char| !is_word(c)).unwrap_or(after.len());
            (&after[..end], end)
        };
        match (len > 0 && !name.is_empty())
            .then(|| lookup(name))
            .flatten()
        {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[i..i + 1 + len]),
        }
        rest = &after[len..];
    }
    out.push_str(rest);
    out
}

/// `ntpath.expandvars`: `%name%`, `$name`, `${name}`, `%%` and `$$` escapes,
/// and no expansion inside single quotes.
fn expand_vars_nt(raw: &str, lookup: &impl Fn(&str) -> Option<String>) -> String {
    let is_var = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut out = String::new();
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        match c {
            '\'' => match after.find('\'') {
                Some(end) => {
                    out.push_str(&rest[..end + 2]);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push_str(rest);
                    rest = "";
                }
            },
            '%' if after.starts_with('%') => {
                out.push('%');
                rest = &after[1..];
            }
            '%' => match after.find('%') {
                Some(end) => {
                    match lookup(&after[..end]) {
                        Some(value) => out.push_str(&value),
                        None => out.push_str(&rest[..end + 2]),
                    }
                    rest = &after[end + 1..];
                }
                None => {
                    out.push_str(rest);
                    rest = "";
                }
            },
            '$' if after.starts_with('$') => {
                out.push('$');
                rest = &after[1..];
            }
            '$' if after.starts_with('{') => match after[1..].find('}') {
                Some(end) => {
                    match lookup(&after[1..end + 1]) {
                        Some(value) => out.push_str(&value),
                        None => out.push_str(&rest[..end + 3]),
                    }
                    rest = &after[end + 2..];
                }
                None => {
                    out.push_str(rest);
                    rest = "";
                }
            },
            '$' => {
                let end = after.find(|c: char| !is_var(c)).unwrap_or(after.len());
                let name = &after[..end];
                match lookup(name) {
                    Some(value) if !name.is_empty() => out.push_str(&value),
                    _ => out.push_str(&rest[..end + 1]),
                }
                rest = &after[end..];
            }
            _ => {
                out.push(c);
                rest = after;
            }
        }
    }
    out
}

/// Root database first, then profile databases in name order.
fn discover_databases(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();

    let root = home.join(DB_FILE);
    if root.is_file() {
        found.push(root);
    }

    if let Ok(read_dir) = std::fs::read_dir(home.join("profiles")) {
        let mut profiles: Vec<PathBuf> = read_dir
            .filter_map(|e| e.ok())
            .map(|e| e.path().join(DB_FILE))
            .filter(|p| p.is_file())
            .collect();
        profiles.sort();
        found.extend(profiles);
    }

    // Symlinked profiles may point at a database already listed.
    let mut canonical = HashSet::new();
    found.retain(|p| canonical.insert(p.canonicalize().unwrap_or_else(|_| p.clone())));
    found
}

/// `profiles/<name>/state.db` belongs to `<name>`; any other database is the
/// default profile.
fn profile_name(db: &Path) -> String {
    let dir = db.parent();
    let name = dir.and_then(Path::file_name);
    let parent = dir.and_then(Path::parent).and_then(Path::file_name);
    match (name, parent) {
        (Some(name), Some(parent)) if parent == "profiles" => name.to_string_lossy().into_owned(),
        _ => "default".to_string(),
    }
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
    names.collect()
}

/// `COALESCE(<alias>.<name>, 0)` if the column exists, else `0`.
fn column_or_zero(cols: &HashSet<String>, alias: &str, name: &str) -> String {
    if cols.contains(name) {
        format!("COALESCE({alias}.{name}, 0)")
    } else {
        "0".to_string()
    }
}

fn read_database(path: &Path) -> rusqlite::Result<Vec<(String, UsageEntry)>> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    // Hermes may be writing (WAL); wait briefly instead of failing.
    conn.busy_timeout(Duration::from_secs(2))?;
    // One read transaction: both queries see the same snapshot, so a write
    // between them cannot move usage from one query to the other.
    let tx = conn.unchecked_transaction()?;

    let sessions = columns(&tx, "sessions")?;
    if !sessions.contains("id") || !sessions.contains("started_at") {
        return Ok(Vec::new());
    }
    let usage = columns(&tx, "session_model_usage")?;
    // Only the row's identity is required; counters missing from an older
    // schema read as 0 instead of hiding the whole table.
    let has_usage = usage.contains("session_id") && usage.contains("model");

    let cwd = if sessions.contains("cwd") {
        "s.cwd"
    } else {
        "NULL"
    };
    // Column 11 is 'included' when the row's usage is known to be free.
    let usage_status = if usage.contains("cost_status") {
        "u.cost_status"
    } else {
        "NULL"
    };
    let profile = profile_name(path);
    let mut out = Vec::new();

    if has_usage {
        let counters: Vec<String> = COUNTERS
            .iter()
            .map(|c| column_or_zero(&usage, "u", c))
            .collect();
        let first_seen = if usage.contains("first_seen") {
            "COALESCE(u.first_seen, s.started_at)"
        } else {
            "s.started_at"
        };
        let sql = format!(
            "SELECT u.session_id, u.model, {counters}, {first_seen}, {cwd}, {status} \
             FROM session_model_usage u JOIN sessions s ON s.id = u.session_id",
            counters = counters.join(", "),
            status = usage_status,
        );
        collect_rows(&tx, &sql, &profile, &mut out)?;
    }

    // What each session's own totals hold beyond its main-loop rows, per
    // column. Auxiliary rows are not part of those totals, so they are not
    // subtracted.
    let join = if has_usage {
        let sums: Vec<String> = COUNTERS
            .iter()
            .map(|c| format!("SUM({}) AS {c}", column_or_zero(&usage, "m", c)))
            .collect();
        let main_loop = if usage.contains("task") {
            let tasks: Vec<String> = SESSION_TASKS.iter().map(|t| format!("'{t}'")).collect();
            format!("WHERE COALESCE(m.task, '') IN ('', {})", tasks.join(", "))
        } else {
            String::new()
        };
        format!(
            "LEFT JOIN (SELECT m.session_id, {sums} FROM session_model_usage m {main_loop} \
              GROUP BY m.session_id) a ON a.session_id = s.id",
            sums = sums.join(", "),
        )
    } else {
        String::new()
    };
    let agg = has_usage;
    let residual = |name: &str| {
        let own = column_or_zero(&sessions, "s", name);
        if agg {
            format!("MAX({own} - COALESCE(a.{name}, 0), 0)")
        } else {
            own
        }
    };
    let sql = format!(
        "SELECT s.id, {model}, {input}, {output}, {cache_read}, {cache_write}, {reasoning}, \
            {estimated}, {actual}, s.started_at, {cwd}, {status} \
         FROM sessions s {join}",
        model = if sessions.contains("model") {
            "s.model"
        } else {
            "NULL"
        },
        input = residual("input_tokens"),
        output = residual("output_tokens"),
        cache_read = residual("cache_read_tokens"),
        cache_write = residual("cache_write_tokens"),
        reasoning = residual("reasoning_tokens"),
        estimated = residual("estimated_cost_usd"),
        actual = residual("actual_cost_usd"),
        // No status describes the residual's own usage.
        status = "NULL",
    );
    collect_rows(&tx, &sql, &profile, &mut out)?;

    Ok(out)
}

fn collect_rows(
    conn: &Connection,
    sql: &str,
    profile: &str,
    out: &mut Vec<(String, UsageEntry)>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| map_row(row, profile))?;
    for row in rows {
        if let Some(item) = row? {
            out.push(item);
        }
    }
    Ok(())
}

/// Columns: id, model, input, output, cache read, cache write, reasoning,
/// estimated cost, actual cost, timestamp (unix seconds), cwd, cost status.
fn map_row(
    row: &rusqlite::Row<'_>,
    profile: &str,
) -> rusqlite::Result<Option<(String, UsageEntry)>> {
    let session_id: String = row.get(0)?;
    let model: Option<String> = row.get(1)?;
    let tokens = |i: usize| row.get::<_, i64>(i).map(|v| v.max(0) as u64);
    let tokens =
        TokenCounts::with_reasoning(tokens(2)?, tokens(3)?, tokens(5)?, tokens(4)?, tokens(6)?);

    // Below this, a cost is rounding left over from subtracting sums.
    const MIN_COST: f64 = 1e-9;
    let estimated: f64 = row.get(7)?;
    let actual: f64 = row.get(8)?;
    let status: Option<String> = row.get(11)?;
    let included = status.as_deref() == Some("included");
    let total_cost = [actual, estimated]
        .into_iter()
        .find(|c| *c > MIN_COST)
        .or(included.then_some(0.0));
    // A row with neither tokens nor a cost (e.g. a session fully covered by its
    // per-model rows) adds nothing.
    if tokens.total() == 0
        && tokens.reasoning_tokens == 0
        && total_cost.is_none_or(|c| c <= MIN_COST)
    {
        return Ok(None);
    }

    let secs: Option<f64> = row.get(9)?;
    let Some(secs) = secs.filter(|s| s.is_finite() && *s > 0.0) else {
        return Ok(None);
    };
    let Some(timestamp) =
        DateTime::from_timestamp(secs.floor() as i64, (secs.fract() * 1e9) as u32)
    else {
        return Ok(None);
    };

    let cwd: Option<String> = row.get(10)?;
    let project = cwd
        .as_deref()
        .and_then(|c| Path::new(c).file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string);

    let model = model
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let entry = UsageEntry {
        session_id: SessionId::new(session_id.clone()),
        timestamp: ISOTimestamp::new(timestamp),
        model: ModelName::new(format!("[hermes] {model}")),
        tokens,
        total_cost,
        project,
        instance_id: Some(profile.to_string()),
    };
    Ok(Some((session_id, entry)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use tempfile::TempDir;

    // Subset of Hermes' schema: the columns the loader reads.
    const SCHEMA: &str = "
        CREATE TABLE sessions (
            id TEXT PRIMARY KEY, source TEXT NOT NULL, model TEXT,
            parent_session_id TEXT, started_at REAL NOT NULL,
            input_tokens INTEGER DEFAULT 0, output_tokens INTEGER DEFAULT 0,
            cache_read_tokens INTEGER DEFAULT 0, cache_write_tokens INTEGER DEFAULT 0,
            reasoning_tokens INTEGER DEFAULT 0, cwd TEXT, billing_mode TEXT,
            estimated_cost_usd REAL, actual_cost_usd REAL, cost_status TEXT
        );
        CREATE TABLE session_model_usage (
            session_id TEXT NOT NULL REFERENCES sessions(id),
            model TEXT NOT NULL, task TEXT NOT NULL DEFAULT '',
            input_tokens INTEGER NOT NULL DEFAULT 0, output_tokens INTEGER NOT NULL DEFAULT 0,
            cache_read_tokens INTEGER NOT NULL DEFAULT 0, cache_write_tokens INTEGER NOT NULL DEFAULT 0,
            reasoning_tokens INTEGER NOT NULL DEFAULT 0,
            estimated_cost_usd REAL NOT NULL DEFAULT 0, actual_cost_usd REAL NOT NULL DEFAULT 0,
            cost_status TEXT, first_seen REAL, last_seen REAL,
            PRIMARY KEY (session_id, model, task)
        );";

    // 2026-01-15 12:00:00 UTC
    const T0: f64 = 1_768_478_400.0;

    fn create_db(path: &Path) -> Connection {
        create_db_with(path, SCHEMA)
    }

    fn create_db_with(path: &Path, schema: &str) -> Connection {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(schema).unwrap();
        conn
    }

    fn totals(entries: &[UsageEntry]) -> (u64, u64) {
        (
            entries.iter().map(|e| e.tokens.input_tokens).sum(),
            entries.iter().map(|e| e.tokens.output_tokens).sum(),
        )
    }

    fn add_session(
        conn: &Connection,
        id: &str,
        parent: Option<&str>,
        tokens: (i64, i64),
        cwd: &str,
    ) {
        conn.execute(
            "INSERT INTO sessions (id, source, model, parent_session_id, started_at, input_tokens, output_tokens, cwd)
             VALUES (?1, 'cli', 'm', ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![id, parent, T0, tokens.0, tokens.1, cwd],
        )
        .unwrap();
    }

    fn add_usage(
        conn: &Connection,
        id: &str,
        model: &str,
        task: &str,
        tokens: (i64, i64),
        actual: f64,
    ) {
        conn.execute(
            "INSERT INTO session_model_usage
               (session_id, model, task, input_tokens, output_tokens, reasoning_tokens, actual_cost_usd, first_seen, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, 3, ?6, ?7, ?7)",
            rusqlite::params![id, model, task, tokens.0, tokens.1, actual, T0 + 60.0],
        )
        .unwrap();
    }

    async fn load(home: &Path) -> Vec<UsageEntry> {
        DataLoader::from_home(home)
            .load_entries()
            .map(|e| e.unwrap())
            .collect()
            .await
    }

    #[tokio::test]
    async fn reads_root_and_profile_databases() {
        let home = TempDir::new().unwrap();
        let root = create_db(&home.path().join("state.db"));
        add_session(&root, "s1", None, (10, 1), "/work/alpha");
        add_usage(&root, "s1", "gpt-x", "", (100, 20), 0.5);
        add_usage(&root, "s1", "gpt-x", "title_generation", (7, 2), 0.0);
        let dev = create_db(&home.path().join("profiles/dev/state.db"));
        add_session(&dev, "s2", None, (0, 0), "/work/beta");
        add_usage(&dev, "s2", "claude-y", "", (300, 40), 0.0);

        let mut entries = load(home.path()).await;
        entries.sort_by_key(|e| e.tokens.input_tokens);

        let inputs: Vec<u64> = entries.iter().map(|e| e.tokens.input_tokens).collect();
        assert_eq!(inputs, [7, 100, 300]);
        let last = &entries[2];
        assert_eq!(last.model.as_str(), "[hermes] claude-y");
        assert_eq!(last.instance_id.as_deref(), Some("dev"));
        assert_eq!(last.project.as_deref(), Some("beta"));
        assert_eq!(last.tokens.output_tokens, 40);
        assert_eq!(last.tokens.reasoning_tokens, 3);
        assert_eq!(last.total_cost, None);
        let first = &entries[1];
        assert_eq!(first.instance_id.as_deref(), Some("default"));
        assert_eq!(first.total_cost, Some(0.5));
        assert_eq!(first.timestamp.inner().timestamp(), T0 as i64 + 60);
    }

    #[tokio::test]
    async fn parent_and_child_sessions_are_counted_once() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        add_session(&conn, "parent", None, (1000, 100), "/w");
        add_session(&conn, "child", Some("parent"), (50, 5), "/w");
        add_usage(&conn, "parent", "m", "", (1200, 120), 0.0);
        add_usage(&conn, "child", "m", "", (50, 5), 0.0);
        // No usage rows (older Hermes): falls back to the session's own totals.
        add_session(&conn, "legacy", None, (9, 1), "/w");

        let entries = load(home.path()).await;
        let input: u64 = entries.iter().map(|e| e.tokens.input_tokens).sum();
        let output: u64 = entries.iter().map(|e| e.tokens.output_tokens).sum();
        // The parent's `sessions` totals (1000/100) are superseded by its usage
        // rows and must not be added on top of them.
        assert_eq!((input, output), (1200 + 50 + 9, 120 + 5 + 1));
        assert_eq!(entries.len(), 3);
    }

    #[tokio::test]
    async fn session_present_in_two_databases_is_counted_once() {
        let home = TempDir::new().unwrap();
        for path in ["state.db", "profiles/dev/state.db"] {
            let conn = create_db(&home.path().join(path));
            add_session(&conn, "shared", None, (0, 0), "/w");
            add_usage(&conn, "shared", "m", "", (100, 10), 0.0);
        }
        let entries = load(home.path()).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].instance_id.as_deref(), Some("default"));
    }

    #[tokio::test]
    async fn missing_or_empty_home_is_silently_empty() {
        let home = TempDir::new().unwrap();
        assert!(load(&home.path().join("does-not-exist")).await.is_empty());
        assert!(load(home.path()).await.is_empty());
        std::fs::create_dir_all(home.path().join("profiles/empty")).unwrap();
        assert!(load(home.path()).await.is_empty());
    }

    #[tokio::test]
    async fn unreadable_database_is_skipped_without_error() {
        let home = TempDir::new().unwrap();
        std::fs::write(home.path().join("state.db"), b"not a database").unwrap();
        let conn = create_db(&home.path().join("profiles/ok/state.db"));
        add_session(&conn, "s", None, (0, 0), "/w");
        add_usage(&conn, "s", "m", "", (5, 1), 0.0);
        assert_eq!(load(home.path()).await.len(), 1);
    }

    #[tokio::test]
    async fn reads_wal_database_while_writer_is_open() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        add_session(&conn, "s", None, (0, 0), "/w");
        add_usage(&conn, "s", "m", "", (5, 1), 0.0);
        // `conn` stays open, so the rows are still only in the WAL file.
        assert_eq!(load(home.path()).await.len(), 1);
        drop(conn);
    }

    #[tokio::test]
    async fn session_totals_beyond_usage_rows_are_kept() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        // Usage recorded before Hermes kept per-model rows stays in the session totals.
        add_session(&conn, "s", None, (500, 50), "/w");
        add_usage(&conn, "s", "m", "", (200, 20), 0.0);
        let entries = load(home.path()).await;
        assert_eq!(totals(&entries), (500, 50));
        assert_eq!(entries.len(), 2);
        let residual = entries
            .iter()
            .find(|e| e.tokens.input_tokens == 300)
            .unwrap();
        assert_eq!(residual.timestamp.inner().timestamp(), T0 as i64);
        // Auxiliary rows are not in the session totals: they add on top and
        // leave the residual alone.
        add_usage(&conn, "s", "m", "title_generation", (400, 40), 0.0);
        let entries = load(home.path()).await;
        assert_eq!(totals(&entries), (900, 90));
        let residual = entries
            .iter()
            .find(|e| e.tokens.input_tokens == 300)
            .unwrap();
        assert_eq!(residual.timestamp.inner().timestamp(), T0 as i64);
        // Voice turns run in the main loop and are part of the session totals.
        add_usage(&conn, "s", "m", "voice_chat", (100, 10), 0.0);
        assert_eq!(totals(&load(home.path()).await), (900, 90));
    }

    #[tokio::test]
    async fn positive_residual_cost_survives_a_latest_included_status() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        add_session(&conn, "s", None, (100, 10), "/w");
        // $1 accrued before per-model rows; the latest call was included.
        conn.execute(
            "UPDATE sessions SET actual_cost_usd = 1.0, cost_status = 'included'",
            [],
        )
        .unwrap();
        add_usage(&conn, "s", "m", "", (40, 4), 0.0);
        conn.execute(
            "UPDATE session_model_usage SET cost_status = 'included'",
            [],
        )
        .unwrap();
        let entries = load(home.path()).await;
        let costs: Vec<Option<f64>> = {
            let mut e: Vec<_> = entries
                .iter()
                .map(|e| (e.tokens.input_tokens, e.total_cost))
                .collect();
            e.sort_by_key(|(i, _)| *i);
            e.into_iter().map(|(_, c)| c).collect()
        };
        assert_eq!(costs, [Some(0.0), Some(1.0)]);
        // With no cost left over, the latest call's status says nothing about
        // the earlier usage: its cost stays unknown, for ccstat to price.
        conn.execute("UPDATE sessions SET actual_cost_usd = 0", [])
            .unwrap();
        let residual = |entries: Vec<UsageEntry>| {
            entries
                .into_iter()
                .find(|e| e.tokens.input_tokens == 60)
                .unwrap()
                .total_cost
        };
        assert_eq!(residual(load(home.path()).await), None);
        // Nor does the route a later call stored.
        conn.execute(
            "UPDATE sessions SET billing_mode = 'subscription_included'",
            [],
        )
        .unwrap();
        assert_eq!(residual(load(home.path()).await), None);
    }

    #[tokio::test]
    async fn reasoning_only_residual_is_kept() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        add_session(&conn, "s", None, (100, 10), "/w");
        // add_usage records 3 reasoning tokens; the session holds 23.
        conn.execute("UPDATE sessions SET reasoning_tokens = 23", [])
            .unwrap();
        add_usage(&conn, "s", "m", "", (100, 10), 0.0);
        let entries = load(home.path()).await;
        let reasoning: u64 = entries.iter().map(|e| e.tokens.reasoning_tokens).sum();
        assert_eq!(reasoning, 23);
        assert_eq!(entries.len(), 2);
    }

    #[tokio::test]
    async fn usage_table_missing_a_counter_still_loads() {
        let home = TempDir::new().unwrap();
        let partial = SCHEMA
            .replace(
                "reasoning_tokens INTEGER NOT NULL DEFAULT 0,\n            estimated_cost_usd REAL NOT NULL",
                "estimated_cost_usd REAL NOT NULL",
            )
            .replace("cost_status TEXT, first_seen REAL, last_seen REAL,", "");
        let conn = create_db_with(&home.path().join("state.db"), &partial);
        let usage = columns(&conn, "session_model_usage").unwrap();
        assert!(!usage.contains("reasoning_tokens") && !usage.contains("first_seen"));
        add_session(&conn, "s", None, (0, 0), "/w");
        conn.execute(
            "INSERT INTO session_model_usage (session_id, model, task, input_tokens, output_tokens)
             VALUES ('s', 'm', 'vision', 70, 7)",
            [],
        )
        .unwrap();
        let entries = load(home.path()).await;
        assert_eq!(totals(&entries), (70, 7));
        // Without `first_seen`, a row falls on the session's start.
        assert_eq!(entries[0].timestamp.inner().timestamp(), T0 as i64);
    }

    #[test]
    fn hermes_home_expands_like_hermes() {
        let home = Path::new("/u/me");
        let env = |name: &str| {
            matches!(name, "WORK" | "WORK-DIR" | "W" | "W\u{e9}").then(|| "/data".to_string())
        };
        let posix = |raw: &str| expand_home(raw, Some(home), false, env);
        assert_eq!(posix("~/hermes-work"), home.join("hermes-work"));
        assert_eq!(posix("~"), home.to_path_buf());
        assert_eq!(posix("$WORK/h"), PathBuf::from("/data/h"));
        assert_eq!(posix("${WORK}/h"), PathBuf::from("/data/h"));
        // Unbraced names are ASCII, as in Python; braced ones take any text.
        assert_eq!(posix("$W\u{e9}/h"), PathBuf::from("/data\u{e9}/h"));
        assert_eq!(posix("${W\u{e9}}/h"), PathBuf::from("/data/h"));
        assert_eq!(posix("${missing/$WORK"), PathBuf::from("${missing/$WORK"));
        assert_eq!(posix("$NOPE/h$"), PathBuf::from("$NOPE/h$"));
        assert_eq!(posix("${}/${WORK"), PathBuf::from("${}/${WORK"));
        assert_eq!(posix("%WORK%/h"), PathBuf::from("%WORK%/h"));
        assert_eq!(posix("~other/h"), PathBuf::from("~other/h"));
        assert_eq!(posix("~\\h"), PathBuf::from("~\\h"));
        assert_eq!(expand_home("~/h", None, false, env), PathBuf::from("~/h"));

        let nt = |raw: &str| expand_home(raw, Some(home), true, env);
        assert_eq!(nt("%WORK%/h"), PathBuf::from("/data/h"));
        assert_eq!(nt("%WORK-DIR%/h"), PathBuf::from("/data/h"));
        assert_eq!(nt("$WORK-DIR/h"), PathBuf::from("/data/h"));
        assert_eq!(nt("%NOPE%/h"), PathBuf::from("%NOPE%/h"));
        // An unmatched `%` keeps the rest literal.
        assert_eq!(nt("%$WORK"), PathBuf::from("%$WORK"));
        assert_eq!(nt("100%%/$$WORK"), PathBuf::from("100%/$WORK"));
        assert_eq!(nt("'$WORK'/${WORK}"), PathBuf::from("'$WORK'//data"));
        assert_eq!(nt("${WORK"), PathBuf::from("${WORK"));
        assert_eq!(nt("~\\h"), home.join("h"));
    }

    #[tokio::test]
    async fn included_cost_is_a_known_zero() {
        let home = TempDir::new().unwrap();
        let conn = create_db(&home.path().join("state.db"));
        add_session(&conn, "s", None, (0, 0), "/w");
        add_usage(&conn, "s", "m", "", (100, 10), 0.0);
        conn.execute(
            "UPDATE session_model_usage SET cost_status = 'included', estimated_cost_usd = 1.5",
            [],
        )
        .unwrap();
        // Paid advisor spend on an included call still counts.
        let entries = load(home.path()).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].total_cost, Some(1.5));

        conn.execute("UPDATE session_model_usage SET estimated_cost_usd = 0", [])
            .unwrap();
        assert_eq!(load(home.path()).await[0].total_cost, Some(0.0));

        conn.execute(
            "UPDATE session_model_usage SET cost_status = 'estimated'",
            [],
        )
        .unwrap();
        assert_eq!(load(home.path()).await[0].total_cost, None);
    }

    #[tokio::test]
    async fn schema_without_cost_status_still_loads() {
        let home = TempDir::new().unwrap();
        let legacy = SCHEMA
            .replace(", cost_status TEXT", "")
            .replace("cost_status TEXT, ", "");
        assert!(!legacy.contains("cost_status"));
        let conn = create_db_with(&home.path().join("state.db"), &legacy);
        add_session(&conn, "s", None, (0, 0), "/w");
        add_usage(&conn, "s", "m", "", (100, 10), 0.25);
        let entries = load(home.path()).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].total_cost, Some(0.25));
    }

    #[test]
    fn profile_name_comes_from_the_profiles_directory() {
        assert_eq!(profile_name(Path::new("/h/.hermes/state.db")), "default");
        assert_eq!(
            profile_name(Path::new("/h/.hermes/profiles/keen/state.db")),
            "keen"
        );
    }
}
