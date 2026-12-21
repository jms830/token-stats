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
//!
//! oh-my-pi (a Pi fork) writes the same format under `~/.omp/agent/sessions`;
//! [`OmpDataLoader`] reuses the same parsing with an `[omp]` model prefix.
//! OMP also journals auxiliary model calls (title generation, compaction, ...)
//! as top-level `model_usage` entries, which are counted too. OMP routes one
//! model through several providers, so its model names keep the provider
//! (`[omp] github-copilot/gpt-4o`) for provider-specific pricing.

use async_trait::async_trait;
use ccstat_core::error::{CcstatError, Result};
use ccstat_core::provider::ProviderDataLoader;
use ccstat_core::types::{ISOTimestamp, ModelName, SessionId, TokenCounts, UsageEntry};
use chrono::DateTime;
use futures::stream::Stream;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::{debug, warn};

/// Sessions directory: `$env_var/sessions`, else `~/{home_subdir}/agent/sessions`.
fn sessions_dir_for(env_var: &str, home_subdir: &str, label: &str) -> Result<PathBuf> {
    let base = if let Ok(agent_dir) = std::env::var(env_var) {
        PathBuf::from(agent_dir)
    } else {
        dirs::home_dir()
            .ok_or_else(|| CcstatError::Config("Cannot determine home directory".into()))?
            .join(home_subdir)
            .join("agent")
    };

    let sessions_dir = base.join("sessions");
    if !sessions_dir.exists() {
        debug!(
            "{} sessions directory not found: {}",
            label,
            sessions_dir.display()
        );
    }
    Ok(sessions_dir)
}

/// Data loader for Pi usage data.
pub struct DataLoader {
    sessions_dir: PathBuf,
}

#[async_trait]
impl ProviderDataLoader for DataLoader {
    async fn new() -> Result<Self> {
        Ok(DataLoader {
            sessions_dir: sessions_dir_for("PI_AGENT_DIR", ".pi", "Pi")?,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        load_sessions(&self.sessions_dir, "pi")
    }
}

impl DataLoader {
    /// Sessions root this loader reads.
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }
}

/// Data loader for oh-my-pi usage data (`~/.omp/agent`, override `OMP_AGENT_DIR`).
pub struct OmpDataLoader {
    sessions_dir: PathBuf,
}

#[async_trait]
impl ProviderDataLoader for OmpDataLoader {
    async fn new() -> Result<Self> {
        Ok(OmpDataLoader {
            sessions_dir: sessions_dir_for("OMP_AGENT_DIR", ".omp", "oh-my-pi")?,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        load_sessions(&self.sessions_dir, "omp")
    }
}

impl OmpDataLoader {
    /// Sessions root this loader reads.
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }

    /// Whether this loader would read the same directory as `pi`, e.g. when
    /// `~/.omp/agent` is a symlink to `~/.pi/agent`. Loading both would count
    /// every entry twice. Missing directories never match.
    pub fn shares_root_with(&self, pi: &DataLoader) -> bool {
        match (
            std::fs::canonicalize(&self.sessions_dir),
            std::fs::canonicalize(&pi.sessions_dir),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

/// Stream every usage entry under `sessions_dir`, tagging models `[tool] name`.
fn load_sessions<'a>(
    sessions_dir: &'a Path,
    tool: &'a str,
) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + 'a>> {
    Box::pin(async_stream::try_stream! {
            if !sessions_dir.exists() {
                return;
            }

            let mut jsonl_files = Vec::new();
            // `follow_links(false)`: `file_type()` describes the entry itself, so a
            // symlink is never a regular file and symlinked directories are not entered.
            for entry in walkdir::WalkDir::new(sessions_dir)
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

            debug!("Found {} {} session files", jsonl_files.len(), tool);

            // A forked or relocated session copies earlier entries into another file.
            // Files are visited in sorted path order, so the first copy by path wins
            // the session/project attribution; later identical copies are skipped.
            let mut seen = HashSet::new();
            for path in jsonl_files {
                let (project, session_id) = session_location(sessions_dir, &path);

                let entries =
                    parse_session_file(&path, &session_id, project.as_deref(), tool, &mut seen)
                        .await;
                match entries {
                    Ok(parsed) => {
                        for entry in parsed {
                            yield entry;
                        }
                    }
                    Err(e) => {
                        warn!("Failed to parse {} session {}: {}", tool, path.display(), e);
                    }
                }
            }
    })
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
    let session_id = parts
        .next()
        .map(|s| s.strip_suffix(".jsonl").map(str::to_string).unwrap_or(s))
        .unwrap_or_else(|| "unknown".to_string());
    (project, session_id)
}

// ---------------------------------------------------------------------------
// Entry schema
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PiEntry {
    #[serde(default, rename = "type")]
    entry_type: Option<String>,
    /// Entry id, unique within a session; copies keep it along with the timestamp.
    #[serde(default, deserialize_with = "lenient_id")]
    id: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    message: Option<PiMessage>,
    /// OMP `model_usage` entries keep provider, model and usage at the top level.
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<PiUsage>,
}

/// Accept a string or numeric id; anything else is treated as no id rather
/// than failing the whole entry.
fn lenient_id<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

#[derive(Deserialize)]
struct PiMessage {
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<PiUsage>,
}

/// Provider, model and usage of an entry that records a model call: an
/// assistant `message`, or an OMP `model_usage` record (an auxiliary call such
/// as title generation or compaction, outside the transcript).
fn model_call(entry: &PiEntry) -> Option<(Option<&str>, Option<&str>, &PiUsage)> {
    if entry.entry_type.as_deref() == Some("model_usage") {
        return Some((
            entry.provider.as_deref(),
            entry.model.as_deref(),
            entry.usage.as_ref()?,
        ));
    }
    let message = entry.message.as_ref()?;
    if message.role.as_deref() != Some("assistant") {
        return None;
    }
    Some((
        message.provider.as_deref(),
        message.model.as_deref(),
        message.usage.as_ref()?,
    ))
}

/// Display/pricing model name. OMP keeps the provider (`[omp] github-copilot/gpt-4o`)
/// so pricing can prefer the provider-specific rate; Pi output is unchanged.
fn model_name(tool: &str, provider: Option<&str>, model: Option<&str>) -> String {
    let model = model.unwrap_or("unknown");
    match provider.filter(|p| !p.is_empty()) {
        Some(p) if tool == "omp" && !model.starts_with(&format!("{p}/")) => {
            format!("[{tool}] {p}/{model}")
        }
        _ => format!("[{tool}] {model}"),
    }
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

/// Identity of a copied entry: a fork or relocation copies the whole line, so
/// id and timestamp plus the model and usage payload must all match. Distinct
/// entries that merely share an id and timestamp are both counted.
#[derive(Clone, PartialEq, Eq, Hash)]
struct DedupeKey {
    id: String,
    timestamp: String,
    model: String,
    tokens: [u64; 4],
    cost_bits: Option<u64>,
}

/// Parse one session file. `seen` holds keys of entries already counted, so an
/// entry copied into several files is counted once. Keys are committed to
/// `seen` only after the whole file was read, so a file that fails midway
/// leaves no keys behind to suppress healthy copies elsewhere.
async fn parse_session_file(
    path: &PathBuf,
    session_id: &str,
    project: Option<&str>,
    tool: &str,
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

    let mut parsed: Vec<(Option<DedupeKey>, UsageEntry)> = Vec::new();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        let entry: PiEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(_) => continue,
        };

        let Some((provider, model, usage)) = model_call(&entry) else {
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
        let model_name = model_name(tool, provider, model);

        let key = match (&entry.id, &entry.timestamp) {
            (Some(id), Some(ts)) => Some(DedupeKey {
                id: id.clone(),
                timestamp: ts.clone(),
                model: model_name.clone(),
                tokens: [
                    usage.input,
                    usage.output,
                    usage.cache_read,
                    usage.cache_write,
                ],
                cost_bits: total_cost.map(f64::to_bits),
            }),
            _ => None,
        };

        parsed.push((
            key,
            UsageEntry {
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
            },
        ));
    }

    Ok(parsed
        .into_iter()
        .filter(|(key, _)| key.as_ref().is_none_or(|k| seen.insert(k.clone())))
        .map(|(_, entry)| entry)
        .collect())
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
            "pi",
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

        let entries = parse_session_file(
            &session_file,
            "sess2",
            Some("proj"),
            "pi",
            &mut HashSet::new(),
        )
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

        let entries = parse_session_file(
            &session_file,
            "sess3",
            Some("proj"),
            "pi",
            &mut HashSet::new(),
        )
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
        collect_ok(loader.load_entries()).await
    }

    async fn collect_ok(
        stream: Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>>,
    ) -> Vec<UsageEntry> {
        futures::StreamExt::collect::<Vec<_>>(stream)
            .await
            .into_iter()
            .map(|e| e.unwrap())
            .collect()
    }

    #[tokio::test]
    async fn test_omp_loader_uses_omp_prefix() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[entry_with_id("a1", "2025-01-01T10:00:00Z", 100)],
        );
        let loader = OmpDataLoader {
            sessions_dir: sessions.clone(),
        };
        let entries = collect_ok(loader.load_entries()).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].model.as_str(), "[omp] m");
        assert_eq!(entries[0].tokens.input_tokens, 100);

        // Same directory through the Pi loader keeps the Pi prefix.
        let pi_entries = load_all(sessions).await;
        assert_eq!(pi_entries[0].model.as_str(), "[pi] m");
    }

    #[tokio::test]
    async fn test_omp_missing_dir_is_empty() {
        let loader = OmpDataLoader {
            sessions_dir: PathBuf::from("/tmp/nonexistent-omp-dir"),
        };
        assert!(collect_ok(loader.load_entries()).await.is_empty());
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

    /// Both OMP entry shapes: an assistant `message` and a top-level
    /// `model_usage` record (format from oh-my-pi `docs/session.md`).
    const OMP_FIXTURE: &str = r#"{"type":"session","version":3,"id":"sess","timestamp":"2026-12-01T09:59:00.000Z","cwd":"/work"}
{"type":"message","id":"a1b2c3d4","parentId":null,"timestamp":"2026-12-01T10:00:00.000Z","message":{"role":"assistant","api":"anthropic-messages","provider":"anthropic","model":"claude-sonnet-4-5","usage":{"input":100,"output":20,"cacheRead":5,"cacheWrite":0,"totalTokens":125,"cost":{"total":0.001}},"stopReason":"stop"}}
{"type":"model_usage","id":"4e1e5bcf","parentId":"a1b2c3d4","timestamp":"2026-12-01T10:00:05.000Z","purpose":"title","role":"smol","api":"anthropic-messages","provider":"anthropic","model":"claude-haiku-4-5","usage":{"input":824,"output":87,"cacheRead":0,"cacheWrite":0,"totalTokens":911,"cost":{"total":0.0000346}},"stopReason":"stop","duration":212}
{"type":"model_usage","id":"5f2f6cd0","parentId":"a1b2c3d4","timestamp":"2026-12-01T10:00:09.000Z","purpose":"compaction:soft","provider":"anthropic","model":"claude-haiku-4-5","usage":{"input":3000,"output":400,"cacheRead":0,"cacheWrite":0,"totalTokens":3400,"cost":{"total":0}},"stopReason":"stop"}
{"type":"model_usage","purpose":"title","duration":640,"ttft":410,"completion":{"prompt":"<user>x</user>","reply":"<title>X</title>"}}
"#;

    #[tokio::test]
    async fn test_omp_counts_model_usage_records() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let file = sessions.join("proj").join("s1.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, OMP_FIXTURE).unwrap();

        let loader = OmpDataLoader {
            sessions_dir: sessions,
        };
        let entries = collect_ok(loader.load_entries()).await;
        assert_eq!(entries.len(), 3);
        let input: u64 = entries.iter().map(|e| e.tokens.input_tokens).sum();
        let output: u64 = entries.iter().map(|e| e.tokens.output_tokens).sum();
        assert_eq!(input, 100 + 824 + 3000);
        assert_eq!(output, 20 + 87 + 400);
        assert_eq!(
            entries[1].model.as_str(),
            "[omp] anthropic/claude-haiku-4-5"
        );
        assert_eq!(entries[1].total_cost, Some(0.0000346));
    }

    #[tokio::test]
    async fn test_omp_model_keeps_provider_pi_does_not() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[
                r#"{"id":"a","timestamp":"2026-12-01T10:00:00Z","message":{"role":"assistant","provider":"github-copilot","model":"gpt-4o","usage":{"input":10,"output":1}}}"#.to_string(),
                r#"{"id":"b","timestamp":"2026-12-01T10:01:00Z","message":{"role":"assistant","provider":"openrouter","model":"openrouter/auto","usage":{"input":10,"output":1}}}"#.to_string(),
            ],
        );
        let omp = OmpDataLoader {
            sessions_dir: sessions.clone(),
        };
        let omp_models: Vec<String> = collect_ok(omp.load_entries())
            .await
            .iter()
            .map(|e| e.model.as_str().to_string())
            .collect();
        assert_eq!(
            omp_models,
            ["[omp] github-copilot/gpt-4o", "[omp] openrouter/auto"]
        );
        assert_eq!(load_all(sessions).await[0].model.as_str(), "[pi] gpt-4o");
    }

    #[cfg(unix)]
    #[test]
    fn test_omp_shares_root_with_symlinked_pi() {
        let dir = TempDir::new().unwrap();
        let pi_agent = dir.path().join("pi").join("agent");
        std::fs::create_dir_all(pi_agent.join("sessions")).unwrap();
        std::fs::create_dir_all(dir.path().join("omp")).unwrap();
        let omp_agent = dir.path().join("omp").join("agent");
        std::os::unix::fs::symlink(&pi_agent, &omp_agent).unwrap();

        let pi = DataLoader {
            sessions_dir: pi_agent.join("sessions"),
        };
        let omp = OmpDataLoader {
            sessions_dir: omp_agent.join("sessions"),
        };
        assert!(omp.shares_root_with(&pi));

        let separate = OmpDataLoader {
            sessions_dir: dir.path().join("other").join("sessions"),
        };
        std::fs::create_dir_all(separate.sessions_dir()).unwrap();
        assert!(!separate.shares_root_with(&pi));
        // Missing roots never match, even if equal as paths.
        let missing = DataLoader {
            sessions_dir: dir.path().join("missing"),
        };
        let missing_omp = OmpDataLoader {
            sessions_dir: dir.path().join("missing"),
        };
        assert!(!missing_omp.shares_root_with(&missing));
    }
}
