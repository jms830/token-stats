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
//! as top-level `model_usage` entries, which the OMP loader counts too. OMP routes one
//! model through several providers, so its model names keep the provider
//! (`[omp] github-copilot/gpt-4o`) for provider-specific pricing.
//!
//! When both roots overlap, [`resolve_overlap`] keeps the `all` report from
//! reading any file twice.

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
    exclude: Option<PathBuf>,
}

#[async_trait]
impl ProviderDataLoader for DataLoader {
    async fn new() -> Result<Self> {
        Ok(DataLoader {
            sessions_dir: sessions_dir_for("PI_AGENT_DIR", ".pi", "Pi")?,
            exclude: None,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        load_sessions(&self.sessions_dir, self.exclude.as_deref(), "pi")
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
    exclude: Option<PathBuf>,
}

#[async_trait]
impl ProviderDataLoader for OmpDataLoader {
    async fn new() -> Result<Self> {
        Ok(OmpDataLoader {
            sessions_dir: sessions_dir_for("OMP_AGENT_DIR", ".omp", "oh-my-pi")?,
            exclude: None,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        load_sessions(&self.sessions_dir, self.exclude.as_deref(), "omp")
    }
}

impl OmpDataLoader {
    /// Sessions root this loader reads.
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }
}

/// What the `all` report should load after resolving overlapping Pi and OMP roots.
pub struct ResolvedLoaders {
    /// `None` when Pi's root is the same directory as OMP's (OMP reads it).
    pub pi: Option<DataLoader>,
    pub omp: OmpDataLoader,
    /// Human-readable note about an overlap that was resolved, for a warning.
    pub note: Option<&'static str>,
}

/// Make the Pi and OMP loaders read disjoint files.
///
/// - Same root (e.g. `~/.omp/agent` symlinked to `~/.pi/agent`): only OMP loads
///   it. OMP parsing is a superset of Pi's (it also counts `model_usage`
///   records), so no usage is lost, but Pi-written messages are then labelled
///   and priced as OMP ones (`[omp] github-copilot/gpt-4o` rather than
///   `[pi] gpt-4o`), which can change their calculated cost.
/// - One root inside the other: the outer loader skips the inner root's
///   subdirectories, which its own loader reads. Files directly inside the
///   inner root sit above that loader's project level, so the outer loader
///   counts them.
///
/// Missing roots never overlap.
pub fn resolve_overlap(mut pi: DataLoader, mut omp: OmpDataLoader) -> ResolvedLoaders {
    let (Ok(pi_root), Ok(omp_root)) = (
        std::fs::canonicalize(&pi.sessions_dir),
        std::fs::canonicalize(&omp.sessions_dir),
    ) else {
        return ResolvedLoaders {
            pi: Some(pi),
            omp,
            note: None,
        };
    };
    if pi_root == omp_root {
        return ResolvedLoaders {
            pi: None,
            omp,
            note: Some("pi and omp share one sessions directory; counting it once, under omp"),
        };
    }
    let mut note = None;
    if omp_root.starts_with(&pi_root) {
        pi.exclude = Some(omp_root);
        note = Some("omp sessions directory is inside pi's; pi skips it");
    } else if pi_root.starts_with(&omp_root) {
        omp.exclude = Some(pi_root);
        note = Some("pi sessions directory is inside omp's; omp skips it");
    }
    ResolvedLoaders {
        pi: Some(pi),
        omp,
        note,
    }
}

/// The walk path of `exclude` (a canonical directory) below `sessions_dir`, if
/// it lies inside it. The walk does not follow symlinks, so a directory reached
/// only through a symlink is never walked and needs no exclusion.
fn excluded_walk_path(sessions_dir: &Path, exclude: Option<&Path>) -> Option<PathBuf> {
    let exclude = exclude?;
    let root = std::fs::canonicalize(sessions_dir).ok()?;
    let rel = exclude.strip_prefix(&root).ok()?;
    Some(sessions_dir.join(rel))
}

/// Stream every usage entry under `sessions_dir` (skipping the `exclude`
/// subtree), tagging models `[tool] name`.
fn load_sessions<'a>(
    sessions_dir: &'a Path,
    exclude: Option<&'a Path>,
    tool: &'a str,
) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + 'a>> {
    Box::pin(async_stream::try_stream! {
        if !sessions_dir.exists() {
            return;
        }
        let skip = excluded_walk_path(sessions_dir, exclude);

        let mut jsonl_files = Vec::new();
        // `follow_links(false)`: `file_type()` describes the entry itself, so a
        // symlink is never a regular file and symlinked directories are not entered.
        for entry in walkdir::WalkDir::new(sessions_dir)
            .min_depth(1)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            // Skip the inner root's subdirectories, which its own loader reads.
            // Files directly inside it are not read by that loader (they sit
            // above its project level), so this loader keeps them.
            .filter_entry(|e| {
                !(e.file_type().is_dir()
                    && skip.is_some()
                    && e.path().parent() == skip.as_deref())
            })
            .filter_map(|e| e.ok())
        {
            // Files directly in the root have no project; only depth >= 2 counts.
            if entry.depth() < 2 || !entry.file_type().is_file() {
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
    #[serde(default, rename = "type", deserialize_with = "lenient_string")]
    entry_type: Option<String>,
    /// Entry id, unique within a session; copies keep it along with the timestamp.
    #[serde(default, deserialize_with = "lenient_id")]
    id: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    message: Option<PiMessage>,
}

/// An OMP `model_usage` entry: an auxiliary model call (title generation,
/// compaction, ...) outside the transcript, with provider, model and usage at
/// the top level. Parsed only by the OMP loader.
#[derive(Deserialize)]
struct ModelUsageRecord {
    #[serde(default, deserialize_with = "lenient_string")]
    provider: Option<String>,
    #[serde(default, deserialize_with = "lenient_string")]
    model: Option<String>,
    #[serde(default)]
    usage: Option<PiUsage>,
}

/// A string, or `None` for any other JSON value, so an odd-shaped optional
/// field never fails the whole entry. The value is captured raw first, so even
/// a number serde_json cannot represent (`1e400`) is tolerated.
fn lenient_string<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Box::<serde_json::value::RawValue>::deserialize(deserializer)?;
    Ok(serde_json::from_str(raw.get()).ok())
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
    #[serde(default, deserialize_with = "lenient_string")]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<PiUsage>,
}

/// A model call recorded by one session line.
struct ModelCall<'a> {
    kind: RecordKind,
    provider: Option<&'a str>,
    model: Option<&'a str>,
    usage: &'a PiUsage,
}

/// The model call an entry records: its OMP `model_usage` record when one was
/// parsed, else its assistant `message`.
fn model_call<'a>(
    entry: &'a PiEntry,
    record: Option<&'a ModelUsageRecord>,
) -> Option<ModelCall<'a>> {
    if let Some(record) = record {
        return Some(ModelCall {
            kind: RecordKind::ModelUsage,
            provider: record.provider.as_deref(),
            model: record.model.as_deref(),
            usage: record.usage.as_ref()?,
        });
    }
    let message = entry.message.as_ref()?;
    if message.role.as_deref() != Some("assistant") {
        return None;
    }
    Some(ModelCall {
        kind: RecordKind::Message,
        provider: message.provider.as_deref(),
        model: message.model.as_deref(),
        usage: message.usage.as_ref()?,
    })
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

/// Identity of a copied entry: a fork or relocation copies the whole entry, so
/// record kind, id, timestamp and the full content (the assistant `message`,
/// or the whole OMP `model_usage` record, compared with object keys in sorted
/// order) must all match. Distinct entries that merely share an id and
/// timestamp are both counted.
#[derive(Clone, PartialEq, Eq, Hash)]
struct DedupeKey {
    kind: RecordKind,
    id: String,
    timestamp: String,
    content_hash: u64,
}

/// Which kind of record a model call came from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum RecordKind {
    /// An assistant `message` in the transcript.
    Message,
    /// An OMP `model_usage` record (auxiliary call outside the transcript).
    ModelUsage,
}

/// Deepest nesting hashed for dedupe; deeper content is simply not deduped.
const MAX_HASH_DEPTH: usize = 128;

/// Hash raw JSON text independently of object key order and whitespace.
/// Numbers hash as serde_json formats them, so a re-serialized copy matches,
/// except integer literals that do not fit `i64`/`u64`: serde_json would round
/// those to `f64`, so they hash verbatim, in place. `None` when the text holds
/// a number serde_json cannot represent (e.g. `1e400`) or nests too deep.
fn hash_raw_json<H: Hasher>(raw: &str, h: &mut H, depth: usize) -> Option<()> {
    use serde_json::value::RawValue;
    if depth > MAX_HASH_DEPTH {
        return None;
    }
    let raw = raw.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    match raw.as_bytes().first()? {
        b'{' => {
            // Sorted keys; a repeated key keeps its last value, as serde_json does.
            let map: std::collections::BTreeMap<String, &RawValue> =
                serde_json::from_str(raw).ok()?;
            5u8.hash(h);
            map.len().hash(h);
            for (key, value) in &map {
                key.hash(h);
                hash_raw_json(value.get(), h, depth + 1)?;
            }
        }
        b'[' => {
            let items: Vec<&RawValue> = serde_json::from_str(raw).ok()?;
            4u8.hash(h);
            items.len().hash(h);
            for item in &items {
                hash_raw_json(item.get(), h, depth + 1)?;
            }
        }
        b'"' => {
            3u8.hash(h);
            serde_json::from_str::<String>(raw).ok()?.hash(h);
        }
        b't' | b'f' => {
            1u8.hash(h);
            serde_json::from_str::<bool>(raw).ok()?.hash(h);
        }
        b'n' => {
            serde_json::from_str::<()>(raw).ok()?;
            0u8.hash(h);
        }
        _ => {
            let n: serde_json::Number = serde_json::from_str(raw).ok()?;
            let digits = raw.strip_prefix('-').unwrap_or(raw);
            if digits.bytes().all(|c| c.is_ascii_digit()) && !n.is_i64() && !n.is_u64() {
                6u8.hash(h);
                raw.hash(h);
            } else {
                2u8.hash(h);
                n.to_string().hash(h);
            }
        }
    }
    Some(())
}

/// Content hash of an entry: its raw `message` JSON for a transcript message,
/// the whole record for a `model_usage` entry. `None` when there is no such
/// content or it cannot be represented (the entry is then not deduped).
fn content_hash(line: &str, kind: RecordKind) -> Option<u64> {
    #[derive(Deserialize)]
    struct RawMessage<'a> {
        #[serde(borrow, default)]
        message: Option<&'a serde_json::value::RawValue>,
    }
    let raw = match kind {
        RecordKind::Message => serde_json::from_str::<RawMessage<'_>>(line)
            .ok()?
            .message?
            .get(),
        RecordKind::ModelUsage => line,
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_raw_json(raw, &mut h, 0)?;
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

        // Only OMP journals `model_usage` records; the Pi loader ignores them.
        let record = if tool == "omp" && entry.entry_type.as_deref() == Some("model_usage") {
            match serde_json::from_str::<ModelUsageRecord>(&line) {
                Ok(r) => Some(r),
                Err(_) => continue,
            }
        } else {
            None
        };
        let Some(ModelCall {
            kind,
            provider,
            model,
            usage,
        }) = model_call(&entry, record.as_ref())
        else {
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

        let key = match (&entry.id, &entry.timestamp, content_hash(&line, kind)) {
            (Some(id), Some(ts), Some(content_hash)) => Some(DedupeKey {
                kind,
                id: id.clone(),
                timestamp: ts.clone(),
                content_hash,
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

        let model_name = model_name(tool, provider, model);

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
        let loader = pi_loader(PathBuf::from("/tmp/nonexistent-pi-dir"));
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

    fn pi_loader(sessions_dir: PathBuf) -> DataLoader {
        DataLoader {
            sessions_dir,
            exclude: None,
        }
    }

    fn omp_loader(sessions_dir: PathBuf) -> OmpDataLoader {
        OmpDataLoader {
            sessions_dir,
            exclude: None,
        }
    }

    async fn load_all(sessions_dir: PathBuf) -> Vec<UsageEntry> {
        collect_ok(pi_loader(sessions_dir).load_entries()).await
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

    fn models(entries: &[UsageEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| e.model.as_str().to_string())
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
    }

    fn raw_hash(raw: &str) -> Option<u64> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hash_raw_json(raw, &mut h, 0)?;
        Some(h.finish())
    }

    #[test]
    fn test_raw_hash_keeps_big_integer_positions() {
        let big = |a: &str, b: &str| format!(r#"{{"a":{a},"b":[1,{b}]}}"#);
        let (x, y) = ("18446744073709551616", "18446744073709551617");
        // Swapping two big integers between fields is different content.
        assert_ne!(raw_hash(&big(x, y)), raw_hash(&big(y, x)));
        // Key order and whitespace do not matter, big integers included.
        assert_eq!(
            raw_hash(&big(x, y)),
            raw_hash(&format!(r#"{{ "b" : [ 1 , {y} ] , "a" : {x} }}"#))
        );
        // A big integer is not the string holding the same digits.
        assert_ne!(
            raw_hash(&format!(r#"{{"a":{x}}}"#)),
            raw_hash(&format!(r#"{{"a":"{x}"}}"#))
        );
        // Re-serialized ordinary numbers still match.
        assert_eq!(raw_hash(r#"[2.5e3,10]"#), raw_hash(r#"[2500.0,10]"#));
        assert_eq!(raw_hash(r#"{"a":1e400}"#), None);
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(raw_hash(&deep), None);
    }

    #[tokio::test]
    async fn test_big_integers_swapped_between_fields_both_count() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let line = |a: &str, b: &str| {
            format!(
                r#"{{"id":"a1","timestamp":"2025-01-01T10:00:00Z","message":{{"role":"assistant","model":"m","x":{a},"y":{b},"usage":{{"input":10,"output":1}}}}}}"#
            )
        };
        let (x, y) = ("18446744073709551616", "18446744073709551617");
        write_lines(&sessions.join("p1").join("s1.jsonl"), &[line(x, y)]);
        write_lines(&sessions.join("p2").join("s2.jsonl"), &[line(y, x)]);
        assert_eq!(load_all(sessions).await.len(), 2);
    }

    #[tokio::test]
    async fn test_odd_shaped_optional_fields_keep_entry() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[
                // Non-string provider and type, plus top-level fields only OMP
                // model_usage records use, in odd shapes.
                r#"{"type":7,"id":"a","timestamp":"2026-12-01T10:00:00Z","provider":{"x":1},"usage":"n/a","model":[1],"message":{"role":"assistant","provider":{"name":"anthropic"},"model":"m","usage":{"input":10,"output":1}}}"#.to_string(),
                r#"{"id":"b","timestamp":"2026-12-01T10:01:00Z","message":{"role":"assistant","provider":1e400,"model":"m","usage":{"input":5,"output":1}}}"#.to_string(),
            ],
        );
        for entries in [
            load_all(sessions.clone()).await,
            collect_ok(omp_loader(sessions.clone()).load_entries()).await,
        ] {
            assert_eq!(entries.len(), 2, "{:?}", models(&entries));
            assert!(entries.iter().all(|e| e.model.as_str().ends_with("] m")));
        }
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

    #[tokio::test]
    async fn test_omp_loader_uses_omp_prefix() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("proj").join("s1.jsonl"),
            &[entry_with_id("a1", "2025-01-01T10:00:00Z", 100)],
        );
        let loader = omp_loader(sessions.clone());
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
        let loader = omp_loader(PathBuf::from("/tmp/nonexistent-omp-dir"));
        assert!(collect_ok(loader.load_entries()).await.is_empty());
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

        let loader = omp_loader(sessions);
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

        // The same file through the Pi loader: Pi does not write model_usage
        // records, so only the transcript message counts.
        let pi_entries = load_all(file.parent().unwrap().parent().unwrap().to_path_buf()).await;
        assert_eq!(models(&pi_entries), ["[pi] claude-sonnet-4-5"]);
        assert_eq!(pi_entries[0].tokens.input_tokens, 100);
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
        let omp = omp_loader(sessions.clone());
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

    #[tokio::test]
    async fn test_model_usage_and_message_sharing_id_both_count() {
        // Same id, timestamp and usage, but one is a transcript message and the
        // other a model_usage record: different record kinds never dedupe.
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[
                r#"{"type":"message","id":"x","timestamp":"2026-12-01T10:00:00Z","message":{"role":"assistant","provider":"anthropic","model":"m","usage":{"input":10,"output":1}}}"#.to_string(),
                r#"{"type":"model_usage","id":"x","timestamp":"2026-12-01T10:00:00Z","provider":"anthropic","model":"m","usage":{"input":10,"output":1}}"#.to_string(),
            ],
        );
        assert_eq!(
            collect_ok(omp_loader(sessions).load_entries()).await.len(),
            2
        );
    }

    #[tokio::test]
    async fn test_model_usage_dedupe_uses_whole_record() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let rec = |purpose: &str| {
            format!(
                r#"{{"type":"model_usage","id":"u1","timestamp":"2026-12-01T10:00:00Z","purpose":"{purpose}","provider":"anthropic","model":"m","usage":{{"input":10,"output":1}}}}"#
            )
        };
        // A copied record (other file, other key order) counts once ...
        write_lines(&sessions.join("a").join("s.jsonl"), &[rec("title")]);
        write_lines(
            &sessions.join("b").join("s.jsonl"),
            &[r#"{"usage":{"output":1,"input":10},"model":"m","provider":"anthropic","purpose":"title","timestamp":"2026-12-01T10:00:00Z","id":"u1","type":"model_usage"}"#.to_string()],
        );
        // ... while a record differing elsewhere (purpose) is distinct.
        write_lines(&sessions.join("c").join("s.jsonl"), &[rec("compaction")]);
        let entries = collect_ok(omp_loader(sessions).load_entries()).await;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].project.as_deref(), Some("a"));
    }

    fn agent_dirs(root: &Path) -> (PathBuf, PathBuf) {
        let pi = root.join("pi").join("sessions");
        let omp = root.join("omp").join("sessions");
        std::fs::create_dir_all(&pi).unwrap();
        std::fs::create_dir_all(&omp).unwrap();
        (pi, omp)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_same_root_is_loaded_once_by_omp() {
        let dir = TempDir::new().unwrap();
        let pi_agent = dir.path().join("pi").join("agent");
        write_lines(
            &pi_agent.join("sessions").join("proj").join("s.jsonl"),
            &[
                r#"{"type":"model_usage","id":"u","timestamp":"2026-12-01T10:00:00Z","provider":"anthropic","model":"m","usage":{"input":7,"output":1}}"#.to_string(),
                entry_with_id("a1", "2026-12-01T10:01:00Z", 100),
                r#"{"type":"message","id":"c","timestamp":"2026-12-01T10:02:00Z","message":{"role":"assistant","provider":"github-copilot","model":"gpt-4o","usage":{"input":3,"output":1}}}"#.to_string(),
            ],
        );
        std::fs::create_dir_all(dir.path().join("omp")).unwrap();
        let omp_agent = dir.path().join("omp").join("agent");
        std::os::unix::fs::symlink(&pi_agent, &omp_agent).unwrap();

        let resolved = resolve_overlap(
            pi_loader(pi_agent.join("sessions")),
            omp_loader(omp_agent.join("sessions")),
        );
        assert!(resolved.pi.is_none());
        assert!(resolved.note.is_some());
        // OMP keeps model_usage records, which Pi parsing would have dropped.
        let entries = collect_ok(resolved.omp.load_entries()).await;
        assert_eq!(entries.len(), 3);
        // Pi-written messages are labelled (and so priced) as OMP ones.
        assert!(
            models(&entries).contains(&"[omp] github-copilot/gpt-4o".to_string()),
            "{:?}",
            models(&entries)
        );
    }

    #[tokio::test]
    async fn test_nested_roots_are_not_double_counted() {
        for omp_inside_pi in [true, false] {
            let dir = TempDir::new().unwrap();
            let (outer, _) = agent_dirs(dir.path());
            let inner = outer.join("proj-x").join("nested").join("sessions");
            write_lines(
                &outer.join("proj").join("s.jsonl"),
                &[entry_with_id("o1", "2026-12-01T10:00:00Z", 10)],
            );
            write_lines(
                &inner.join("p2").join("s.jsonl"),
                &[entry_with_id("i1", "2026-12-01T10:00:00Z", 20)],
            );
            // Directly inside the inner root: above the inner loader's project
            // level, so only the outer loader can count it.
            write_lines(
                &inner.join("stray.jsonl"),
                &[entry_with_id("r1", "2026-12-01T10:00:00Z", 40)],
            );
            let (pi, omp) = if omp_inside_pi {
                (pi_loader(outer.clone()), omp_loader(inner.clone()))
            } else {
                (pi_loader(inner.clone()), omp_loader(outer.clone()))
            };
            let resolved = resolve_overlap(pi, omp);
            assert!(resolved.note.is_some());
            let mut all = collect_ok(resolved.pi.as_ref().unwrap().load_entries()).await;
            all.extend(collect_ok(resolved.omp.load_entries()).await);
            let input: u64 = all.iter().map(|e| e.tokens.input_tokens).sum();
            assert_eq!(
                input,
                70,
                "omp_inside_pi={omp_inside_pi}: {:?}",
                models(&all)
            );
        }
    }

    #[tokio::test]
    async fn test_separate_or_missing_roots_are_untouched() {
        let dir = TempDir::new().unwrap();
        let (pi, omp) = agent_dirs(dir.path());
        let resolved = resolve_overlap(pi_loader(pi), omp_loader(omp));
        assert!(resolved.pi.is_some() && resolved.note.is_none());
        assert!(resolved.omp.exclude.is_none());

        let missing = dir.path().join("missing");
        let resolved = resolve_overlap(pi_loader(missing.clone()), omp_loader(missing));
        assert!(resolved.pi.is_some() && resolved.note.is_none());
    }
}
