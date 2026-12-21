//! Optional oh-my-pi (OMP) quota provider backed by `omp usage --json --redact`.
//!
//! OMP is not required: when the `omp` binary cannot be found the provider returns no
//! buckets and no error, so machines without OMP see no change in output or exit codes.
//! Errors are only reported when `omp` exists but the call fails or returns unusable output.

use crate::account::{account_key_from_account, account_key_from_org};
use crate::config::OmpQuotaConfig;
use crate::provider::{QuotaProvider, RawQuotaBucket};
use crate::types::{ProviderQuotaError, QuotaProviderKind, format_window_label};
use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const OMP_SOURCE: &str = "omp_usage_cli";
const MAX_ERR_LEN: usize = 200;

/// Collects per-account subscription quota windows from the local `omp` CLI.
#[derive(Debug, Clone)]
pub struct OmpQuotaProvider {
    config: OmpQuotaConfig,
}

impl OmpQuotaProvider {
    /// Create an OMP quota provider with the given configuration.
    pub fn new(config: OmpQuotaConfig) -> Self {
        Self { config }
    }

    /// Locate the `omp` binary. `Ok(None)` means OMP is simply not installed.
    ///
    /// An explicitly configured path (config or `CCSTAT_OMP_BIN`) that does not exist is an
    /// error, since the user asked for that binary specifically.
    fn resolve_binary(&self, search: &BinarySearch) -> Result<Option<PathBuf>, ProviderQuotaError> {
        if let Some(explicit) = &self.config.binary_path {
            if explicit.is_file() {
                return Ok(Some(explicit.clone()));
            }
            return Err(missing_binary_error(format!(
                "OMP binary not found at {}",
                explicit.display()
            )));
        }

        if let Some(env_bin) = search.env_bin.as_deref().map(str::trim)
            && !env_bin.is_empty()
        {
            let candidate = PathBuf::from(env_bin);
            if candidate.is_file() {
                return Ok(Some(candidate));
            }
            return Err(missing_binary_error(format!(
                "OMP binary from CCSTAT_OMP_BIN not found at {}",
                candidate.display()
            )));
        }

        if let Some(path_os) = &search.path {
            for dir in std::env::split_paths(path_os) {
                if let Some(found) = find_omp_in_dir(&dir) {
                    return Ok(Some(found));
                }
            }
        }

        if let Some(home) = &search.home {
            for sub in [".local/bin", ".bun/bin"] {
                if let Some(found) = find_omp_in_dir(&home.join(sub)) {
                    return Ok(Some(found));
                }
            }
        }

        Ok(None)
    }

    async fn fetch_with(
        &self,
        search: &BinarySearch,
    ) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
        let Some(binary) = self.resolve_binary(search)? else {
            return Ok(Vec::new());
        };
        let timeout_secs = self.config.timeout_secs.max(1);
        let timeout = Duration::from_secs(timeout_secs);
        let provider = QuotaProviderKind::Omp.as_str().to_string();

        // Unredacted: `--redact` truncates org ids/names, which would make `account_key`
        // collide. Raw ids are hashed immediately in the parser and never stored or logged.
        let mut cmd = Command::new(&binary);
        cmd.arg("usage")
            .arg("--json")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = match tokio::time::timeout(timeout, cmd.output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(err)) => {
                return Err(ProviderQuotaError {
                    provider,
                    message: format!("Failed to execute `{}`: {err}", binary.display()),
                    retryable: err.kind() != std::io::ErrorKind::NotFound,
                });
            }
            Err(_) => {
                return Err(ProviderQuotaError {
                    provider,
                    message: format!("`omp usage --json` timed out after {timeout_secs}s"),
                    retryable: true,
                });
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let snippet = sanitize_snippet(&stderr);
            let detail = if snippet.is_empty() {
                format!("exit status {}", output.status)
            } else {
                format!("exit status {}: {snippet}", output.status)
            };
            return Err(ProviderQuotaError {
                provider,
                message: format!("OMP CLI failed ({detail})"),
                retryable: true,
            });
        }

        let stdout = String::from_utf8(output.stdout).map_err(|err| ProviderQuotaError {
            provider,
            message: format!("Invalid UTF-8 from OMP CLI: {err}"),
            retryable: false,
        })?;

        parse_omp_usage_json(&stdout, Utc::now())
    }
}

/// Process environment inputs used to discover the binary (injectable for tests).
struct BinarySearch {
    env_bin: Option<String>,
    path: Option<OsString>,
    home: Option<PathBuf>,
}

impl BinarySearch {
    fn from_process() -> Self {
        Self {
            env_bin: std::env::var("CCSTAT_OMP_BIN").ok(),
            path: std::env::var_os("PATH"),
            home: dirs::home_dir(),
        }
    }
}

fn missing_binary_error(message: String) -> ProviderQuotaError {
    ProviderQuotaError {
        provider: QuotaProviderKind::Omp.as_str().to_string(),
        message,
        retryable: false,
    }
}

fn find_omp_in_dir(dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let names = ["omp.exe", "omp.cmd", "omp"];
    #[cfg(not(windows))]
    let names = ["omp"];

    for name in names {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[async_trait]
impl QuotaProvider for OmpQuotaProvider {
    fn kind(&self) -> QuotaProviderKind {
        QuotaProviderKind::Omp
    }

    async fn fetch(&self) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
        self.fetch_with(&BinarySearch::from_process()).await
    }
}

#[derive(Deserialize)]
struct OmpUsageResponse {
    reports: Vec<OmpReport>,
}

#[derive(Deserialize)]
struct OmpReport {
    provider: String,
    #[serde(default)]
    metadata: Option<OmpMetadata>,
    #[serde(default)]
    limits: Vec<OmpLimit>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct OmpMetadata {
    #[serde(default)]
    credential_id: Option<Value>,
    #[serde(default)]
    plan: Option<String>,
    #[serde(default)]
    subscription_plan: Option<String>,
    #[serde(default)]
    plan_type: Option<String>,
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    org_id: Option<String>,
    #[serde(default)]
    org_name: Option<String>,
}

#[derive(Deserialize)]
struct OmpLimit {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    window: Option<OmpWindow>,
    #[serde(default)]
    amount: Option<OmpAmount>,
    #[serde(default)]
    scope: Option<OmpScope>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmpWindow {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    resets_at: Option<i64>,
    #[serde(default)]
    duration_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OmpAmount {
    #[serde(default)]
    used: Option<f64>,
    #[serde(default)]
    limit: Option<f64>,
    #[serde(default)]
    remaining: Option<f64>,
    #[serde(default)]
    used_fraction: Option<f64>,
    #[serde(default)]
    remaining_fraction: Option<f64>,
    #[serde(default)]
    unit: Option<String>,
}

#[derive(Deserialize)]
struct OmpScope {
    #[serde(default)]
    shared: Option<bool>,
    #[serde(default)]
    tier: Option<String>,
}

/// Parse raw stdout from `omp usage --json` into normalized quota buckets.
///
/// Each OMP login gets its own `account` label (`<upstream>-<credentialId>`, falling back to a
/// per-upstream ordinal), so two accounts of one upstream provider stay distinct without
/// exposing emails or account ids. Model-scoped windows (e.g. a Fable-only weekly cap) are
/// tagged with that model as `group`. Limits that carry no real quota (a non-percent window
/// with a zero limit, such as an unfunded spend cap) are skipped rather than reported as
/// exhausted.
pub fn parse_omp_usage_json(
    stdout: &str,
    now: DateTime<Utc>,
) -> Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
    let provider_name = QuotaProviderKind::Omp.as_str().to_string();
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(ProviderQuotaError {
            provider: provider_name,
            message: "OMP CLI returned empty output".to_string(),
            retryable: true,
        });
    }

    let parsed: OmpUsageResponse =
        serde_json::from_str(trimmed).map_err(|err| ProviderQuotaError {
            provider: provider_name.clone(),
            message: format!("Failed to parse `omp usage --json` output: {err}"),
            retryable: false,
        })?;

    let mut ordinals: HashMap<String, usize> = HashMap::new();
    let mut buckets = Vec::new();

    for report in parsed.reports {
        let upstream = sanitize_token(&report.provider);
        if upstream.is_empty() || report.limits.is_empty() {
            continue;
        }
        let ordinal = {
            let n = ordinals.entry(upstream.clone()).or_insert(0);
            *n += 1;
            *n
        };
        let metadata = report.metadata.unwrap_or_default();
        let suffix = match metadata.credential_id.as_ref() {
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) if !sanitize_token(s).is_empty() => sanitize_token(s),
            _ => ordinal.to_string(),
        };
        let account = format!("{upstream}-{suffix}");
        let account_key = metadata
            .org_id
            .as_deref()
            .and_then(account_key_from_org)
            .or_else(|| {
                account_key_from_account(
                    metadata.account_id.as_deref()?,
                    metadata.email.as_deref()?,
                )
            });
        let account_name = non_empty(metadata.org_name.as_deref());
        let plan_type = [
            metadata.subscription_plan,
            metadata.plan,
            metadata.plan_type,
        ]
        .into_iter()
        .flatten()
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty());

        for limit in report.limits {
            let Some(amount) = limit.amount.as_ref() else {
                continue;
            };
            let is_percent = amount
                .unit
                .as_deref()
                .is_none_or(|u| u.eq_ignore_ascii_case("percent"));
            if !is_percent && amount.limit.is_some_and(|l| l <= 0.0) {
                continue;
            }

            let used_fraction = [
                amount.used_fraction,
                amount
                    .limit
                    .filter(|l| *l > 0.0)
                    .zip(amount.used)
                    .map(|(l, u)| u / l),
                amount.remaining_fraction.map(|r| 1.0 - r),
            ]
            .into_iter()
            .flatten()
            .find(|f| f.is_finite());
            let Some(used_fraction) = used_fraction else {
                continue;
            };
            let used_pct = (used_fraction * 100.0).clamp(0.0, 100.0);

            let window = limit.window.as_ref();
            let window_id = window.and_then(|w| non_empty(w.id.as_deref()));
            let window_minutes = window
                .and_then(|w| w.duration_ms)
                .map(|ms| ms / 60_000)
                .filter(|m| *m > 0);
            let window_label = window_minutes
                .map(format_window_label)
                .or_else(|| window.and_then(|w| non_empty(w.label.as_deref())))
                .or_else(|| window_id.clone())
                .or_else(|| non_empty(limit.label.as_deref()))
                .unwrap_or_else(|| "window".to_string());
            let resets_at = window
                .and_then(|w| w.resets_at)
                .and_then(|ms| Utc.timestamp_millis_opt(ms).single());

            let raw_id = non_empty(limit.id.as_deref())
                .or_else(|| window_id.clone())
                .unwrap_or_else(|| window_label.clone());
            let short_id = raw_id
                .strip_prefix(&format!("{}:", report.provider))
                .unwrap_or(&raw_id);

            // A tier-scoped window whose id names the tier (e.g. `anthropic:7d:fable`) is a
            // per-model cap, not whole-account exhaustion.
            let group = limit.scope.as_ref().and_then(|s| {
                let tier = non_empty(s.tier.as_deref())?;
                (s.shared != Some(true) && raw_id.ends_with(&format!(":{tier}"))).then_some(tier)
            });

            let credits_balance = amount
                .unit
                .as_deref()
                .is_some_and(|u| u.eq_ignore_ascii_case("credits"))
                .then(|| {
                    amount
                        .remaining
                        .or_else(|| amount.limit.zip(amount.used).map(|(l, u)| l - u))
                })
                .flatten();

            buckets.push(RawQuotaBucket {
                id: format!("omp:{account}:{short_id}"),
                provider: provider_name.clone(),
                account: account.clone(),
                group,
                window_label,
                window_minutes,
                used_pct,
                resets_at,
                credits_balance,
                plan_type: plan_type.clone(),
                account_name: account_name.clone(),
                account_key: account_key.clone(),
                source: OMP_SOURCE.to_string(),
                observed_at: now,
            });
        }
    }

    Ok(buckets)
}

fn non_empty(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Keep only characters safe for an account label.
fn sanitize_token(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect()
}

fn sanitize_snippet(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = collapsed.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = trimmed.chars().count();
    if count <= MAX_ERR_LEN {
        return trimmed;
    }
    let mut out: String = trimmed.chars().take(MAX_ERR_LEN - 3).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const SAMPLE_OMP_JSON: &str = r#"{
      "generatedAt": 1797700000000,
      "capacity": {},
      "accountsWithoutUsage": [],
      "disabledCredentials": [],
      "reports": [
        {
          "provider": "anthropic",
          "fetchedAt": 1797700000000,
          "metadata": {"accountId": "acct-fake-1", "email": "Fake@Example.com", "orgId": "org-fake-uuid-1", "orgName": "Fake Org_1", "subscriptionPlan": "Team 5x", "credentialId": 98},
          "limits": [
            {"id": "anthropic:5h", "label": "Claude 5 Hour",
             "window": {"id": "5h", "label": "5 Hour", "durationMs": 18000000},
             "amount": {"used": 0, "limit": 100, "remaining": 100, "usedFraction": 0, "remainingFraction": 1, "unit": "percent"},
             "status": "ok", "scope": {"provider": "anthropic", "windowId": "5h", "shared": true}},
            {"id": "anthropic:7d", "label": "Claude 7 Day",
             "window": {"id": "7d", "label": "7 Day", "durationMs": 604800000, "resetsAt": 1797926400000},
             "amount": {"used": 70, "limit": 100, "remaining": 30, "usedFraction": 0.7, "remainingFraction": 0.3, "unit": "percent"},
             "status": "ok", "scope": {"provider": "anthropic", "windowId": "7d", "shared": true}},
            {"id": "anthropic:7d:fable", "label": "Claude 7 Day (Fable)",
             "window": {"id": "7d", "label": "7 Day", "durationMs": 604800000, "resetsAt": 1797926400000},
             "amount": {"used": 100, "limit": 100, "remaining": 0, "usedFraction": 1, "remainingFraction": 0, "unit": "percent"},
             "status": "exhausted", "scope": {"provider": "anthropic", "windowId": "7d", "tier": "fable"}}
          ]
        },
        {
          "provider": "anthropic",
          "metadata": {"accountId": "acct-fake-1", "email": "fake@example.com", "orgId": "org-fake-uuid-2", "orgName": "Fake Org 2", "subscriptionPlan": "Team 5x", "credentialId": 99},
          "limits": [
            {"id": "anthropic:7d", "label": "Claude 7 Day",
             "window": {"id": "7d", "durationMs": 604800000, "resetsAt": 1797926400000},
             "amount": {"used": 10, "limit": 100, "remaining": 90, "usedFraction": 0.1, "remainingFraction": 0.9, "unit": "percent"},
             "status": "ok", "scope": {"provider": "anthropic", "windowId": "7d", "shared": true}}
          ]
        },
        {
          "provider": "github-copilot",
          "metadata": {"accountId": "jm*", "plan": "individual", "credentialId": 48},
          "limits": [
            {"id": "copilot:premium", "label": "AI Credits",
             "window": {"id": "monthly", "label": "Monthly", "resetsAt": 1798761600000},
             "amount": {"used": 21, "limit": 1500, "remaining": 1479, "usedFraction": 0.014, "remainingFraction": 0.986, "unit": "credits"},
             "status": "ok", "scope": {"provider": "github-copilot", "accountId": "jm*", "tier": "individual", "windowId": "monthly"}}
          ]
        },
        {
          "provider": "openai-codex",
          "metadata": {"planType": "pro", "credentialId": 91},
          "limits": [
            {"id": "openai-codex:spend-cap", "label": "Spend cap",
             "window": {"id": "spend-cap", "label": "Spend cap", "resetsAt": 1798761600000},
             "amount": {"used": 0, "limit": 0, "remaining": 0, "usedFraction": 1, "remainingFraction": 0, "unit": "credits"},
             "status": "exhausted", "scope": {"provider": "openai-codex", "tier": "credits", "windowId": "spend-cap", "shared": true}}
          ]
        },
        {"provider": "ollama", "metadata": null, "limits": []}
      ]
    }"#;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-19T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn parses_two_accounts_units_model_scope_and_missing_reset() {
        let buckets = parse_omp_usage_json(SAMPLE_OMP_JSON, now()).unwrap();
        // 3 + 1 anthropic, 1 copilot; empty ollama and zero-limit spend cap are skipped.
        assert_eq!(buckets.len(), 5);
        assert!(
            buckets
                .iter()
                .all(|b| b.provider == "omp" && b.source == OMP_SOURCE)
        );

        let a98: Vec<_> = buckets
            .iter()
            .filter(|b| b.account == "anthropic-98")
            .collect();
        let a99: Vec<_> = buckets
            .iter()
            .filter(|b| b.account == "anthropic-99")
            .collect();
        assert_eq!(a98.len(), 3);
        assert_eq!(a99.len(), 1);

        // Missing resetsAt stays None; duration maps to a compact label.
        let five_h = a98.iter().find(|b| b.window_label == "5h").unwrap();
        assert_eq!(five_h.id, "omp:anthropic-98:5h");
        assert_eq!(five_h.window_minutes, Some(300));
        assert!(five_h.resets_at.is_none());
        assert_eq!(five_h.plan_type.as_deref(), Some("Team 5x"));
        assert!(five_h.group.is_none());

        let weekly = a98.iter().find(|b| b.id == "omp:anthropic-98:7d").unwrap();
        assert!((weekly.used_pct - 70.0).abs() < 1e-9);
        assert_eq!(weekly.window_minutes, Some(10_080));
        assert!(weekly.resets_at.is_some());
        assert!(weekly.group.is_none());

        // Model-scoped cap is grouped, not mistaken for whole-account exhaustion.
        let fable = a98
            .iter()
            .find(|b| b.id == "omp:anthropic-98:7d:fable")
            .unwrap();
        assert_eq!(fable.group.as_deref(), Some("fable"));
        assert!((fable.used_pct - 100.0).abs() < 1e-9);

        // Same upstream, second account: distinct ids and account label.
        assert_eq!(a99[0].id, "omp:anthropic-99:7d");
        assert!((a99[0].used_pct - 10.0).abs() < 1e-9);

        // Credits unit: percent from fraction, balance from remaining, plan from `plan`.
        let copilot = buckets
            .iter()
            .find(|b| b.account == "github-copilot-48")
            .unwrap();
        assert!((copilot.used_pct - 1.4).abs() < 1e-9);
        assert_eq!(copilot.credits_balance, Some(1479.0));
        assert_eq!(copilot.window_label, "Monthly");
        assert!(copilot.window_minutes.is_none());
        assert!(copilot.group.is_none());
        assert_eq!(copilot.plan_type.as_deref(), Some("individual"));

        let ids: std::collections::HashSet<_> = buckets.iter().map(|b| &b.id).collect();
        assert_eq!(ids.len(), buckets.len());
    }

    #[test]
    fn org_name_and_hashed_account_key_from_metadata() {
        let buckets = parse_omp_usage_json(SAMPLE_OMP_JSON, now()).unwrap();
        let first = buckets
            .iter()
            .find(|b| b.account == "anthropic-98")
            .unwrap();
        let second = buckets
            .iter()
            .find(|b| b.account == "anthropic-99")
            .unwrap();
        assert_eq!(first.account_name.as_deref(), Some("Fake Org_1"));
        assert_eq!(second.account_name.as_deref(), Some("Fake Org 2"));
        assert_eq!(
            first.account_key,
            crate::account::account_key_from_org("org-fake-uuid-1")
        );
        assert_ne!(first.account_key, second.account_key);
        for b in &buckets {
            let key = b.account_key.as_deref().unwrap_or_default();
            assert!(!key.contains("fake"), "{key}");
        }
        // No orgId/orgName: fall back to accountId+email, or null when either is missing.
        let json = r#"{"reports":[
          {"provider":"anthropic","metadata":{"accountId":"a1","email":"E@x.io"},"limits":[{"id":"anthropic:5h","window":{"id":"5h"},"amount":{"usedFraction":0.5,"unit":"percent"}}]},
          {"provider":"anthropic","metadata":{"accountId":"a1"},"limits":[{"id":"anthropic:5h","window":{"id":"5h"},"amount":{"usedFraction":0.5,"unit":"percent"}}]}
        ]}"#;
        let b = parse_omp_usage_json(json, now()).unwrap();
        assert!(b[0].account_key.as_deref().unwrap().starts_with("acct:"));
        assert!(b[0].account_name.is_none());
        assert!(b[1].account_key.is_none());
    }

    #[test]
    fn falls_back_to_ordinal_without_credential_id() {
        let json = r#"{"reports":[
          {"provider":"anthropic","limits":[{"id":"anthropic:5h","window":{"id":"5h"},"amount":{"usedFraction":0.5,"unit":"percent"}}]},
          {"provider":"anthropic","limits":[{"id":"anthropic:5h","window":{"id":"5h"},"amount":{"usedFraction":0.2,"unit":"percent"}}]}
        ]}"#;
        let buckets = parse_omp_usage_json(json, now()).unwrap();
        let accounts: Vec<_> = buckets.iter().map(|b| b.account.as_str()).collect();
        assert_eq!(accounts, ["anthropic-1", "anthropic-2"]);
    }

    #[test]
    fn rejects_empty_and_bad_json() {
        assert!(parse_omp_usage_json("   ", now()).is_err());
        let err = parse_omp_usage_json("not json", now()).unwrap_err();
        assert_eq!(err.provider, "omp");
        assert!(err.message.contains("parse"));
        // Valid JSON that is not a usage payload is also an error.
        assert!(parse_omp_usage_json(r#"{"foo":1}"#, now()).is_err());
    }

    #[test]
    fn empty_reports_yield_no_buckets() {
        assert!(
            parse_omp_usage_json(r#"{"reports":[]}"#, now())
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn absent_binary_is_silent_and_empty() {
        let empty_path = TempDir::new().unwrap();
        let empty_home = TempDir::new().unwrap();
        let search = BinarySearch {
            env_bin: None,
            path: Some(empty_path.path().into()),
            home: Some(empty_home.path().to_path_buf()),
        };
        let provider = OmpQuotaProvider::new(OmpQuotaConfig::default());
        assert!(provider.resolve_binary(&search).unwrap().is_none());
        assert!(provider.fetch_with(&search).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn explicit_missing_binary_path_is_an_error() {
        let dir = TempDir::new().unwrap();
        let provider = OmpQuotaProvider::new(OmpQuotaConfig {
            binary_path: Some(dir.path().join("nope")),
            ..Default::default()
        });
        let err = provider.fetch().await.unwrap_err();
        assert_eq!(err.provider, "omp");
        assert!(!err.retryable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn runs_configured_binary_and_reports_failures() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();

        let ok = dir.path().join("omp-ok");
        std::fs::write(
            &ok,
            "#!/bin/sh\n[ \"$1 $2\" = \"usage --json\" ] && [ -z \"$3\" ] || exit 9\nprintf '%s' '{\"reports\":[{\"provider\":\"anthropic\",\"limits\":[{\"id\":\"anthropic:5h\",\"window\":{\"id\":\"5h\"},\"amount\":{\"usedFraction\":0.25,\"unit\":\"percent\"}}]}]}'\n",
        )
        .unwrap();
        let bad = dir.path().join("omp-bad");
        std::fs::write(&bad, "#!/bin/sh\necho boom >&2\nexit 3\n").unwrap();
        for p in [&ok, &bad] {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let buckets = OmpQuotaProvider::new(OmpQuotaConfig {
            binary_path: Some(ok),
            ..Default::default()
        })
        .fetch()
        .await
        .unwrap();
        assert_eq!(buckets.len(), 1);
        assert!((buckets[0].used_pct - 25.0).abs() < 1e-9);

        let err = OmpQuotaProvider::new(OmpQuotaConfig {
            binary_path: Some(bad),
            ..Default::default()
        })
        .fetch()
        .await
        .unwrap_err();
        assert!(err.message.contains("boom"));
    }
}
