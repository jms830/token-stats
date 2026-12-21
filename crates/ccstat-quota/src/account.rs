//! Account identity: stable non-secret keys, per-account config, cross-provider dedupe.
//!
//! Raw org ids, account ids, and emails never leave the provider that read them: only a
//! truncated SHA-256 (`org:<12 hex>` / `acct:<12 hex>`) is stored on buckets.

use crate::types::{QuotaBucket, QuotaProviderKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

/// Per-account display/visibility overrides (`[quota.accounts."<key>"]`).
///
/// The map key is either an `account_key` (`org:0123456789ab`, preferred: survives
/// re-login) or `"<provider>:<account>"` (e.g. `omp:anthropic-98`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AccountConfig {
    pub name: Option<String>,
    /// Compact badge text, 1-3 characters.
    pub short: Option<String>,
    /// Lower sorts first.
    pub order: Option<i64>,
    pub hidden: bool,
}

impl AccountConfig {
    /// Validate one entry, returning a user-facing message on error.
    pub fn validate(&self, key: &str) -> Result<(), String> {
        if let Some(short) = &self.short {
            let n = short.chars().count();
            if !(1..=3).contains(&n) {
                return Err(format!(
                    "quota.accounts.\"{key}\".short must be 1-3 characters, got {n}"
                ));
            }
        }
        if self.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(format!("quota.accounts.\"{key}\".name must not be empty"));
        }
        Ok(())
    }
}

fn hash12(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// `org:` + first 12 hex of sha256(org id). `None` for a blank id.
pub fn account_key_from_org(org_id: &str) -> Option<String> {
    let org_id = org_id.trim();
    (!org_id.is_empty()).then(|| format!("org:{}", hash12(org_id)))
}

/// `acct:` + first 12 hex of sha256(`account_id|lowercase email`). Needs both inputs.
pub fn account_key_from_account(account_id: &str, email: &str) -> Option<String> {
    let (account_id, email) = (account_id.trim(), email.trim());
    (!account_id.is_empty() && !email.is_empty()).then(|| {
        format!(
            "acct:{}",
            hash12(&format!("{account_id}|{}", email.to_lowercase()))
        )
    })
}

fn lookup<'a>(
    accounts: &'a BTreeMap<String, AccountConfig>,
    key: Option<&str>,
    provider: &str,
    account: &str,
) -> Option<&'a AccountConfig> {
    key.and_then(|k| accounts.get(k))
        .or_else(|| accounts.get(&format!("{provider}:{account}")))
}

/// Drop duplicate windows reported for one account by several providers (keep `omp`),
/// then apply per-account config (hide, name, short, order).
pub fn resolve_accounts(
    buckets: Vec<QuotaBucket>,
    accounts: &BTreeMap<String, AccountConfig>,
) -> Vec<QuotaBucket> {
    let omp = QuotaProviderKind::Omp.as_str();
    let window = |b: &QuotaBucket| {
        (
            b.account_key.clone(),
            b.window_label.clone(),
            b.group.clone(),
        )
    };
    let omp_windows: HashSet<_> = buckets
        .iter()
        .filter(|b| b.provider == omp && b.account_key.is_some())
        .map(window)
        .collect();

    buckets
        .into_iter()
        .filter(|b| {
            b.provider == omp || b.account_key.is_none() || !omp_windows.contains(&window(b))
        })
        .filter_map(|mut b| {
            if let Some(cfg) = lookup(accounts, b.account_key.as_deref(), &b.provider, &b.account) {
                if cfg.hidden {
                    return None;
                }
                if let Some(name) = cfg.name.as_ref() {
                    b.account_name = Some(name.trim().to_string());
                }
                b.account_short = cfg.short.clone();
                b.account_order = cfg.order;
            }
            Some(b)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PacingMetrics, PacingState, SuggestedAction};
    use chrono::Utc;

    pub(crate) fn bucket(provider: &str, account: &str, key: Option<&str>) -> QuotaBucket {
        QuotaBucket {
            id: format!("{provider}:{account}:5h"),
            provider: provider.into(),
            account: account.into(),
            group: None,
            window_label: "5h".into(),
            window_minutes: Some(300),
            used_pct: 10.0,
            remaining_pct: 90.0,
            resets_at: None,
            resets_in_secs: None,
            credits_balance: None,
            plan_type: None,
            account_name: None,
            account_short: None,
            account_order: None,
            account_key: key.map(str::to_string),
            source: "t".into(),
            fetched_at: Utc::now(),
            pacing: PacingMetrics {
                time_elapsed_pct: None,
                time_remaining_pct: None,
                surplus_pct: None,
                burn_multiplier_needed: None,
                state: PacingState::OnPace,
                recommendation: String::new(),
                suggested_action: SuggestedAction::Maintain,
            },
        }
    }

    fn cfg(toml_body: &str) -> BTreeMap<String, AccountConfig> {
        toml::from_str(toml_body).unwrap()
    }

    #[test]
    fn key_hash_hides_raw_ids() {
        let org = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let k = account_key_from_org(org).unwrap();
        assert_eq!(k.len(), "org:".len() + 12);
        assert!(!k.contains(&org[..8]));
        let a = account_key_from_account("acct-secret-id", "Me@Example.com").unwrap();
        assert!(a.starts_with("acct:") && a.len() == 17);
        assert!(!a.contains("secret") && !a.contains("example"));
        assert_eq!(
            a,
            account_key_from_account("acct-secret-id", "me@example.com").unwrap()
        );
        assert!(account_key_from_account("x", "").is_none());
        assert!(account_key_from_org("  ").is_none());
    }

    #[test]
    fn dedupe_keeps_omp_only_for_same_key_and_window() {
        let k = Some("org:aaaaaaaaaaaa");
        let mut other_window = bucket("claude", "default", k);
        other_window.window_label = "7d".into();
        let out = resolve_accounts(
            vec![
                bucket("claude", "default", k),
                bucket("omp", "anthropic-98", k),
                other_window,
                bucket("claude", "other", None),
                bucket("claude", "diff", Some("org:bbbbbbbbbbbb")),
            ],
            &BTreeMap::new(),
        );
        let ids: Vec<_> = out.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "omp:anthropic-98:5h",
                "claude:default:5h", // the 7d claude window has no omp twin
                "claude:other:5h",
                "claude:diff:5h"
            ]
        );
        assert_eq!(out[1].window_label, "7d");
    }

    #[test]
    fn config_by_key_and_by_provider_account() {
        let accounts = cfg(r#"
["org:aaaaaaaaaaaa"]
name = "Work 1"
short = "1"
order = 2
["omp:anthropic-99"]
hidden = true
"#);
        let out = resolve_accounts(
            vec![
                bucket("omp", "anthropic-98", Some("org:aaaaaaaaaaaa")),
                bucket("omp", "anthropic-99", Some("org:bbbbbbbbbbbb")),
            ],
            &accounts,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].account_name.as_deref(), Some("Work 1"));
        assert_eq!(out[0].account_short.as_deref(), Some("1"));
        assert_eq!(out[0].account_order, Some(2));
    }

    #[test]
    fn unknown_field_is_rejected() {
        let err = toml::from_str::<BTreeMap<String, AccountConfig>>("[\"a\"]\nnmae = \"x\"\n")
            .unwrap_err()
            .to_string();
        assert!(err.contains("nmae"), "{err}");
    }
}
