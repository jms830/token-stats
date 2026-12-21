//! Pi data loader
//!
//! Discovers and parses Pi session JSONL files from
//! `~/.pi/agent/sessions/{project}/{session_id}.jsonl`, plus transcripts that
//! agents write below a session, such as subagent runs in
//! `{project}/{session_id}/.../*.jsonl`. Nested usage is attributed to the
//! top-level session.
//!
//! Only regular files are read: symlinks (to files or directories), FIFOs and
//! devices below the sessions root are skipped, so discovery stays inside it.

use async_trait::async_trait;
use ccstat_core::error::{CcstatError, Result};
use ccstat_core::provider::ProviderDataLoader;
use ccstat_core::types::{ISOTimestamp, ModelName, SessionId, TokenCounts, UsageEntry};
use chrono::DateTime;
use futures::stream::Stream;
use serde::Deserialize;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::{debug, warn};

/// Data loader for Pi usage data.
pub struct DataLoader {
    sessions_dir: PathBuf,
}

#[async_trait]
impl ProviderDataLoader for DataLoader {
    async fn new() -> Result<Self> {
        let base = if let Ok(agent_dir) = std::env::var("PI_AGENT_DIR") {
            PathBuf::from(agent_dir)
        } else {
            dirs::home_dir()
                .ok_or_else(|| CcstatError::Config("Cannot determine home directory".into()))?
                .join(".pi")
                .join("agent")
        };

        let sessions_dir = base.join("sessions");
        if !sessions_dir.exists() {
            debug!(
                "Pi sessions directory not found: {}",
                sessions_dir.display()
            );
        }

        Ok(DataLoader { sessions_dir })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        Box::pin(async_stream::try_stream! {
            if !self.sessions_dir.exists() {
                return;
            }

            let mut jsonl_files = Vec::new();
            // `follow_links(false)`: `file_type()` describes the entry itself, so a
            // symlink is never a regular file and symlinked directories are not entered.
            for entry in walkdir::WalkDir::new(&self.sessions_dir)
                .min_depth(2)
                .follow_links(false)
                .sort_by_file_name()
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path().to_path_buf();
                if path.extension().is_some_and(|ext| ext == "jsonl") {
                    jsonl_files.push(path);
                }
            }

            debug!("Found {} Pi session files", jsonl_files.len());

            // A forked or relocated session copies earlier entries into another file.
            // Files are visited in sorted path order, so the first copy by path wins
            // the session/project attribution; later identical copies are skipped.
            let mut seen = HashSet::new();
            for path in jsonl_files {
                let (project, session_id) = session_location(&self.sessions_dir, &path);

                let entries =
                    parse_session_file(&path, &session_id, project.as_deref(), &mut seen).await;
                match entries {
                    Ok(parsed) => {
                        for entry in parsed {
                            yield entry;
                        }
                    }
                    Err(e) => {
                        warn!("Failed to parse Pi session {}: {}", path.display(), e);
                    }
                }
            }
        })
    }
}

/// Project and session for a file under `sessions_dir`: the first two path
/// components, so a nested agent transcript counts toward its parent session.
fn session_location(sessions_dir: &Path, path: &Path) -> (Option<String>, String) {
    let mut parts = path
        .strip_prefix(sessions_dir)
        .unwrap_or(path)
        .components()
        // Lossy, not filtered: a non-UTF-8 component must keep its position.
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    let project = parts.next();
    let second = parts.next();
    // `.jsonl` names a transcript file, so strip it only when the second
    // component is the file itself, not a directory that holds nested ones.
    let is_file = parts.next().is_none();
    let session_id = second
        .map(|s| match s.strip_suffix(".jsonl") {
            Some(stem) if is_file => stem.to_string(),
            _ => s,
        })
        .unwrap_or_else(|| "unknown".to_string());
    (project, session_id)
}

// ---------------------------------------------------------------------------
// Entry schema
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PiEntry {
    /// Entry id, unique within a session; copies keep it along with the timestamp.
    #[serde(default, deserialize_with = "lenient_id")]
    id: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    message: Option<PiMessage>,
}

/// Accept a string or numeric id; anything else is treated as no id rather
/// than failing the whole entry.
fn lenient_id<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer)? {
        // Tagged by JSON type, so a numeric 42 and a string "42" stay distinct.
        serde_json::Value::String(s) => Some(format!("s:{s}")),
        serde_json::Value::Number(n) => Some(format!("n:{n}")),
        _ => None,
    })
}

#[derive(Deserialize)]
struct PiMessage {
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<PiUsage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PiUsage {
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    cache_read: u64,
    #[serde(default)]
    cache_write: u64,
    #[serde(default)]
    cost: Option<PiCost>,
}

#[derive(Deserialize)]
struct PiCost {
    #[serde(default)]
    total: Option<f64>,
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Identity of a copied entry: a fork or relocation copies the whole entry, so
/// id, timestamp and the full message (content, model and usage, compared with
/// object keys in sorted order) must all match. Distinct entries that merely
/// share an id and timestamp are both counted.
#[derive(Clone, PartialEq, Eq, Hash)]
struct DedupeKey {
    id: String,
    timestamp: String,
    message_hash: u64,
}

/// Hash a JSON value independently of object key order.
fn hash_canonical<H: Hasher>(value: &serde_json::Value, h: &mut H) {
    use serde_json::Value;
    match value {
        Value::Null => 0u8.hash(h),
        Value::Bool(b) => {
            1u8.hash(h);
            b.hash(h);
        }
        Value::Number(n) => {
            2u8.hash(h);
            n.to_string().hash(h);
        }
        Value::String(s) => {
            3u8.hash(h);
            s.hash(h);
        }
        Value::Array(items) => {
            4u8.hash(h);
            items.len().hash(h);
            for item in items {
                hash_canonical(item, h);
            }
        }
        Value::Object(map) => {
            5u8.hash(h);
            map.len().hash(h);
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                key.hash(h);
                hash_canonical(&map[key], h);
            }
        }
    }
}

/// Integer literals in raw JSON text that do not fit `i64`/`u64`. serde_json
/// stores those as a lossy `f64`, so they are hashed verbatim (sorted, so key
/// order still does not matter) alongside the canonical value; content that
/// differs only in such digits stays distinct. Text inside strings is skipped.
fn lossy_integer_tokens(raw: &str) -> Vec<&str> {
    let b = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = i;
                i += 1;
                while i < b.len() && matches!(b[i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    i += 1;
                }
                let token = &raw[start..i];
                let digits = token.strip_prefix('-').unwrap_or(token);
                if !digits.is_empty()
                    && digits.bytes().all(|c| c.is_ascii_digit())
                    && token.parse::<i64>().is_err()
                    && token.parse::<u64>().is_err()
                {
                    out.push(token);
                }
            }
            _ => i += 1,
        }
    }
    out.sort_unstable();
    out
}

/// Content hash of an entry's raw `message` JSON, or `None` when the line has
/// no message or it cannot be represented (the entry is then not deduped).
fn message_hash(line: &str) -> Option<u64> {
    #[derive(Deserialize)]
    struct RawMessage<'a> {
        #[serde(borrow, default)]
        message: Option<&'a serde_json::value::RawValue>,
    }
    let raw = serde_json::from_str::<RawMessage<'_>>(line).ok()?.message?;
    let value: serde_json::Value = serde_json::from_str(raw.get()).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_canonical(&value, &mut h);
    lossy_integer_tokens(raw.get()).hash(&mut h);
    Some(h.finish())
}

/// Parse one session file. `seen` holds keys of entries already counted, so an
/// entry copied into several files is counted once. Keys are committed to
/// `seen` only after the whole file was read, so a file that fails midway
/// leaves no keys behind to suppress healthy copies elsewhere.
async fn parse_session_file(
    path: &PathBuf,
    session_id: &str,
    project: Option<&str>,
    seen: &mut HashSet<DedupeKey>,
) -> Result<Vec<UsageEntry>> {
    let file = tokio::fs::File::open(path).await.map_err(|e| {
        CcstatError::Io(std::io::Error::new(
            e.kind(),
            format!("{}: {}", path.display(), e),
        ))
    })?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut parsed: Vec<UsageEntry> = Vec::new();
    // Keys of entries kept from this file; merged into `seen` after a clean read.
    let mut pending: HashSet<DedupeKey> = HashSet::new();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        let entry: PiEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(_) => continue,
        };

        let Some(message) = &entry.message else {
            continue;
        };

        // Only process assistant messages with usage data
        if message.role.as_deref() != Some("assistant") {
            continue;
        }
        let Some(usage) = &message.usage else {
            continue;
        };

        // Skip zero-token entries
        if usage.input == 0 && usage.output == 0 {
            continue;
        }

        let timestamp = entry
            .timestamp
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| ISOTimestamp::new(dt.to_utc()));

        let Some(timestamp) = timestamp else {
            continue;
        };

        let total_cost = usage.cost.as_ref().and_then(|c| c.total);

        let key = match (&entry.id, &entry.timestamp, message_hash(&line)) {
            (Some(id), Some(ts), Some(message_hash)) => Some(DedupeKey {
                id: id.clone(),
                timestamp: ts.clone(),
                message_hash,
            }),
            _ => None,
        };
        // Already counted from an earlier file or earlier in this one: skip it
        // now rather than buffering it until the end of this file.
        if let Some(k) = key
            && (seen.contains(&k) || !pending.insert(k))
        {
            continue;
        }

        // Add [pi] prefix to model name
        let model_name = message
            .model
            .as_deref()
            .map(|m| format!("[pi] {}", m))
            .unwrap_or_else(|| "[pi] unknown".to_string());

        parsed.push(UsageEntry {
            session_id: SessionId::new(session_id.to_string()),
            timestamp,
            model: ModelName::new(model_name),
            tokens: TokenCounts::new(
                usage.input,
                usage.output,
                usage.cache_write,
                usage.cache_read,
            ),
            total_cost,
            project: project.map(|s| s.to_string()),
            instance_id: None,
        });
    }

    seen.extend(pending);
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn make_pi_entry(
        ts: &str,
        role: &str,
        model: &str,
        input: u64,
        output: u64,
        cache_read: u64,
        cache_write: u64,
        cost: Option<f64>,
    ) -> String {
        let cost_json = match cost {
            Some(c) => format!(r#","cost":{{"total":{}}}"#, c),
            None => String::new(),
        };
        format!(
            r#"{{"timestamp":"{}","message":{{"role":"{}","model":"{}","usage":{{"input":{},"output":{},"cacheRead":{},"cacheWrite":{}{}}}}}}}"#,
            ts, role, model, input, output, cache_read, cache_write, cost_json
        )
    }

    #[tokio::test]
    async fn test_parse_assistant_entry() {
        let dir = TempDir::new().unwrap();
        let sessions_dir = dir.path().join("sessions");
        let project_dir = sessions_dir.join("my-project");
        std::fs::create_dir_all(&project_dir).unwrap();

        let session_file = project_dir.join("sess1.jsonl");
        let mut f = std::fs::File::create(&session_file).unwrap();
        writeln!(
            f,
            "{}",
            make_pi_entry(
                "2025-01-01T10:00:00Z",
                "assistant",
                "claude-opus-4",
                500,
                200,
                50,
                10,
                Some(0.05)
            )
        )
        .unwrap();

        let entries = parse_session_file(
            &session_file,
            "sess1",
            Some("my-project"),
            &mut HashSet::new(),
        )
        .await
        .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].model.as_str(), "[pi] claude-opus-4");
        assert_eq!(entries[0].tokens.input_tokens, 500);
        assert_eq!(entries[0].tokens.output_tokens, 200);
        assert_eq!(entries[0].tokens.cache_read_tokens, 50);
        assert_eq!(entries[0].tokens.cache_creation_tokens, 10);
        assert_eq!(entries[0].total_cost, Some(0.05));
        assert_eq!(entries[0].project.as_deref(), Some("my-project"));
    }

    #[tokio::test]
    async fn test_skip_non_assistant() {
        let dir = TempDir::new().unwrap();
        let sessions_dir = dir.path().join("sessions");
        let project_dir = sessions_dir.join("proj");
        std::fs::create_dir_all(&project_dir).unwrap();

        let session_file = project_dir.join("sess2.jsonl");
        let mut f = std::fs::File::create(&session_file).unwrap();
        // User message should be skipped
        writeln!(
            f,
            "{}",
            make_pi_entry(
                "2025-01-01T10:00:00Z",
                "user",
                "claude-opus-4",
                100,
                50,
                0,
                0,
                None
            )
        )
        .unwrap();
        // Assistant message should be included
        writeln!(
            f,
            "{}",
            make_pi_entry(
                "2025-01-01T10:01:00Z",
                "assistant",
                "claude-opus-4",
                200,
                100,
                0,
                0,
                None
            )
        )
        .unwrap();

        let entries = parse_session_file(&session_file, "sess2", Some("proj"), &mut HashSet::new())
            .await
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tokens.input_tokens, 200);
    }

    #[tokio::test]
    async fn test_model_prefix() {
        let dir = TempDir::new().unwrap();
        let sessions_dir = dir.path().join("sessions");
        let project_dir = sessions_dir.join("proj");
        std::fs::create_dir_all(&project_dir).unwrap();

        let session_file = project_dir.join("sess3.jsonl");
        let mut f = std::fs::File::create(&session_file).unwrap();
        writeln!(
            f,
            "{}",
            make_pi_entry(
                "2025-01-01T10:00:00Z",
                "assistant",
                "claude-sonnet-4",
                100,
                50,
                0,
                0,
                None
            )
        )
        .unwrap();

        let entries = parse_session_file(&session_file, "sess3", Some("proj"), &mut HashSet::new())
            .await
            .unwrap();
        assert_eq!(entries[0].model.as_str(), "[pi] claude-sonnet-4");
    }

    #[tokio::test]
    async fn test_no_dir() {
        let loader = DataLoader {
            sessions_dir: PathBuf::from("/tmp/nonexistent-pi-dir"),
        };
        let entries: Vec<_> = futures::StreamExt::collect::<Vec<_>>(loader.load_entries()).await;
        assert!(entries.is_empty());
    }

    /// One assistant entry with an id, as Pi and its forks write them.
    fn entry_with_id(id: &str, ts: &str, input: u64) -> String {
        format!(
            r#"{{"type":"message","id":"{id}","timestamp":"{ts}","message":{{"role":"assistant","model":"m","usage":{{"input":{input},"output":1}}}}}}"#
        )
    }

    fn write_lines(path: &Path, lines: &[String]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, lines.join("\n")).unwrap();
    }

    async fn load_all(sessions_dir: PathBuf) -> Vec<UsageEntry> {
        let loader = DataLoader { sessions_dir };
        futures::StreamExt::collect::<Vec<_>>(loader.load_entries())
            .await
            .into_iter()
            .map(|e| e.unwrap())
            .collect()
    }

    #[tokio::test]
    async fn test_nested_agent_sessions_count_toward_parent() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let parent = sessions.join("proj").join("2025-01-01_s1.jsonl");
        write_lines(&parent, &[entry_with_id("a1", "2025-01-01T10:00:00Z", 100)]);
        // A subagent transcript one level down, and a deeper run directory.
        write_lines(
            &sessions
                .join("proj")
                .join("2025-01-01_s1")
                .join("Explore.jsonl"),
            &[entry_with_id("b1", "2025-01-01T10:01:00Z", 20)],
        );
        write_lines(
            &sessions
                .join("proj")
                .join("2025-01-01_s1")
                .join("run-uuid")
                .join("run-0")
                .join("session.jsonl"),
            &[entry_with_id("c1", "2025-01-01T10:02:00Z", 3)],
        );

        let entries = load_all(sessions).await;
        let input: u64 = entries.iter().map(|e| e.tokens.input_tokens).sum();
        assert_eq!(input, 123);
        assert!(
            entries
                .iter()
                .all(|e| e.session_id.as_str() == "2025-01-01_s1")
        );
        assert!(entries.iter().all(|e| e.project.as_deref() == Some("proj")));
    }

    #[tokio::test]
    async fn test_entry_copied_into_another_file_counts_once() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let original = entry_with_id("a1", "2025-01-01T10:00:00Z", 100);
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            std::slice::from_ref(&original),
        );
        // A fork keeps the copied entry and adds its own; ids are only unique per session.
        write_lines(
            &sessions.join("proj").join("s2.jsonl"),
            &[original, entry_with_id("a1", "2025-01-02T09:00:00Z", 7)],
        );

        let entries = load_all(sessions).await;
        let input: u64 = entries.iter().map(|e| e.tokens.input_tokens).sum();
        assert_eq!(entries.len(), 2);
        assert_eq!(input, 107);
    }

    #[tokio::test]
    async fn test_failed_file_does_not_suppress_healthy_copy() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let entry = entry_with_id("a1", "2025-01-01T10:00:00Z", 100);
        // Sorted first: the entry, then bytes that are not UTF-8, which fail the read.
        let broken = sessions.join("proj").join("a.jsonl");
        std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
        let mut bytes = format!("{entry}\n").into_bytes();
        bytes.extend_from_slice(b"\xff\xfe\n");
        std::fs::write(&broken, bytes).unwrap();
        write_lines(&sessions.join("proj").join("b.jsonl"), &[entry]);

        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].session_id.as_str(), "b");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_only_regular_files_inside_root_are_read() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[entry_with_id("a1", "2025-01-01T10:00:00Z", 1)],
        );
        // Usage outside the sessions root, reachable only through symlinks.
        let outside = dir.path().join("outside");
        write_lines(
            &outside.join("x.jsonl"),
            &[entry_with_id("o1", "2025-01-01T11:00:00Z", 1000)],
        );
        std::os::unix::fs::symlink(
            outside.join("x.jsonl"),
            sessions.join("proj").join("l.jsonl"),
        )
        .unwrap();
        std::os::unix::fs::symlink(&outside, sessions.join("proj").join("s1")).unwrap();
        // A FIFO would block forever on open.
        let fifo = sessions.join("proj").join("f.jsonl");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(status.success());

        let entries = tokio::time::timeout(std::time::Duration::from_secs(5), load_all(sessions))
            .await
            .expect("loader must not block on a FIFO");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tokens.input_tokens, 1);
    }

    #[tokio::test]
    async fn test_distinct_entries_sharing_id_and_timestamp_both_count() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[entry_with_id("a1", "2025-01-01T10:00:00Z", 100)],
        );
        write_lines(
            &sessions.join("other").join("s9.jsonl"),
            &[entry_with_id("a1", "2025-01-01T10:00:00Z", 5)],
        );

        let entries = load_all(sessions).await;
        let input: u64 = entries.iter().map(|e| e.tokens.input_tokens).sum();
        assert_eq!(entries.len(), 2);
        assert_eq!(input, 105);
    }

    #[tokio::test]
    async fn test_copied_entry_attributed_to_first_path() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let entry = entry_with_id("a1", "2025-01-01T10:00:00Z", 100);
        write_lines(
            &sessions.join("zz-relocated").join("s1.jsonl"),
            std::slice::from_ref(&entry),
        );
        write_lines(&sessions.join("aa-original").join("s1.jsonl"), &[entry]);

        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].project.as_deref(), Some("aa-original"));
    }

    #[tokio::test]
    async fn test_same_usage_different_content_both_count() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let line = |text: &str| {
            format!(
                r#"{{"id":"a1","timestamp":"2025-01-01T10:00:00Z","message":{{"role":"assistant","model":"m","content":"{text}","usage":{{"input":10,"output":1}}}}}}"#
            )
        };
        write_lines(&sessions.join("p1").join("s1.jsonl"), &[line("hello")]);
        write_lines(&sessions.join("p2").join("s2.jsonl"), &[line("goodbye")]);
        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 2);
    }

    #[tokio::test]
    async fn test_reserialized_copy_with_other_key_order_is_deduped() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("aa").join("s1.jsonl"),
            &[r#"{"id":"a1","timestamp":"2025-01-01T10:00:00Z","message":{"role":"assistant","model":"m","usage":{"input":10,"output":1}}}"#.to_string()],
        );
        write_lines(
            &sessions.join("bb").join("s1.jsonl"),
            &[r#"{"timestamp":"2025-01-01T10:00:00Z","message":{"usage":{"output":1,"input":10},"model":"m","role":"assistant"},"id":"a1"}"#.to_string()],
        );
        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].project.as_deref(), Some("aa"));
    }

    #[tokio::test]
    async fn test_content_differing_beyond_f64_precision_both_count() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let line = |n: &str| {
            format!(
                r#"{{"id":"a1","timestamp":"2025-01-01T10:00:00Z","message":{{"role":"assistant","model":"m","seq":{n},"usage":{{"input":10,"output":1}}}}}}"#
            )
        };
        write_lines(
            &sessions.join("p1").join("s1.jsonl"),
            &[line("18446744073709551616")],
        );
        write_lines(
            &sessions.join("p2").join("s2.jsonl"),
            &[line("18446744073709551617")],
        );
        assert_eq!(load_all(sessions).await.len(), 2);

        // Big integers inside strings are not number tokens.
        assert!(lossy_integer_tokens(r#"{"a":"18446744073709551616\" 1"}"#).is_empty());
        assert_eq!(
            lossy_integer_tokens(
                r#"{"b":-99999999999999999999,"a":[18446744073709551616,1,2.5e3]}"#
            ),
            ["-99999999999999999999", "18446744073709551616"]
        );
    }

    #[tokio::test]
    async fn test_unrepresentable_unrelated_field_keeps_entry() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p1").join("s1.jsonl"),
            &[r#"{"id":"a1","timestamp":"2025-01-01T10:00:00Z","metadata":1e400,"message":{"role":"assistant","model":"m","usage":{"input":10,"output":1}}}"#.to_string()],
        );
        assert_eq!(load_all(sessions).await.len(), 1);
    }

    #[tokio::test]
    async fn test_duplicate_within_one_file_counts_once() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let entry = entry_with_id("a1", "2025-01-01T10:00:00Z", 100);
        write_lines(
            &sessions.join("p1").join("s1.jsonl"),
            &[entry.clone(), entry.clone(), entry],
        );
        assert_eq!(load_all(sessions).await.len(), 1);
    }

    #[tokio::test]
    async fn test_numeric_and_string_ids_do_not_collide() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let usage = r#""message":{"role":"assistant","model":"m","usage":{"input":10,"output":1}}"#;
        write_lines(
            &sessions.join("p1").join("s1.jsonl"),
            &[format!(
                r#"{{"id":42,"timestamp":"2025-01-01T10:00:00Z",{usage}}}"#
            )],
        );
        write_lines(
            &sessions.join("p2").join("s2.jsonl"),
            &[format!(
                r#"{{"id":"42","timestamp":"2025-01-01T10:00:00Z",{usage}}}"#
            )],
        );
        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_session_suffix_stripped_only_from_file_component() {
        let root = Path::new("/sessions");
        let (_, file) = session_location(root, &root.join("proj").join("sample.jsonl"));
        assert_eq!(file, "sample");
        let (_, nested) = session_location(
            root,
            &root.join("proj").join("sample.jsonl").join("agent.jsonl"),
        );
        assert_eq!(nested, "sample.jsonl");
    }

    #[cfg(unix)]
    #[test]
    fn test_session_location_keeps_positions_for_non_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let root = Path::new("/sessions");
        let path = root
            .join(std::ffi::OsStr::from_bytes(b"pro\xffj"))
            .join("s1.jsonl");
        let (project, session) = session_location(root, &path);
        assert_eq!(project.as_deref(), Some("pro\u{fffd}j"));
        assert_eq!(session, "s1");
    }

    #[tokio::test]
    async fn test_numeric_or_odd_id_does_not_drop_entry() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let usage = r#""message":{"role":"assistant","model":"m","usage":{"input":10,"output":1}}"#;
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[
                format!(r#"{{"id":42,"timestamp":"2025-01-01T10:00:00Z",{usage}}}"#),
                format!(r#"{{"id":{{"x":1}},"timestamp":"2025-01-01T10:01:00Z",{usage}}}"#),
            ],
        );
        // A copy of the numeric-id entry is still recognised as a duplicate.
        write_lines(
            &sessions.join("proj").join("s2.jsonl"),
            &[format!(
                r#"{{"id":42,"timestamp":"2025-01-01T10:00:00Z",{usage}}}"#
            )],
        );

        let entries = load_all(sessions).await;
        assert_eq!(entries.len(), 2);
    }
}
