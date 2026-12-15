//! Direct Claude OAuth usage and offline 5-hour local billing-block quota adapter.

use crate::config::ClaudeQuotaConfig;
use crate::provider::{ProviderFetchOutcome, QuotaProvider, RawQuotaBucket};
use crate::providers::zai::redact_secrets;
use crate::types::{ProviderQuotaError, QuotaProviderKind};
use async_trait::async_trait;
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration as StdDuration, SystemTime};
use walkdir::WalkDir;

const CLAUDE_OAUTH_SOURCE: &str = "claude_oauth_api";
const CLAUDE_LOCAL_BLOCK_SOURCE: &str = "claude_local_5h_block_estimate";
const CLAUDE_BETA_HEADER: &str = "oauth-2025-04-20";
const CLAUDE_USER_AGENT: &str = "claude-code/2.1.0";

type EnvLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/// Collects Claude usage windows from Anthropic OAuth `/api/oauth/usage` or local 5h blocks.
#[derive(Clone)]
pub struct ClaudeQuotaProvider {
    config: ClaudeQuotaConfig,
    client: reqwest::Client,
    env_lookup: EnvLookup,
    clock: Clock,
    home_dir: Option<PathBuf>,
}

impl std::fmt::Debug for ClaudeQuotaProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeQuotaProvider")
            .field("config", &self.config)
            .finish()
    }
}

impl ClaudeQuotaProvider {
    /// Create a Claude quota provider using the process environment and system clock.
    pub fn new(config: ClaudeQuotaConfig) -> Self {
        Self::with_env_and_clock(config, |key| std::env::var(key).ok(), Utc::now)
    }

    /// Create a Claude quota provider with custom env lookup and clock (ideal for tests).
    pub fn with_env_and_clock<E, C>(config: ClaudeQuotaConfig, env_lookup: E, clock: C) -> Self
    where
        E: Fn(&str) -> Option<String> + Send + Sync + 'static,
        C: Fn() -> DateTime<Utc> + Send + Sync + 'static,
    {
        Self {
            config,
            client: reqwest::Client::new(),
            env_lookup: Arc::new(env_lookup),
            clock: Arc::new(clock),
            home_dir: dirs::home_dir(),
        }
    }

    /// Override the home directory used for auto-discovery (ideal for tests).
    pub fn with_home_dir(mut self, home: Option<PathBuf>) -> Self {
        self.home_dir = home;
        self
    }

    fn lookup_non_empty_env(&self, name: &str) -> Option<String> {
        (self.env_lookup)(name)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    fn should_attempt_oauth(&self) -> bool {
        self.config.use_oauth_api
            || self
                .config
                .oauth_token
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self
                .config
                .oauth_token_env
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    fn resolve_oauth_token(&self) -> Result<String, ProviderQuotaError> {
        let provider_name = QuotaProviderKind::Claude.as_str().to_string();
        let inline_token = self
            .config
            .oauth_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if let Some(env_name) = self
            .config
            .oauth_token_env
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(token) = self.lookup_non_empty_env(env_name).or(inline_token) {
                return Ok(token);
            }
            return Err(ProviderQuotaError {
                provider: provider_name,
                message: format!("Claude OAuth token env var `{env_name}` is not set"),
                retryable: false,
            });
        }

        if let Some(token) = inline_token {
            return Ok(token);
        }

        if let Some(token) = self.lookup_non_empty_env("CLAUDE_CODE_OAUTH_TOKEN") {
            return Ok(token);
        }

        let creds_path = self
            .config
            .credentials_path
            .clone()
            .or_else(|| dirs::home_dir().map(|h| h.join(".claude").join(".credentials.json")));

        if let Some(path) = creds_path
            && let Some(token) = read_oauth_token_from_credentials(&path)
        {
            return Ok(token);
        }

        Err(ProviderQuotaError {
            provider: provider_name,
            message: "Claude OAuth token not configured or found in credentials".to_string(),
            retryable: false,
        })
    }

    async fn fetch_oauth_direct(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
        let provider_name = QuotaProviderKind::Claude.as_str().to_string();
        let token = self.resolve_oauth_token()?;
        let timeout = StdDuration::from_secs(self.config.timeout_secs.max(1));

        let response = self
            .client
            .get(self.config.oauth_usage_url.trim())
            .bearer_auth(&token)
            .header("anthropic-beta", CLAUDE_BETA_HEADER)
            .header(reqwest::header::USER_AGENT, CLAUDE_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json")
            .timeout(timeout)
            .send()
            .await
            .map_err(|err| ProviderQuotaError {
                provider: provider_name.clone(),
                message: format!(
                    "Claude OAuth usage request failed: {}",
                    redact_secrets(&err.to_string(), &[&token])
                ),
                retryable: true,
            })?;

        let status = response.status();
        let body = response.text().await.map_err(|err| ProviderQuotaError {
            provider: provider_name.clone(),
            message: format!(
                "Failed to read Claude OAuth usage response: {}",
                redact_secrets(&err.to_string(), &[&token])
            ),
            retryable: true,
        })?;

        if !status.is_success() {
            let snippet = redact_secrets(&body, &[&token]);
            let retryable =
                status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
            let message = if snippet.is_empty() {
                format!("Claude OAuth usage API returned HTTP {status}")
            } else {
                format!("Claude OAuth usage API returned HTTP {status}: {snippet}")
            };
            return Err(ProviderQuotaError {
                provider: provider_name,
                message,
                retryable,
            });
        }

        parse_claude_oauth_usage_json(
            &body,
            &provider_name,
            "default",
            None,
            None,
            CLAUDE_OAUTH_SOURCE,
            now,
            Some(&token),
        )
    }

    fn resolve_claude_dirs(&self) -> (Vec<PathBuf>, bool) {
        if !self.config.claude_data_dirs.is_empty() {
            return (
                self.config
                    .claude_data_dirs
                    .iter()
                    .filter(|p| p.exists())
                    .cloned()
                    .collect(),
                true,
            );
        }

        let env_data_path = self.lookup_non_empty_env("CLAUDE_DATA_PATH");
        (
            discover_direct_claude_dirs(self.home_dir.as_deref(), env_data_path.as_deref()),
            false,
        )
    }

    async fn fetch_local_5h_fallback(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
        let (dirs_found, explicit_dirs) = self.resolve_claude_dirs();
        tracing::debug!(
            dirs = ?dirs_found,
            explicit = explicit_dirs,
            "Claude direct-plan 5h estimate log roots"
        );
        if dirs_found.is_empty() {
            return Ok(Vec::new());
        }
        let token_limit = self.config.estimated_block_token_limit.max(1);

        tokio::task::spawn_blocking(move || {
            scan_local_claude_5h_block(&dirs_found, explicit_dirs, token_limit, now)
        })
        .await
        .map_err(|err| ProviderQuotaError {
            provider: QuotaProviderKind::Claude.as_str().to_string(),
            message: format!("Claude local 5h block scan task failed: {err}"),
            retryable: true,
        })
    }
}

#[async_trait]
impl QuotaProvider for ClaudeQuotaProvider {
    fn kind(&self) -> QuotaProviderKind {
        QuotaProviderKind::Claude
    }

    async fn fetch(&self) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
        let outcome = self.fetch_with_errors().await;
        if outcome.buckets.is_empty()
            && let Some(err) = outcome.errors.into_iter().next()
        {
            return Err(err);
        }
        Ok(outcome.buckets)
    }

    async fn fetch_with_errors(&self) -> ProviderFetchOutcome {
        let now = (self.clock)();
        let mut outcome = ProviderFetchOutcome::default();

        if self.should_attempt_oauth() {
            match self.fetch_oauth_direct(now).await {
                Ok(buckets) => {
                    outcome.buckets = buckets;
                    return outcome;
                }
                Err(err) => {
                    outcome.errors.push(err);
                }
            }
        }

        if self.config.fallback_local_blocks {
            match self.fetch_local_5h_fallback(now).await {
                Ok(buckets) => outcome.buckets.extend(buckets),
                Err(err) => outcome.errors.push(err),
            }
        }

        outcome
    }
}

/// Whether a Claude data root holds sessions routed through a CLIProxyAPI hub
/// (for example T3 Code's `~/.t3/claude-cliproxyapi` provider instance).
///
/// Those requests are billed to the hub's accounts (reported by the `cliproxy`
/// provider as `cpa:<account>` buckets), not to the local direct Claude plan, so
/// they must never count toward the direct-plan 5h block estimate.
pub fn is_proxied_claude_root(path: &Path) -> bool {
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(|segment| segment.to_ascii_lowercase().contains("cliproxy"))
    })
}

/// Discover Claude data roots that reflect usage of the *direct* Claude login.
///
/// Spend reports (`ccstat-provider-claude`) intentionally include proxied roots;
/// the direct-plan quota estimate intentionally excludes them.
pub fn discover_direct_claude_dirs(
    home: Option<&Path>,
    env_data_path: Option<&str>,
) -> Vec<PathBuf> {
    let mut dirs_found = Vec::new();
    let push_direct = |dirs: &mut Vec<PathBuf>, path: PathBuf| {
        if path.exists() && !is_proxied_claude_root(&path) {
            push_unique_dir(dirs, path);
        }
    };

    if let Some(custom) = env_data_path.map(str::trim).filter(|s| !s.is_empty()) {
        push_direct(&mut dirs_found, PathBuf::from(custom));
    }

    if let Some(home) = home {
        push_direct(&mut dirs_found, home.join(".claude"));
        #[cfg(target_os = "macos")]
        push_direct(
            &mut dirs_found,
            home.join("Library/Application Support/Claude"),
        );
        #[cfg(target_os = "linux")]
        push_direct(&mut dirs_found, home.join(".config/Claude"));
    }

    #[cfg(target_os = "linux")]
    if let Some(cfg_dir) = dirs::config_dir() {
        push_direct(&mut dirs_found, cfg_dir.join("Claude"));
    }

    dirs_found
}

fn push_unique_dir(dirs: &mut Vec<PathBuf>, candidate: PathBuf) {
    let canonical = std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
    if !dirs.iter().any(|existing| {
        std::fs::canonicalize(existing).unwrap_or_else(|_| existing.clone()) == canonical
    }) {
        dirs.push(candidate);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialsRoot {
    #[serde(default)]
    claude_ai_oauth: Option<CredentialsTokenBlock>,
    #[serde(default)]
    oauth: Option<CredentialsTokenBlock>,
    #[serde(default, alias = "access_token")]
    access_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialsTokenBlock {
    #[serde(default, alias = "access_token")]
    access_token: Option<String>,
}

fn read_oauth_token_from_credentials(path: &Path) -> Option<String> {
    let contents = std::fs::read_to_string(path).ok()?;
    let parsed: CredentialsRoot = serde_json::from_str(&contents).ok()?;
    parsed
        .claude_ai_oauth
        .and_then(|b| b.access_token)
        .or_else(|| parsed.oauth.and_then(|b| b.access_token))
        .or(parsed.access_token)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
struct ClaudeOAuthUsageResponse {
    #[serde(default)]
    five_hour: Option<ClaudeWindowUsage>,
    #[serde(default)]
    seven_day: Option<ClaudeWindowUsage>,
    #[serde(default)]
    seven_day_sonnet: Option<ClaudeWindowUsage>,
    #[serde(default)]
    seven_day_opus: Option<ClaudeWindowUsage>,
    #[serde(default)]
    extra_usage: Option<ClaudeExtraUsage>,
}

#[derive(Deserialize)]
struct ClaudeWindowUsage {
    #[serde(default)]
    utilization: Option<f64>,
    #[serde(default)]
    resets_at: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeExtraUsage {
    #[serde(default)]
    is_enabled: Option<bool>,
    #[serde(default)]
    monthly_limit: Option<f64>,
    #[serde(default)]
    used_credits: Option<f64>,
}

/// Parse Anthropic OAuth `/api/oauth/usage` JSON into normalized [`RawQuotaBucket`] entries.
#[allow(clippy::too_many_arguments)]
pub fn parse_claude_oauth_usage_json(
    body: &str,
    provider: &str,
    account: &str,
    group: Option<&str>,
    plan_type: Option<&str>,
    source: &str,
    now: DateTime<Utc>,
    secret_to_redact: Option<&str>,
) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
    let secrets: Vec<&str> = secret_to_redact.into_iter().collect();
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(ProviderQuotaError {
            provider: provider.to_string(),
            message: "Claude OAuth usage API returned empty body".to_string(),
            retryable: true,
        });
    }

    let parsed: ClaudeOAuthUsageResponse =
        serde_json::from_str(trimmed).map_err(|err| ProviderQuotaError {
            provider: provider.to_string(),
            message: format!(
                "Failed to parse Claude OAuth usage JSON: {}",
                redact_secrets(&err.to_string(), &secrets)
            ),
            retryable: false,
        })?;

    let extra_balance = parsed.extra_usage.and_then(|extra| {
        if extra.is_enabled == Some(true)
            && let (Some(limit), Some(used)) = (extra.monthly_limit, extra.used_credits)
            && limit.is_finite()
            && used.is_finite()
        {
            Some((limit - used).max(0.0))
        } else {
            None
        }
    });

    let base_group = group
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let plan = plan_type
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let specs = [
        ("5h", "5h", Some(300u64), None, parsed.five_hour, true),
        ("7d", "7d", Some(10_080u64), None, parsed.seven_day, true),
        (
            "7d-sonnet",
            "7d",
            Some(10_080u64),
            Some("sonnet"),
            parsed.seven_day_sonnet,
            false,
        ),
        (
            "7d-opus",
            "7d",
            Some(10_080u64),
            Some("opus"),
            parsed.seven_day_opus,
            false,
        ),
    ];

    let mut buckets = Vec::new();
    for (id_suffix, window_label, window_minutes, model_tag, maybe_win, attach_extra) in specs {
        let Some(win) = maybe_win else {
            continue;
        };
        let used_pct = win
            .utilization
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let resets_at = win
            .resets_at
            .as_deref()
            .and_then(|ts| DateTime::parse_from_rfc3339(ts).ok())
            .map(|dt| dt.with_timezone(&Utc));

        let bucket_group = match (base_group.as_deref(), model_tag) {
            (Some(g), Some(tag)) => Some(format!("{g} · {tag}")),
            (Some(g), None) => Some(g.to_string()),
            (None, Some(tag)) => Some(tag.to_string()),
            (None, None) => None,
        };

        buckets.push(RawQuotaBucket {
            id: format!("{provider}:{account}:{id_suffix}"),
            provider: provider.to_string(),
            account: account.to_string(),
            group: bucket_group,
            window_label: window_label.to_string(),
            window_minutes,
            used_pct,
            resets_at,
            credits_balance: if attach_extra { extra_balance } else { None },
            plan_type: plan.clone(),
            source: source.to_string(),
            observed_at: now,
        });
    }

    Ok(buckets)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeJsonlLine {
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(rename = "type", default)]
    entry_type: Option<String>,
    #[serde(default)]
    is_api_error_message: Option<bool>,
    #[serde(default, alias = "request_id")]
    request_id: Option<String>,
    #[serde(default)]
    message: Option<ClaudeJsonlMessage>,
}

#[derive(Deserialize)]
struct ClaudeJsonlMessage {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    usage: Option<ClaudeJsonlUsage>,
}

#[derive(Deserialize)]
struct ClaudeJsonlUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

impl ClaudeJsonlUsage {
    fn total(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_creation_input_tokens)
            .saturating_add(self.cache_read_input_tokens)
    }
}

fn truncate_to_hour(dt: DateTime<Utc>) -> DateTime<Utc> {
    let secs = dt.timestamp().div_euclid(3600) * 3600;
    Utc.timestamp_opt(secs, 0).single().unwrap_or(dt)
}

/// Scan local Claude JSONL logs to estimate utilization of the active 5-hour billing block.
pub fn scan_local_claude_5h_block(
    dirs: &[PathBuf],
    explicit_dirs: bool,
    estimated_block_token_limit: u64,
    now: DateTime<Utc>,
) -> Vec<RawQuotaBucket> {
    let cutoff = SystemTime::from(now - Duration::hours(24));
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();

    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if !explicit_dirs && mtime < cutoff {
                continue;
            }
            files.push((mtime, path.to_path_buf()));
        }
    }

    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    files.truncate(if explicit_dirs { 50 } else { 100 });

    let mut seen_ids: HashSet<(String, String)> = HashSet::new();
    let mut events: Vec<(DateTime<Utc>, u64)> = Vec::new();
    let oldest_relevant = now - Duration::hours(12);

    for (_, path) in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(|l| l.ok()) {
            if !line.contains("\"usage\"") {
                continue;
            }
            let Ok(entry) = serde_json::from_str::<ClaudeJsonlLine>(&line) else {
                continue;
            };
            if entry.is_api_error_message == Some(true) {
                continue;
            }
            if let Some(ref et) = entry.entry_type
                && et != "assistant"
            {
                continue;
            }
            let Some(msg) = entry.message else {
                continue;
            };
            if let Some(ref role) = msg.role
                && role != "assistant"
            {
                continue;
            }
            let Some(usage) = msg.usage else {
                continue;
            };
            let Some(ts_str) = entry.timestamp.as_deref() else {
                continue;
            };
            let Ok(parsed_ts) = DateTime::parse_from_rfc3339(ts_str) else {
                continue;
            };
            let ts = parsed_ts.with_timezone(&Utc);
            if ts < oldest_relevant || ts > now + Duration::minutes(5) {
                continue;
            }

            if let (Some(msg_id), Some(req_id)) = (msg.id, entry.request_id)
                && !seen_ids.insert((msg_id, req_id))
            {
                continue;
            }

            let tokens = usage.total();
            if tokens > 0 {
                events.push((ts, tokens));
            }
        }
    }

    if events.is_empty() {
        return Vec::new();
    }

    events.sort_by_key(|e| e.0);

    let five_hours = Duration::hours(5);
    let mut blocks: Vec<(DateTime<Utc>, DateTime<Utc>, u64)> = Vec::new();
    for (ts, tokens) in events {
        if let Some(last) = blocks.last_mut()
            && ts < last.1
        {
            last.2 = last.2.saturating_add(tokens);
            continue;
        }
        let start = truncate_to_hour(ts);
        let end = start + five_hours;
        blocks.push((start, end, tokens));
    }

    let Some((_, block_end, active_tokens)) = blocks
        .into_iter()
        .rev()
        .find(|(start, end, _)| now >= *start && now < *end)
    else {
        return Vec::new();
    };

    let limit = estimated_block_token_limit.max(1) as f64;
    let used_pct = ((active_tokens as f64 / limit) * 100.0).clamp(0.0, 100.0);

    vec![RawQuotaBucket {
        id: "claude:local:5h".to_string(),
        provider: QuotaProviderKind::Claude.as_str().to_string(),
        account: "default".to_string(),
        group: Some("local-est".to_string()),
        window_label: "5h".to_string(),
        window_minutes: Some(300),
        used_pct,
        resets_at: Some(block_end),
        credits_balance: None,
        plan_type: Some("est".to_string()),
        source: CLAUDE_LOCAL_BLOCK_SOURCE.to_string(),
        observed_at: now,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_http_server(
        status_line: &'static str,
        body: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let n = socket.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();

            let reply = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();
            req
        });
        (format!("http://{addr}/api/oauth/usage"), handle)
    }

    #[test]
    fn test_parse_claude_oauth_usage_json_windows_and_extra_usage() {
        let payload = r#"{
          "five_hour": {
            "utilization": 37.5,
            "resets_at": "2026-12-11T10:59:59.000000+00:00"
          },
          "seven_day": {
            "utilization": 26.0,
            "resets_at": "2026-12-16T14:59:59.771647+00:00"
          },
          "seven_day_sonnet": {
            "utilization": 1.5,
            "resets_at": "2026-12-16T20:59:59.771655+00:00"
          },
          "seven_day_opus": null,
          "extra_usage": {
            "is_enabled": true,
            "monthly_limit": 100.0,
            "used_credits": 12.25
          }
        }"#;

        let now = DateTime::parse_from_rfc3339("2026-12-11T08:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let buckets = parse_claude_oauth_usage_json(
            payload,
            "claude",
            "default",
            None,
            Some("max"),
            CLAUDE_OAUTH_SOURCE,
            now,
            None,
        )
        .unwrap();

        assert_eq!(buckets.len(), 3);
        assert_eq!(buckets[0].id, "claude:default:5h");
        assert!((buckets[0].used_pct - 37.5).abs() < 1e-6);
        assert_eq!(buckets[0].credits_balance, Some(87.75));
        assert_eq!(buckets[0].plan_type.as_deref(), Some("max"));
        assert_eq!(buckets[0].source, CLAUDE_OAUTH_SOURCE);

        assert_eq!(buckets[1].id, "claude:default:7d");
        assert!((buckets[1].used_pct - 26.0).abs() < 1e-6);
        assert_eq!(buckets[1].credits_balance, Some(87.75));

        assert_eq!(buckets[2].id, "claude:default:7d-sonnet");
        assert_eq!(buckets[2].group.as_deref(), Some("sonnet"));
        assert_eq!(buckets[2].credits_balance, None);
    }

    #[tokio::test]
    async fn test_direct_oauth_mock_http_success_and_headers() {
        let now = DateTime::parse_from_rfc3339("2026-12-11T08:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let body = r#"{
          "five_hour": { "utilization": 15.0, "resets_at": "2026-12-11T10:00:00Z" },
          "seven_day": { "utilization": 42.0, "resets_at": "2026-12-17T08:00:00Z" }
        }"#
        .to_string();

        let (url, handle) = spawn_mock_http_server("200 OK", body).await;
        let token = "sk-ant-oat01-mocktoken123";
        let cfg = ClaudeQuotaConfig {
            enabled: true,
            oauth_usage_url: url,
            oauth_token_env: Some("TEST_CLAUDE_TOKEN".to_string()),
            use_oauth_api: true,
            fallback_local_blocks: false,
            ..Default::default()
        };

        let provider = ClaudeQuotaProvider::with_env_and_clock(
            cfg,
            move |k| {
                if k == "TEST_CLAUDE_TOKEN" {
                    Some(token.to_string())
                } else {
                    None
                }
            },
            move || now,
        );

        let outcome = provider.fetch_with_errors().await;
        assert!(outcome.errors.is_empty());
        assert_eq!(outcome.buckets.len(), 2);
        assert_eq!(outcome.buckets[0].source, CLAUDE_OAUTH_SOURCE);

        let req = handle.await.unwrap();
        let lower = req.to_ascii_lowercase();
        assert!(req.starts_with("GET /api/oauth/usage "));
        assert!(lower.contains(&format!("authorization: bearer {token}")));
        assert!(lower.contains("anthropic-beta: oauth-2025-04-20"));
        assert!(lower.contains("user-agent: claude-code/"));
    }

    #[tokio::test]
    async fn test_direct_oauth_error_redacts_secret_and_falls_back_to_local_5h_block() {
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 30, 0).unwrap();
        let token = "sk-ant-oat01-secretfallback999";
        let err_body = format!(r#"{{"error":"bad Bearer {token} and {token}"}}"#);
        let (url, handle) = spawn_mock_http_server("401 Unauthorized", err_body).await;

        let dir = TempDir::new().unwrap();
        let proj_dir = dir.path().join("projects").join("demo");
        std::fs::create_dir_all(&proj_dir).unwrap();
        std::fs::write(
            proj_dir.join("session.jsonl"),
            concat!(
                r#"{"type":"assistant","timestamp":"2026-12-11T10:15:00Z","requestId":"req_1","message":{"id":"msg_1","role":"assistant","usage":{"input_tokens":600000,"output_tokens":400000,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}"#,
                "\n",
                r#"{"type":"assistant","timestamp":"2026-12-11T10:15:00Z","requestId":"req_1","message":{"id":"msg_1","role":"assistant","usage":{"input_tokens":600000,"output_tokens":400000,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}"#,
                "\n"
            ),
        )
        .unwrap();

        let cfg = ClaudeQuotaConfig {
            enabled: true,
            oauth_usage_url: url,
            oauth_token: Some(token.to_string()),
            use_oauth_api: true,
            fallback_local_blocks: true,
            claude_data_dirs: vec![dir.path().to_path_buf()],
            estimated_block_token_limit: 5_000_000,
            timeout_secs: 5,
            ..Default::default()
        };

        let provider = ClaudeQuotaProvider::with_env_and_clock(cfg, |_| None, move || now);
        assert!(!format!("{provider:?}").contains(token));

        let outcome = provider.fetch_with_errors().await;
        assert_eq!(outcome.buckets.len(), 1);
        assert_eq!(outcome.buckets[0].id, "claude:local:5h");
        assert_eq!(outcome.buckets[0].source, CLAUDE_LOCAL_BLOCK_SOURCE);
        assert!((outcome.buckets[0].used_pct - 20.0).abs() < 1e-6);
        assert_eq!(
            outcome.buckets[0].resets_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 15, 0, 0).unwrap())
        );

        assert_eq!(outcome.errors.len(), 1);
        assert!(!outcome.errors[0].retryable);
        assert!(outcome.errors[0].message.contains("[REDACTED]"));
        assert!(!outcome.errors[0].message.contains(token));

        let _ = handle.await.unwrap();
    }

    /// Write one assistant usage line (deduplicated by message/request id) into `<root>/projects/demo/<file>`.
    fn write_usage_log(root: &Path, file: &str, msg_id: &str, ts: &str, input: u64, output: u64) {
        let proj_dir = root.join("projects").join("demo");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let line = format!(
            r#"{{"type":"assistant","timestamp":"{ts}","requestId":"req_{msg_id}","message":{{"id":"{msg_id}","role":"assistant","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}}}}"#
        );
        let path = proj_dir.join(file);
        let mut existing = std::fs::read_to_string(&path).unwrap_or_default();
        existing.push_str(&line);
        existing.push('\n');
        std::fs::write(path, existing).unwrap();
    }

    fn auto_discovery_cfg() -> ClaudeQuotaConfig {
        ClaudeQuotaConfig {
            enabled: true,
            use_oauth_api: false,
            fallback_local_blocks: true,
            claude_data_dirs: Vec::new(),
            estimated_block_token_limit: 5_000_000,
            ..Default::default()
        }
    }

    #[test]
    fn test_is_proxied_claude_root_detects_cliproxyapi_paths() {
        assert!(is_proxied_claude_root(Path::new(
            "/Users/x/.t3/claude-cliproxyapi"
        )));
        assert!(is_proxied_claude_root(Path::new(
            "/home/x/.t3/Claude-CLIProxyAPI/projects"
        )));
        assert!(!is_proxied_claude_root(Path::new("/Users/x/.claude")));
        assert!(!is_proxied_claude_root(Path::new(
            "/Users/x/Library/Application Support/Claude"
        )));
    }

    #[test]
    fn test_discover_direct_claude_dirs_excludes_cliproxyapi_root_and_env() {
        let home = TempDir::new().unwrap();
        let direct = home.path().join(".claude");
        let proxied = home.path().join(".t3").join("claude-cliproxyapi");
        std::fs::create_dir_all(direct.join("projects")).unwrap();
        std::fs::create_dir_all(proxied.join("projects")).unwrap();

        let found = discover_direct_claude_dirs(Some(home.path()), proxied.to_str());
        assert_eq!(found, vec![direct]);
    }

    #[tokio::test]
    async fn test_cliproxyapi_only_logs_produce_no_direct_estimate_bucket() {
        // Regression: heavy CLIProxyAPI usage pinned `claude/est` at 100% used / 0% left.
        let home = TempDir::new().unwrap();
        let proxied = home.path().join(".t3").join("claude-cliproxyapi");
        write_usage_log(
            &proxied,
            "s.jsonl",
            "m1",
            "2026-12-11T10:10:00Z",
            40_000_000,
            0,
        );
        write_usage_log(
            &proxied,
            "s.jsonl",
            "m2",
            "2026-12-11T10:40:00Z",
            40_000_000,
            0,
        );

        let now = Utc.with_ymd_and_hms(2026, 12, 11, 11, 0, 0).unwrap();
        let provider =
            ClaudeQuotaProvider::with_env_and_clock(auto_discovery_cfg(), |_| None, move || now)
                .with_home_dir(Some(home.path().to_path_buf()));

        let outcome = provider.fetch_with_errors().await;
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        assert!(
            outcome.buckets.iter().all(|b| b.id != "claude:local:5h"),
            "proxied usage must not produce a direct-plan estimate: {:?}",
            outcome.buckets
        );
    }

    #[tokio::test]
    async fn test_direct_estimate_ignores_cliproxyapi_tokens() {
        let home = TempDir::new().unwrap();
        let direct = home.path().join(".claude");
        let proxied = home.path().join(".t3").join("claude-cliproxyapi");
        write_usage_log(
            &direct,
            "d.jsonl",
            "d1",
            "2026-12-11T10:10:00Z",
            600_000,
            400_000,
        );
        write_usage_log(
            &proxied,
            "p.jsonl",
            "p1",
            "2026-12-11T10:20:00Z",
            90_000_000,
            0,
        );

        let now = Utc.with_ymd_and_hms(2026, 12, 11, 11, 0, 0).unwrap();
        let provider =
            ClaudeQuotaProvider::with_env_and_clock(auto_discovery_cfg(), |_| None, move || now)
                .with_home_dir(Some(home.path().to_path_buf()));

        let buckets = provider.fetch().await.unwrap();
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].id, "claude:local:5h");
        // 1M direct tokens / 5M limit = 20%; the 90M proxied tokens are excluded.
        assert!(
            (buckets[0].used_pct - 20.0).abs() < 1e-6,
            "{}",
            buckets[0].used_pct
        );
        assert_eq!(
            buckets[0].resets_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 15, 0, 0).unwrap())
        );
    }

    #[tokio::test]
    async fn test_claude_data_path_env_pointing_at_cliproxyapi_is_ignored() {
        let home = TempDir::new().unwrap();
        let proxied = home.path().join(".t3").join("claude-cliproxyapi");
        write_usage_log(
            &proxied,
            "s.jsonl",
            "m1",
            "2026-12-11T10:10:00Z",
            9_000_000,
            0,
        );
        let proxied_str = proxied.to_string_lossy().to_string();

        let now = Utc.with_ymd_and_hms(2026, 12, 11, 11, 0, 0).unwrap();
        let provider = ClaudeQuotaProvider::with_env_and_clock(
            auto_discovery_cfg(),
            move |k| (k == "CLAUDE_DATA_PATH").then(|| proxied_str.clone()),
            move || now,
        )
        .with_home_dir(Some(home.path().to_path_buf()));

        let outcome = provider.fetch_with_errors().await;
        assert!(outcome.buckets.is_empty(), "{:?}", outcome.buckets);
        assert!(outcome.errors.is_empty());
    }

    #[tokio::test]
    async fn test_local_5h_block_fallback_offline_active_and_expired() {
        let dir = TempDir::new().unwrap();
        let proj_dir = dir.path().join("projects").join("demo");
        std::fs::create_dir_all(&proj_dir).unwrap();
        std::fs::write(
            proj_dir.join("session.jsonl"),
            r#"{"type":"assistant","timestamp":"2026-12-11T09:20:00Z","message":{"role":"assistant","usage":{"input_tokens":1000000,"output_tokens":250000,"cache_creation_input_tokens":0,"cache_read_input_tokens":250000}}}"#,
        )
        .unwrap();

        let active_now = Utc.with_ymd_and_hms(2026, 12, 11, 11, 0, 0).unwrap();
        let cfg = ClaudeQuotaConfig {
            enabled: true,
            use_oauth_api: false,
            fallback_local_blocks: true,
            claude_data_dirs: vec![dir.path().to_path_buf()],
            estimated_block_token_limit: 5_000_000,
            ..Default::default()
        };

        let active_provider =
            ClaudeQuotaProvider::with_env_and_clock(cfg.clone(), |_| None, move || active_now);
        let active_buckets = active_provider.fetch().await.unwrap();
        assert_eq!(active_buckets.len(), 1);
        assert_eq!(active_buckets[0].source, CLAUDE_LOCAL_BLOCK_SOURCE);
        assert!((active_buckets[0].used_pct - 30.0).abs() < 1e-6);
        assert_eq!(
            active_buckets[0].resets_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 11, 14, 0, 0).unwrap())
        );

        // Once 5h passes (14:05 >= 14:00), block has expired -> empty buckets, no error
        let expired_now = Utc.with_ymd_and_hms(2026, 12, 11, 14, 5, 0).unwrap();
        let expired_provider =
            ClaudeQuotaProvider::with_env_and_clock(cfg, |_| None, move || expired_now);
        let expired_buckets = expired_provider.fetch().await.unwrap();
        assert!(expired_buckets.is_empty());
    }
}
