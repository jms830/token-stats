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
//! counting any model call twice.

use async_trait::async_trait;
use ccstat_core::error::{CcstatError, Result};
use ccstat_core::filters::UsageFilter;
use ccstat_core::provider::ProviderDataLoader;
use ccstat_core::types::{ISOTimestamp, ModelName, SessionId, TokenCounts, UsageEntry};
use chrono::DateTime;
use futures::stream::Stream;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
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

/// Report-scoped copy detection between the Pi and OMP loaders of one `all`
/// report, so a model call is counted once even when both walks reach it.
///
/// The Pi loader runs first and *stages* what it reports (the entries the
/// report filter keeps, see [`DataLoader::stage_copies_matching`]): each
/// entry's copy key, and the position (file and line) of each message. Only
/// once Pi's report has succeeded does the caller [`commit`](Self::commit)
/// them; the OMP loader then skips the messages at committed positions (the
/// same file read by both walks, when the roots overlap) and copies of
/// committed entries. A Pi report that fails, or an entry the filter drops,
/// therefore never hides anything from OMP.
#[derive(Clone, Default)]
pub struct CopyLedger(Arc<Mutex<LedgerState>>);

#[derive(Default)]
struct LedgerState {
    staged: Reported,
    committed: Reported,
}

#[derive(Default)]
struct Reported {
    keys: HashSet<DedupeKey>,
    /// Lines of reported messages, by canonical file path.
    positions: HashMap<PathBuf, HashSet<usize>>,
}

impl CopyLedger {
    /// Publish what Pi staged; call after Pi's report succeeded, before OMP loads.
    pub fn commit(&self) {
        let mut state = self.lock();
        let staged = std::mem::take(&mut state.staged);
        state.committed.keys.extend(staged.keys);
        for (file, lines) in staged.positions {
            state
                .committed
                .positions
                .entry(file)
                .or_default()
                .extend(lines);
        }
    }

    fn stage(&self, key: Option<DedupeKey>, position: Option<(&Path, usize)>) {
        let mut state = self.lock();
        if let Some(key) = key {
            state.staged.keys.insert(key);
        }
        if let Some((file, line)) = position {
            state
                .staged
                .positions
                .entry(file.to_path_buf())
                .or_default()
                .insert(line);
        }
    }

    fn committed_keys(&self) -> HashSet<DedupeKey> {
        self.lock().committed.keys.clone()
    }

    fn has_committed_positions(&self) -> bool {
        !self.lock().committed.positions.is_empty()
    }

    fn committed_lines(&self, file: &Path) -> HashSet<usize> {
        self.lock()
            .committed
            .positions
            .get(file)
            .cloned()
            .unwrap_or_default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LedgerState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A loader's part in copy detection across the Pi and OMP walks.
enum Copies<'a> {
    None,
    /// Pi: stage what it reports (everything without a filter); message
    /// positions too when `positions` (the roots overlap).
    Stage {
        ledger: &'a CopyLedger,
        filter: Option<&'a UsageFilter>,
        positions: bool,
    },
    /// OMP: skip what Pi committed.
    Skip(&'a CopyLedger),
}

/// Data loader for Pi usage data.
pub struct DataLoader {
    sessions_dir: PathBuf,
    /// Stage message positions: OMP's root overlaps this one.
    copy_positions: bool,
    copy_ledger: Option<CopyLedger>,
    copy_filter: Option<UsageFilter>,
}

#[async_trait]
impl ProviderDataLoader for DataLoader {
    async fn new() -> Result<Self> {
        Ok(DataLoader {
            sessions_dir: sessions_dir_for("PI_AGENT_DIR", ".pi", "Pi")?,
            copy_positions: false,
            copy_ledger: None,
            copy_filter: None,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        let copies = match &self.copy_ledger {
            Some(ledger) => Copies::Stage {
                ledger,
                filter: self.copy_filter.as_ref(),
                positions: self.copy_positions,
            },
            None => Copies::None,
        };
        load_sessions(&self.sessions_dir, "pi", copies)
    }
}

impl DataLoader {
    /// Sessions root this loader reads.
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }

    /// Stage for the [`CopyLedger`] only entries `filter` keeps, i.e. the ones
    /// the report actually counts. No effect without a ledger.
    pub fn stage_copies_matching(&mut self, filter: UsageFilter) {
        self.copy_filter = Some(filter);
    }
}

/// Data loader for oh-my-pi usage data (`~/.omp/agent`, override `OMP_AGENT_DIR`).
pub struct OmpDataLoader {
    sessions_dir: PathBuf,
    copy_ledger: Option<CopyLedger>,
}

#[async_trait]
impl ProviderDataLoader for OmpDataLoader {
    async fn new() -> Result<Self> {
        Ok(OmpDataLoader {
            sessions_dir: sessions_dir_for("OMP_AGENT_DIR", ".omp", "OMP")?,
            copy_ledger: None,
        })
    }

    fn load_entries(&self) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + '_>> {
        let copies = match &self.copy_ledger {
            Some(ledger) => Copies::Skip(ledger),
            None => Copies::None,
        };
        load_sessions(&self.sessions_dir, "omp", copies)
    }
}

impl OmpDataLoader {
    /// Sessions root this loader reads.
    pub fn sessions_dir(&self) -> &Path {
        &self.sessions_dir
    }
}

/// What the `all` report should load after resolving overlapping Pi and OMP
/// roots. Load `pi` to completion, [`commit`](CopyLedger::commit) `copies` if
/// Pi's report succeeded, then load `omp`.
pub struct ResolvedLoaders {
    pub pi: DataLoader,
    pub omp: OmpDataLoader,
    /// Copy detection shared by both loaders.
    pub copies: CopyLedger,
    /// Human-readable note about an overlap that was resolved, for a warning.
    pub note: Option<&'static str>,
}

/// Make the Pi and OMP loaders count every model call once, without losing
/// usage either loader would count on its own: Pi reports exactly what
/// `ccstat pi` reports, and OMP adds whatever Pi did not report.
///
/// When the roots overlap (e.g. `~/.omp/agent` symlinked to `~/.pi/agent`, or
/// one sessions directory inside the other), both walks read the shared files.
/// A message Pi reported there (it passed the report filter and Pi's report
/// succeeded) counts under Pi, with Pi's labels, project and pricing; OMP
/// skips it by its position and adds its own `model_usage` records, plus any
/// message Pi did not report. Through the shared [`CopyLedger`], an entry
/// copied between the walks is likewise counted once: Pi's copy when Pi's
/// report counted it, otherwise OMP's.
///
/// Missing roots never overlap.
pub fn resolve_overlap(mut pi: DataLoader, mut omp: OmpDataLoader) -> ResolvedLoaders {
    let ledger = CopyLedger::default();
    let mut note = None;
    match (
        std::fs::canonicalize(&pi.sessions_dir),
        std::fs::canonicalize(&omp.sessions_dir),
    ) {
        // No OMP data: nothing to match against.
        (_, Err(_)) => {}
        (Ok(pi_root), Ok(omp_root))
            if pi_root.starts_with(&omp_root) || omp_root.starts_with(&pi_root) =>
        {
            note = Some(
                "pi and omp sessions directories overlap; messages pi reports are not counted again under omp",
            );
            pi.copy_positions = true;
            pi.copy_ledger = Some(ledger.clone());
            omp.copy_ledger = Some(ledger.clone());
        }
        // Separate roots: only copies between them need matching.
        _ => {
            pi.copy_ledger = Some(ledger.clone());
            omp.copy_ledger = Some(ledger.clone());
        }
    }
    ResolvedLoaders {
        pi,
        omp,
        copies: ledger,
        note,
    }
}

/// Stream every usage entry under `sessions_dir`, tagging models
/// `[tool] name`, taking part in cross-loader copy detection as `copies` says.
fn load_sessions<'a>(
    sessions_dir: &'a Path,
    tool: &'a str,
    copies: Copies<'a>,
) -> Pin<Box<dyn Stream<Item = Result<UsageEntry>> + Send + 'a>> {
    // Diagnostics keep master's wording for Pi.
    let label = if tool == "pi" { "Pi" } else { "OMP" };
    Box::pin(async_stream::try_stream! {
        if !sessions_dir.exists() {
            return;
        }

        let mut jsonl_files = Vec::new();
        // `follow_links(false)`: `file_type()` describes the entry itself, so a
        // symlink is never a regular file and symlinked directories are not entered.
        for entry in walkdir::WalkDir::new(sessions_dir)
            .min_depth(1)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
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

        debug!("Found {} {} session files", jsonl_files.len(), label);

        // A forked or relocated session copies earlier entries into another file.
        // Files are visited in sorted path order, so the first copy by path wins
        // the session/project attribution; later identical copies are skipped.
        // OMP starts from what Pi's successful report committed.
        let mut seen: HashSet<DedupeKey> = match &copies {
            Copies::Skip(ledger) => ledger.committed_keys(),
            _ => HashSet::new(),
        };
        for path in jsonl_files {
            let (project, session_id) = session_location(sessions_dir, &path);
            // The same file reached by both walks has one canonical path.
            let file = match &copies {
                Copies::Stage { positions: true, .. } => std::fs::canonicalize(&path).ok(),
                Copies::Skip(ledger) if ledger.has_committed_positions() => {
                    std::fs::canonicalize(&path).ok()
                }
                _ => None,
            };
            let skip_lines = match (&copies, &file) {
                (Copies::Skip(ledger), Some(file)) => ledger.committed_lines(file),
                _ => HashSet::new(),
            };

            let entries = parse_session_file(
                &path,
                &session_id,
                project.as_deref(),
                tool,
                &skip_lines,
                &seen,
            )
            .await;
            match entries {
                Ok((parsed, keys)) => {
                    seen.extend(keys);
                    for (entry, key, line) in parsed {
                        if let Copies::Stage { ledger, filter, .. } = &copies
                            && filter.is_none_or(|f| f.matches(&entry))
                        {
                            ledger.stage(key, file.as_deref().map(|f| (f, line)));
                        }
                        yield entry;
                    }
                }
                Err(e) => {
                    warn!("Failed to parse {} session {}: {}", label, path.display(), e);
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
    /// Entry id, unique within a session; copies keep it along with the timestamp.
    #[serde(default, deserialize_with = "lenient_id")]
    id: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    message: Option<PiMessage>,
}

/// OMP-only fields, read in a separate pass so Pi's own schema (and what
/// `ccstat pi` counts) stays exactly as before. Each field is read on its own,
/// so an odd-shaped one (say `"usage":"n/a"`) never erases the others, and a
/// repeated key keeps its last value, as serde_json's `Value` does.
#[derive(Default)]
struct OmpMeta {
    entry_type: Option<String>,
    /// Top-level fields of a `model_usage` record (an auxiliary model call
    /// such as title generation or compaction, outside the transcript).
    provider: Option<String>,
    model: Option<String>,
    usage: Option<PiUsage>,
    /// `message.provider`, when `message` is an object holding a string there.
    message_provider: Option<String>,
    /// `id` and `timestamp`, for a `model_usage` line Pi's schema rejects
    /// (say `"message":"note"`).
    id: Option<String>,
    timestamp: Option<String>,
}

type RawFields<'a> = HashMap<String, &'a serde_json::value::RawValue>;

impl OmpMeta {
    fn parse(line: &str) -> Self {
        let Ok(fields) = serde_json::from_str::<RawFields<'_>>(line) else {
            return Self::default();
        };
        let field = |name: &str| fields.get(name).map(|raw| raw.get());
        let string = |name: &str| field(name).and_then(|raw| serde_json::from_str(raw).ok());
        OmpMeta {
            entry_type: string("type"),
            provider: string("provider"),
            model: string("model"),
            usage: field("usage").and_then(|raw| serde_json::from_str(raw).ok()),
            message_provider: field("message").and_then(|raw| {
                let message = serde_json::from_str::<RawFields<'_>>(raw).ok()?;
                serde_json::from_str(message.get("provider")?.get()).ok()
            }),
            id: field("id")
                .and_then(|raw| serde_json::from_str(raw).ok())
                .and_then(tagged_id),
            timestamp: string("timestamp"),
        }
    }
}

/// Accept a string or numeric id; anything else is treated as no id rather
/// than failing the whole entry.
fn lenient_id<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(tagged_id(serde_json::Value::deserialize(deserializer)?))
}

/// An id tagged by JSON type, so a numeric 42 and a string "42" stay distinct.
fn tagged_id(value: serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(format!("s:{s}")),
        serde_json::Value::Number(n) => Some(format!("n:{n}")),
        _ => None,
    }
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

/// A model call recorded by one session line.
struct ModelCall<'a> {
    kind: RecordKind,
    provider: Option<String>,
    model: Option<&'a str>,
    usage: &'a PiUsage,
}

/// The model calls a line records, each judged on its own: an OMP
/// `model_usage` record's top-level usage (only when `meta` was read, i.e. for
/// OMP), and an assistant `message`, exactly as Pi reads it, unless `messages`
/// is false. A line carrying both yields both, so OMP always counts what Pi would.
fn model_calls<'a>(entry: &'a PiEntry, meta: &'a OmpMeta, messages: bool) -> Vec<ModelCall<'a>> {
    let mut calls = Vec::with_capacity(1);
    if meta.entry_type.as_deref() == Some("model_usage")
        && let Some(usage) = meta.usage.as_ref()
    {
        calls.push(ModelCall {
            kind: RecordKind::ModelUsage,
            provider: meta.provider.clone(),
            model: meta.model.as_deref(),
            usage,
        });
    }
    if messages
        && let Some(message) = entry.message.as_ref()
        && message.role.as_deref() == Some("assistant")
        && let Some(usage) = message.usage.as_ref()
    {
        calls.push(ModelCall {
            kind: RecordKind::Message,
            provider: meta.message_provider.clone(),
            model: message.model.as_deref(),
            usage,
        });
    }
    calls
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

/// Canonical hash of raw JSON text, exactly as master hashes a Pi `message`:
/// the parsed value with object keys in sorted order (a repeated key keeps its
/// last value), plus the sorted integer literals serde_json cannot hold
/// losslessly. `None` when the text cannot be represented (e.g. `1e400`).
fn hash_json(raw: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_canonical(&value, &mut h);
    lossy_integer_tokens(raw).hash(&mut h);
    Some(h.finish())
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
    hash_json(raw)
}

/// Parse one session file into entries, each with its copy key (if it has
/// one). `seen` holds keys of entries already counted, so an entry copied into
/// several files is counted once. The file's own new keys
/// are returned for the caller to commit only after the whole file was read,
/// so a file that fails midway leaves no keys behind to suppress healthy
/// copies elsewhere.
async fn parse_session_file(
    path: &PathBuf,
    session_id: &str,
    project: Option<&str>,
    tool: &str,
    skip_message_lines: &HashSet<usize>,
    seen: &HashSet<DedupeKey>,
) -> Result<(
    Vec<(UsageEntry, Option<DedupeKey>, usize)>,
    HashSet<DedupeKey>,
)> {
    let file = tokio::fs::File::open(path).await.map_err(|e| {
        CcstatError::Io(std::io::Error::new(
            e.kind(),
            format!("{}: {}", path.display(), e),
        ))
    })?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut parsed: Vec<(UsageEntry, Option<DedupeKey>, usize)> = Vec::new();
    // Keys of entries kept from this file; merged into `seen` after a clean read.
    let mut pending: HashSet<DedupeKey> = HashSet::new();

    // Line number of each record, so the OMP walk can skip the messages Pi
    // reported from the same file.
    let mut line_no = 0usize;
    while let Some(line) = lines.next_line().await? {
        line_no += 1;
        if line.trim().is_empty() {
            continue;
        }

        // Only OMP writes `model_usage` records and message providers; the Pi
        // loader reads exactly what it always did.
        let meta = if tool == "omp" {
            OmpMeta::parse(&line)
        } else {
            OmpMeta::default()
        };
        let entry: PiEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            // A `model_usage` record whose other fields Pi's schema rejects
            // still records its auxiliary call.
            Err(_) if meta.entry_type.as_deref() == Some("model_usage") => PiEntry {
                id: meta.id.clone(),
                timestamp: meta.timestamp.clone(),
                message: None,
            },
            Err(_) => continue,
        };
        let timestamp = entry
            .timestamp
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| ISOTimestamp::new(dt.to_utc()));

        let Some(timestamp) = timestamp else {
            continue;
        };

        for ModelCall {
            kind,
            provider,
            model,
            usage,
        } in model_calls(&entry, &meta, !skip_message_lines.contains(&line_no))
        {
            // Skip zero-token entries
            if usage.input == 0 && usage.output == 0 {
                continue;
            }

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
            if let Some(k) = &key
                && (seen.contains(k) || !pending.insert(k.clone()))
            {
                continue;
            }

            let model_name = model_name(tool, provider.as_deref(), model);

            parsed.push((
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
                key,
                line_no,
            ));
        }
    }

    Ok((parsed, pending))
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
            &HashSet::new(),
            &HashSet::new(),
        )
        .await
        .unwrap()
        .0
        .into_iter()
        .map(|(entry, _, _)| entry)
        .collect::<Vec<_>>();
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
            &HashSet::new(),
            &HashSet::new(),
        )
        .await
        .unwrap()
        .0
        .into_iter()
        .map(|(entry, _, _)| entry)
        .collect::<Vec<_>>();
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
            &HashSet::new(),
            &HashSet::new(),
        )
        .await
        .unwrap()
        .0
        .into_iter()
        .map(|(entry, _, _)| entry)
        .collect::<Vec<_>>();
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
            copy_positions: false,
            copy_ledger: None,
            copy_filter: None,
        }
    }

    fn omp_loader(sessions_dir: PathBuf) -> OmpDataLoader {
        OmpDataLoader {
            sessions_dir,
            copy_ledger: None,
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
        hash_json(raw)
    }

    #[test]
    fn test_raw_hash_matches_master() {
        let big = |a: &str, b: &str| format!(r#"{{"a":{a},"b":[1,{b}]}}"#);
        let (x, y) = ("18446744073709551616", "18446744073709551617");
        // Key order and whitespace do not matter, big integers included.
        assert_eq!(
            raw_hash(&big(x, y)),
            raw_hash(&format!(r#"{{ "b" : [ 1 , {y} ] , "a" : {x} }}"#))
        );
        // As on master, big integers are compared as a sorted set of literals:
        // swapping two between fields is not told apart ...
        assert_eq!(raw_hash(&big(x, y)), raw_hash(&big(y, x)));
        // ... and neither is an overwritten one moving to another key.
        assert_eq!(
            raw_hash(&format!(r#"{{"x":{x},"x":0,"y":0}}"#)),
            raw_hash(&format!(r#"{{"x":0,"y":{x},"y":0}}"#))
        );
        // A big integer is not the string holding the same digits.
        assert_ne!(
            raw_hash(&format!(r#"{{"a":{x}}}"#)),
            raw_hash(&format!(r#"{{"a":"{x}"}}"#))
        );
        // Re-serialized ordinary numbers still match.
        assert_eq!(raw_hash(r#"[2.5e3,10]"#), raw_hash(r#"[2500.0,10]"#));
        assert_eq!(raw_hash(r#"{"a":1e400}"#), None);
        // A repeated key keeps its last value, as serde_json's `Value` does.
        assert_eq!(raw_hash(r#"{"x":1,"x":2}"#), raw_hash(r#"{"x":2}"#));
        // An overwritten big integer still counts.
        assert_ne!(
            raw_hash(&format!(r#"{{"x":{x},"x":0}}"#)),
            raw_hash(&format!(r#"{{"x":{y},"x":0}}"#))
        );
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(raw_hash(&deep), None);
    }

    #[tokio::test]
    async fn test_pi_copy_identity_matches_master() {
        // Master counts these once (same last values, same big-integer
        // literals); so does this loader.
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let big = "18446744073709551616";
        let line = |fields: &str| {
            format!(
                r#"{{"id":"a1","timestamp":"2025-01-01T10:00:00Z","message":{{"role":"assistant","model":"m",{fields},"usage":{{"input":10,"output":1}}}}}}"#
            )
        };
        write_lines(
            &sessions.join("p1").join("s1.jsonl"),
            &[line(&format!(r#""x":{big},"x":0,"y":0"#))],
        );
        write_lines(
            &sessions.join("p2").join("s2.jsonl"),
            &[line(&format!(r#""x":0,"y":{big},"y":0"#))],
        );
        assert_eq!(load_all(sessions).await.len(), 1);
    }

    #[tokio::test]
    async fn test_pi_schema_matches_master() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[
                // Repeated keys in fields Pi never read.
                r#"{"type":7,"type":null,"id":"a","timestamp":"2026-12-01T10:00:00Z","message":{"role":"assistant","provider":"x","provider":"y","model":"m","usage":{"input":10,"output":1}}}"#.to_string(),
                // A message written as an array deserializes positionally.
                r#"{"id":"b","timestamp":"2026-12-01T10:01:00Z","message":["assistant","m",{"input":5,"output":1}]}"#.to_string(),
            ],
        );
        let pi = load_all(sessions.clone()).await;
        assert_eq!(models(&pi), ["[pi] m", "[pi] m"]);
        // OMP reads the provider too; a repeated key keeps its last value.
        let omp = collect_ok(omp_loader(sessions.clone()).load_entries()).await;
        assert_eq!(models(&omp), ["[omp] y/m", "[omp] m"]);
    }

    #[tokio::test]
    async fn test_model_usage_tag_without_usage_falls_back_to_message() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[r#"{"type":"model_usage","timestamp":"2026-12-01T10:00:00Z","message":{"role":"assistant","model":"m","usage":{"input":10,"output":1}}}"#.to_string()],
        );
        assert_eq!(load_all(sessions.clone()).await.len(), 1);
        assert_eq!(
            collect_ok(omp_loader(sessions).load_entries()).await.len(),
            1
        );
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
    async fn test_same_root_messages_count_under_pi() {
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
        let resolve = || {
            resolve_overlap(
                pi_loader(pi_agent.join("sessions")),
                omp_loader(omp_agent.join("sessions")),
            )
        };

        let resolved = resolve();
        assert!(resolved.note.is_some());
        // Pi counts the messages as `ccstat pi` does; OMP adds its model_usage record.
        let all = load_resolved(&resolved).await;
        assert_eq!(input_sum(&all), 110);
        let mut names = models(&all);
        names.sort();
        assert_eq!(names, ["[omp] anthropic/m", "[pi] gpt-4o", "[pi] m"]);

        // Pi's report failed: OMP counts the messages instead.
        let resolved = resolve();
        let _ = collect_ok(resolved.pi.load_entries()).await;
        let omp = collect_ok(resolved.omp.load_entries()).await;
        assert_eq!(input_sum(&omp), 110);
        assert!(models(&omp).iter().all(|m| m.starts_with("[omp]")));
    }

    /// `all` for the resolved loaders, as `main` runs it: Pi to completion,
    /// commit Pi's copies (its report succeeded), then OMP.
    async fn load_resolved(resolved: &ResolvedLoaders) -> Vec<UsageEntry> {
        let mut all = collect_ok(resolved.pi.load_entries()).await;
        resolved.copies.commit();
        all.extend(collect_ok(resolved.omp.load_entries()).await);
        all
    }

    fn input_sum(entries: &[UsageEntry]) -> u64 {
        entries.iter().map(|e| e.tokens.input_tokens).sum()
    }

    #[tokio::test]
    async fn test_nested_roots_count_what_each_loader_would() {
        // Inner root at outer depth 1, 2 and 3, in both directions.
        for depth in 1..=3 {
            for omp_inside_pi in [true, false] {
                let dir = TempDir::new().unwrap();
                let (outer, _) = agent_dirs(dir.path());
                let mut inner = outer.clone();
                for i in 1..depth {
                    inner = inner.join(format!("d{i}"));
                }
                let inner = inner.join("sessions");
                let ctx = format!("depth={depth} omp_inside_pi={omp_inside_pi}");
                write_lines(
                    &outer.join("proj").join("s.jsonl"),
                    &[entry_with_id("o1", "2026-12-01T10:00:00Z", 10)],
                );
                // In an inner project, with an OMP auxiliary record.
                write_lines(
                    &inner.join("p2").join("s.jsonl"),
                    &[
                        entry_with_id("i1", "2026-12-01T10:00:00Z", 20),
                        r#"{"type":"model_usage","id":"u","timestamp":"2026-12-01T10:00:00Z","model":"gpt-4o","usage":{"input":100,"output":1}}"#.to_string(),
                    ],
                );
                // Directly inside the inner root.
                write_lines(
                    &inner.join("stray.jsonl"),
                    &[entry_with_id("r1", "2026-12-01T10:00:00Z", 40)],
                );
                // The same entry copied into the outer root and an inner project.
                let copy = entry_with_id("c1", "2026-12-01T11:00:00Z", 1000);
                write_lines(
                    &outer.join("aa").join("s.jsonl"),
                    std::slice::from_ref(&copy),
                );
                write_lines(&inner.join("zz").join("s.jsonl"), &[copy]);

                let (pi, omp) = if omp_inside_pi {
                    (pi_loader(outer.clone()), omp_loader(inner.clone()))
                } else {
                    (pi_loader(inner.clone()), omp_loader(outer.clone()))
                };
                let resolved = resolve_overlap(pi, omp);
                assert!(resolved.note.is_some(), "{ctx}");
                let all = load_resolved(&resolved).await;
                // o1, i1, the model_usage record, r1 and one copy. Every file
                // lies inside the outer root, so `all` counts what the OMP
                // loader would count on its own when it reads the outer root,
                // and Pi's view plus OMP's model_usage when OMP is inside.
                assert_eq!(
                    input_sum(&all),
                    10 + 20 + 100 + 40 + 1000,
                    "{ctx}: {:?}",
                    models(&all)
                );
                // Pi's messages keep Pi's labels and projects, exactly as
                // `ccstat pi` reports them, whichever root is inside.
                let key = |e: &UsageEntry| {
                    (
                        e.project.clone(),
                        e.tokens.input_tokens,
                        e.model.as_str().to_string(),
                    )
                };
                let pi_root = if omp_inside_pi { &outer } else { &inner };
                let mut pi_alone: Vec<_> = collect_ok(pi_loader(pi_root.clone()).load_entries())
                    .await
                    .iter()
                    .map(key)
                    .collect();
                let mut pi_in_all: Vec<_> = all
                    .iter()
                    .filter(|e| e.model.as_str().starts_with("[pi]"))
                    .map(key)
                    .collect();
                pi_alone.sort();
                pi_in_all.sort();
                assert_eq!(pi_in_all, pi_alone, "{ctx}");
            }
        }
    }

    #[tokio::test]
    async fn test_separate_or_missing_roots_are_untouched() {
        let dir = TempDir::new().unwrap();
        let (pi, omp) = agent_dirs(dir.path());
        let resolved = resolve_overlap(pi_loader(pi), omp_loader(omp));
        assert!(resolved.note.is_none());
        // Copy detection is report-wide, so separate roots share it too.
        assert!(resolved.pi.copy_ledger.is_some() && resolved.omp.copy_ledger.is_some());
        // Disjoint roots: only copy keys are matched, not file positions.
        assert!(!resolved.pi.copy_positions);

        let missing = dir.path().join("missing");
        let resolved = resolve_overlap(pi_loader(missing.clone()), omp_loader(missing));
        assert!(resolved.note.is_none());
        // No OMP root: no copy detection at all.
        assert!(resolved.pi.copy_ledger.is_none() && resolved.omp.copy_ledger.is_none());
    }

    fn copy_line(input: u64) -> String {
        format!(
            r#"{{"id":"a","timestamp":"2026-12-01T10:00:00Z","message":{{"role":"assistant","model":"m","usage":{{"input":{input},"cost":{{"total":0.01}}}}}}}}"#
        )
    }

    #[tokio::test]
    async fn test_copy_across_separate_roots_counts_once() {
        let dir = TempDir::new().unwrap();
        let (pi, omp) = agent_dirs(dir.path());
        write_lines(&pi.join("p").join("s.jsonl"), &[copy_line(10)]);
        write_lines(&omp.join("q").join("s.jsonl"), &[copy_line(10)]);
        let resolved = resolve_overlap(pi_loader(pi), omp_loader(omp));
        let all = load_resolved(&resolved).await;
        assert_eq!(input_sum(&all), 10, "{:?}", models(&all));
        assert!(models(&all)[0].starts_with("[pi]"));
    }

    /// `all` with a report filter, as `main` runs it: Pi stages only what the
    /// filter keeps, and its copies are committed only if `pi_report_ok`.
    async fn filtered_all(
        resolved: ResolvedLoaders,
        filter: &UsageFilter,
        pi_report_ok: bool,
    ) -> Vec<UsageEntry> {
        let mut all = Vec::new();
        let mut pi = resolved.pi;
        pi.stage_copies_matching(filter.clone());
        let pi_entries = collect_ok(pi.load_entries()).await;
        if pi_report_ok {
            all.extend(pi_entries.into_iter().filter(|e| filter.matches(e)));
            resolved.copies.commit();
        }
        all.extend(
            collect_ok(resolved.omp.load_entries())
                .await
                .into_iter()
                .filter(|e| filter.matches(e)),
        );
        all
    }

    #[tokio::test]
    async fn test_failed_pi_report_does_not_hide_omp_copy() {
        let dir = TempDir::new().unwrap();
        let (pi, _) = agent_dirs(dir.path());
        let omp = pi.join("nested").join("sessions");
        write_lines(&pi.join("p").join("s.jsonl"), &[copy_line(10)]);
        write_lines(&omp.join("q").join("s.jsonl"), &[copy_line(10)]);
        let all_filter = UsageFilter::new();

        let resolved = resolve_overlap(pi_loader(pi.clone()), omp_loader(omp.clone()));
        let all = filtered_all(resolved, &all_filter, false).await;
        assert_eq!(
            input_sum(&all),
            10,
            "OMP's copy counts when Pi's report failed"
        );
        assert!(models(&all)[0].starts_with("[omp]"));

        let resolved = resolve_overlap(pi_loader(pi), omp_loader(omp));
        let all = filtered_all(resolved, &all_filter, true).await;
        assert_eq!(input_sum(&all), 10, "counted once, under Pi");
        assert!(models(&all)[0].starts_with("[pi]"));
    }

    #[tokio::test]
    async fn test_filtered_out_pi_copy_does_not_hide_omp_copy() {
        for nested in [true, false] {
            let dir = TempDir::new().unwrap();
            let (pi, separate_omp) = agent_dirs(dir.path());
            let omp = if nested {
                pi.join("nested").join("sessions")
            } else {
                separate_omp
            };
            write_lines(&pi.join("alpha").join("s.jsonl"), &[copy_line(10)]);
            write_lines(&omp.join("beta").join("s.jsonl"), &[copy_line(10)]);
            let beta = UsageFilter::new().with_project("beta".to_string());

            let omp_alone: u64 = collect_ok(omp_loader(omp.clone()).load_entries())
                .await
                .iter()
                .filter(|e| beta.matches(e))
                .map(|e| e.tokens.input_tokens)
                .sum();
            assert_eq!(omp_alone, 10);
            let all =
                filtered_all(resolve_overlap(pi_loader(pi), omp_loader(omp)), &beta, true).await;
            assert_eq!(input_sum(&all), omp_alone, "nested={nested}");
        }
    }

    #[tokio::test]
    async fn test_model_usage_line_with_message_counts_both() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let line = |aux: &str| {
            format!(
                r#"{{"type":"model_usage","timestamp":"2026-12-01T10:00:00Z","usage":{aux},"message":{{"role":"assistant","usage":{{"input":10}}}}}}"#
            )
        };
        write_lines(&sessions.join("p").join("s.jsonl"), &[line("{}")]);
        assert_eq!(input_sum(&load_all(sessions.clone()).await), 10);
        // An empty auxiliary usage does not hide the assistant call.
        let omp = collect_ok(omp_loader(sessions.clone()).load_entries()).await;
        assert_eq!(input_sum(&omp), 10);

        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[line(r#"{"input":2}"#)],
        );
        assert_eq!(input_sum(&load_all(sessions.clone()).await), 10);
        // Each call is counted on its own.
        let omp = collect_ok(omp_loader(sessions).load_entries()).await;
        assert_eq!(input_sum(&omp), 12, "{:?}", models(&omp));
    }

    #[tokio::test]
    async fn test_odd_omp_field_keeps_other_omp_metadata() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        write_lines(
            &sessions.join("p").join("s.jsonl"),
            &[r#"{"type":"message","usage":"n/a","timestamp":"2026-12-01T10:00:00Z","message":{"role":"assistant","provider":"github-copilot","model":"gpt-4o","usage":{"input":3}}}"#.to_string()],
        );
        let omp = collect_ok(omp_loader(sessions).load_entries()).await;
        assert_eq!(models(&omp), ["[omp] github-copilot/gpt-4o"]);
    }

    #[tokio::test]
    async fn test_model_usage_with_odd_message_keeps_aux_call() {
        let dir = TempDir::new().unwrap();
        let sessions = dir.path().join("sessions");
        let rec = r#"{"type":"model_usage","id":"u","timestamp":"2026-12-01T10:00:00Z","model":"m","usage":{"input":4},"message":"note"}"#;
        write_lines(&sessions.join("p").join("s.jsonl"), &[rec.to_string()]);
        // Copied into another file: still counted once, by its id.
        write_lines(&sessions.join("q").join("s.jsonl"), &[rec.to_string()]);
        assert!(load_all(sessions.clone()).await.is_empty());
        let omp = collect_ok(omp_loader(sessions).load_entries()).await;
        assert_eq!(input_sum(&omp), 4, "{:?}", models(&omp));
    }

    /// A project filter that Pi and OMP see differently (nested roots give one
    /// file two projects): `all` counts what each loader alone counts for it.
    #[tokio::test]
    async fn test_project_filter_with_nested_roots_loses_nothing() {
        for omp_inside_pi in [true, false] {
            let dir = TempDir::new().unwrap();
            // Outer root `logs`, inner root `logs/archive/sessions`; the file
            // is `web` to the inner loader and `archive` to the outer one.
            let outer = dir.path().join("logs");
            let inner = outer.join("archive").join("sessions");
            write_lines(&inner.join("web").join("s.jsonl"), &[copy_line(10)]);
            let id_less = r#"{"timestamp":"2026-12-01T10:05:00Z","message":{"role":"assistant","model":"m","usage":{"input":5,"cost":{"total":0.01}}}}"#;
            write_lines(&inner.join("web").join("t.jsonl"), &[id_less.to_string()]);
            let (pi, omp) = if omp_inside_pi {
                (outer.clone(), inner.clone())
            } else {
                (inner.clone(), outer.clone())
            };
            for project in ["archive", "web"] {
                let ctx = format!("omp_inside_pi={omp_inside_pi} project={project}");
                let filter = UsageFilter::new().with_project(project.to_string());
                let alone = |entries: Vec<UsageEntry>| -> u64 {
                    input_sum(
                        &entries
                            .into_iter()
                            .filter(|e| filter.matches(e))
                            .collect::<Vec<_>>(),
                    )
                };
                let pi_alone = alone(collect_ok(pi_loader(pi.clone()).load_entries()).await);
                let omp_alone = alone(collect_ok(omp_loader(omp.clone()).load_entries()).await);
                let all = filtered_all(
                    resolve_overlap(pi_loader(pi.clone()), omp_loader(omp.clone())),
                    &filter,
                    true,
                )
                .await;
                // One loader sees the project, the other does not.
                assert_eq!(pi_alone.max(omp_alone), 15, "{ctx}");
                assert_eq!(pi_alone.min(omp_alone), 0, "{ctx}");
                assert_eq!(input_sum(&all), 15, "{ctx}: {:?}", models(&all));
            }
            // Unfiltered: each message counts once, under Pi, the id-less one included.
            let all = load_resolved(&resolve_overlap(pi_loader(pi), omp_loader(omp))).await;
            assert_eq!(input_sum(&all), 15);
            assert!(models(&all).iter().all(|m| m.starts_with("[pi]")));
        }
    }

    /// OMP failing (its report fails) never takes Pi's messages with it.
    #[tokio::test]
    async fn test_omp_inside_pi_messages_count_under_pi() {
        let dir = TempDir::new().unwrap();
        let (pi, _) = agent_dirs(dir.path());
        let omp = pi.join("nested").join("sessions");
        write_lines(
            &omp.join("q").join("s.jsonl"),
            &[
                copy_line(10),
                r#"{"type":"model_usage","timestamp":"2026-12-01T10:00:00Z","model":"m","usage":{"input":3}}"#.to_string(),
            ],
        );
        let resolved = resolve_overlap(pi_loader(pi), omp_loader(omp));
        let pi_entries = collect_ok(resolved.pi.load_entries()).await;
        assert_eq!(input_sum(&pi_entries), 10);
        resolved.copies.commit();
        // OMP adds only its model_usage record.
        let omp_entries = collect_ok(resolved.omp.load_entries()).await;
        assert_eq!(input_sum(&omp_entries), 3, "{:?}", models(&omp_entries));
    }
}
