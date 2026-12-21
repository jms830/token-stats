//! Quota collection orchestrator combining providers, pacing math, and caching.

use crate::account::resolve_accounts;
use crate::alerts::{AlertStore, dispatch_alert_webhook};
use crate::cache::QuotaCache;
use crate::config::QuotaConfig;
use crate::pacing::{apply_weekly_limits, build_alerts, compute_pacing};
use crate::provider::QuotaProvider;
use crate::providers::{
    AntigravityQuotaProvider, ClaudeQuotaProvider, CliproxyQuotaProvider, CodexQuotaProvider,
    OmpQuotaProvider, ZaiQuotaProvider,
};
use crate::types::{
    ProviderQuotaError, QUOTA_SCHEMA_VERSION, QuotaBucket, QuotaProviderKind, QuotaSnapshot,
    TokenmaxxAlert,
};
use ccstat_core::error::Result;
use chrono::{DateTime, Utc};
use futures::future::join_all;

/// Coordinates quota collection across configured providers with snapshot caching.
pub struct QuotaEngine {
    config: QuotaConfig,
    providers: Vec<Box<dyn QuotaProvider>>,
    cache: QuotaCache,
}

impl QuotaEngine {
    /// Construct an engine wired with default enabled providers from `config`.
    pub fn with_default_providers(config: QuotaConfig) -> Self {
        let mut providers: Vec<Box<dyn QuotaProvider>> = Vec::new();
        if config.codex.enabled {
            providers.push(Box::new(CodexQuotaProvider::new(config.codex.clone())));
        }
        if config.antigravity.enabled {
            providers.push(Box::new(AntigravityQuotaProvider::new(
                config.antigravity.clone(),
            )));
        }
        if config.zai.enabled {
            providers.push(Box::new(ZaiQuotaProvider::new(config.zai.clone())));
        }
        if config.cliproxy.enabled {
            providers.push(Box::new(CliproxyQuotaProvider::new(
                config.cliproxy.clone(),
            )));
        }
        if config.claude.enabled {
            let last_good = config
                .resolved_cache_path()
                .with_file_name("claude-oauth-last-good.json");
            providers.push(Box::new(
                ClaudeQuotaProvider::new(config.claude.clone())
                    .with_last_good_path(Some(last_good)),
            ));
        }
        if config.omp.enabled {
            providers.push(Box::new(OmpQuotaProvider::new(config.omp.clone())));
        }
        Self::with_providers(config, providers)
    }

    /// Construct an engine with an explicit list of providers (ideal for testing).
    pub fn with_providers(config: QuotaConfig, providers: Vec<Box<dyn QuotaProvider>>) -> Self {
        let cache = QuotaCache::new(config.resolved_cache_path());
        Self {
            config,
            providers,
            cache,
        }
    }

    /// Collect quota snapshot at the current UTC time.
    pub async fn collect(
        &self,
        filter: Option<QuotaProviderKind>,
        no_cache: bool,
    ) -> Result<QuotaSnapshot> {
        self.collect_at(filter, no_cache, Utc::now()).await
    }

    /// Collect quota snapshot evaluated at an explicit `now` timestamp.
    pub async fn collect_at(
        &self,
        filter: Option<QuotaProviderKind>,
        no_cache: bool,
        now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot> {
        if !no_cache
            && let Some(mut cached) = self.cache.read_fresh(now, self.config.cache_ttl_secs)
        {
            // A snapshot cached while OMP was enabled must not keep showing its rows after the
            // user turns OMP off.
            if !self.config.omp.enabled {
                drop_provider(&mut cached, QuotaProviderKind::Omp);
            }
            for bucket in &mut cached.buckets {
                bucket.pacing = compute_pacing(
                    bucket.used_pct,
                    bucket.window_minutes,
                    bucket.resets_at,
                    now,
                    &bucket.provider,
                    &bucket.window_label,
                    &self.config.thresholds,
                );
            }
            apply_weekly_limits(&mut cached.buckets);
            cached.alerts = build_alerts(&cached.buckets, cached.generated_at);
            return Ok(match filter {
                Some(kind) => filter_snapshot(cached, kind),
                None => cached,
            });
        }

        let selected: Vec<&dyn QuotaProvider> = self
            .providers
            .iter()
            .map(|p| p.as_ref())
            .filter(|p| filter.is_none_or(|f| f == p.kind()))
            .collect();

        let outcomes = join_all(
            selected
                .into_iter()
                .map(|p| async move { p.fetch_with_errors().await }),
        )
        .await;

        let mut buckets = Vec::new();
        let mut provider_errors: Vec<ProviderQuotaError> = Vec::new();

        for outcome in outcomes {
            provider_errors.extend(outcome.errors);
            for raw in outcome.buckets {
                let pacing = compute_pacing(
                    raw.used_pct,
                    raw.window_minutes,
                    raw.resets_at,
                    now,
                    &raw.provider,
                    &raw.window_label,
                    &self.config.thresholds,
                );
                let used_pct = raw.used_pct.clamp(0.0, 100.0);
                let remaining_pct = (100.0 - used_pct).clamp(0.0, 100.0);
                let resets_in_secs = raw.resets_at.map(|r| (r - now).num_seconds());
                buckets.push(QuotaBucket {
                    id: raw.id,
                    provider: raw.provider,
                    account: raw.account,
                    group: raw.group,
                    window_label: raw.window_label,
                    window_minutes: raw.window_minutes,
                    used_pct,
                    remaining_pct,
                    resets_at: raw.resets_at,
                    resets_in_secs,
                    credits_balance: raw.credits_balance,
                    plan_type: raw.plan_type,
                    account_name: raw.account_name,
                    account_short: None,
                    account_order: None,
                    account_key: raw.account_key,
                    source: raw.source,
                    fetched_at: raw.observed_at,
                    pacing,
                });
            }
        }

        let mut buckets = resolve_accounts(buckets, &self.config.accounts);

        buckets.sort_by(|a, b| {
            a.provider
                .cmp(&b.provider)
                .then_with(|| a.account.cmp(&b.account))
                .then_with(|| {
                    a.window_minutes
                        .unwrap_or(u64::MAX)
                        .cmp(&b.window_minutes.unwrap_or(u64::MAX))
                })
                .then_with(|| a.id.cmp(&b.id))
        });

        apply_weekly_limits(&mut buckets);
        let alerts = build_alerts(&buckets, now);
        let snapshot = QuotaSnapshot {
            schema_version: QUOTA_SCHEMA_VERSION,
            generated_at: now,
            stale_after_secs: self.config.cache_ttl_secs,
            from_cache: false,
            buckets,
            alerts,
            provider_errors,
        };

        // Persist full unfiltered runs to cache so downstream statuslines/bars stay instantaneous.
        if filter.is_none()
            && self.config.cache_ttl_secs > 0
            && let Err(e) = self.cache.write(&snapshot)
        {
            tracing::warn!("Failed to write quota cache: {e}");
        }

        Ok(snapshot)
    }

    /// Collect a quota snapshot and keep only newly emitted (deduplicated) alerts.
    pub async fn collect_alerts(
        &self,
        filter: Option<QuotaProviderKind>,
        no_cache: bool,
        dispatch_webhook: bool,
    ) -> Result<QuotaSnapshot> {
        self.collect_alerts_at(filter, no_cache, dispatch_webhook, Utc::now())
            .await
    }

    /// Collect deduplicated alerts at an explicit `now` timestamp and optionally POST webhook.
    pub async fn collect_alerts_at(
        &self,
        filter: Option<QuotaProviderKind>,
        no_cache: bool,
        dispatch_webhook: bool,
        now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot> {
        let mut snapshot = self.collect_at(filter, no_cache, now).await?;
        let (emitted, maybe_err) = self
            .dispatch_new_alerts_for_snapshot(&snapshot, dispatch_webhook, now)
            .await?;
        snapshot.alerts = emitted;
        if let Some(err) = maybe_err {
            snapshot.provider_errors.push(err);
        }
        Ok(snapshot)
    }

    /// Evaluate cooldown state for `snapshot.alerts` and optionally dispatch a webhook without
    /// altering `snapshot.alerts` itself (useful for `--watch` dashboard refreshes).
    pub async fn dispatch_new_alerts_for_snapshot(
        &self,
        snapshot: &QuotaSnapshot,
        dispatch_webhook: bool,
        now: DateTime<Utc>,
    ) -> Result<(Vec<TokenmaxxAlert>, Option<ProviderQuotaError>)> {
        let store = AlertStore::new(self.config.resolved_alert_state_path());
        let emitted = store.evaluate_and_record(
            &snapshot.buckets,
            &snapshot.alerts,
            self.config.alerts.cooldown_secs,
            now,
        )?;

        let webhook_err = if dispatch_webhook && !emitted.is_empty() {
            dispatch_alert_webhook(&self.config.alerts, &emitted, now)
                .await
                .err()
        } else {
            None
        };

        Ok((emitted, webhook_err))
    }
}

fn drop_provider(snapshot: &mut QuotaSnapshot, kind: QuotaProviderKind) {
    let target = kind.as_str();
    snapshot.buckets.retain(|b| b.provider != target);
    snapshot.alerts.retain(|a| a.provider != target);
    snapshot.provider_errors.retain(|e| e.provider != target);
}

fn filter_snapshot(mut snapshot: QuotaSnapshot, kind: QuotaProviderKind) -> QuotaSnapshot {
    let target = kind.as_str();
    snapshot.buckets.retain(|b| b.provider == target);
    snapshot.alerts.retain(|a| a.provider == target);
    snapshot.provider_errors.retain(|e| e.provider == target);
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::RawQuotaBucket;
    use crate::types::PacingState;
    use chrono::{Duration, TimeZone};
    use tempfile::TempDir;

    struct OkProvider {
        kind: QuotaProviderKind,
        used_pct: f64,
        resets_at: DateTime<Utc>,
    }

    #[async_trait::async_trait]
    impl QuotaProvider for OkProvider {
        fn kind(&self) -> QuotaProviderKind {
            self.kind
        }

        async fn fetch(&self) -> std::result::Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
            Ok(vec![RawQuotaBucket {
                id: format!("{}:acct:5h", self.kind.as_str()),
                provider: self.kind.as_str().to_string(),
                account: "acct".to_string(),
                group: None,
                window_label: "5h".to_string(),
                window_minutes: Some(300),
                used_pct: self.used_pct,
                resets_at: Some(self.resets_at),
                credits_balance: None,
                plan_type: None,
                source: "mock".to_string(),
                observed_at: self.resets_at - Duration::hours(1),
                account_name: None,
                account_key: None,
            }])
        }
    }

    struct ErrProvider(QuotaProviderKind);

    #[async_trait::async_trait]
    impl QuotaProvider for ErrProvider {
        fn kind(&self) -> QuotaProviderKind {
            self.0
        }

        async fn fetch(&self) -> std::result::Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
            Err(ProviderQuotaError {
                provider: self.0.as_str().to_string(),
                message: "timeout".to_string(),
                retryable: true,
            })
        }
    }

    struct KeyedProvider {
        kind: QuotaProviderKind,
        account: &'static str,
        key: &'static str,
        name: Option<&'static str>,
    }

    #[async_trait::async_trait]
    impl QuotaProvider for KeyedProvider {
        fn kind(&self) -> QuotaProviderKind {
            self.kind
        }

        async fn fetch(&self) -> std::result::Result<Vec<RawQuotaBucket>, ProviderQuotaError> {
            Ok(vec![RawQuotaBucket {
                id: format!("{}:{}:5h", self.kind.as_str(), self.account),
                provider: self.kind.as_str().to_string(),
                account: self.account.to_string(),
                group: None,
                window_label: "5h".to_string(),
                window_minutes: Some(300),
                used_pct: 10.0,
                resets_at: None,
                credits_balance: None,
                plan_type: None,
                source: "mock".to_string(),
                observed_at: Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap(),
                account_name: self.name.map(str::to_string),
                account_key: crate::account::account_key_from_org(self.key),
            }])
        }
    }

    #[tokio::test]
    async fn test_engine_dedupes_hides_and_names_accounts() {
        let dir = TempDir::new().unwrap();
        let shared = crate::account::account_key_from_org("org-shared").unwrap();
        let mut accounts = std::collections::BTreeMap::new();
        accounts.insert(
            shared.clone(),
            crate::account::AccountConfig {
                short: Some("S".to_string()),
                order: Some(3),
                ..Default::default()
            },
        );
        accounts.insert(
            "omp:anthropic-99".to_string(),
            crate::account::AccountConfig {
                hidden: true,
                ..Default::default()
            },
        );
        let cfg = QuotaConfig {
            cache_path: Some(dir.path().join("cache.json")),
            accounts,
            ..QuotaConfig::default()
        };
        let engine = QuotaEngine::with_providers(
            cfg,
            vec![
                Box::new(KeyedProvider {
                    kind: QuotaProviderKind::Claude,
                    account: "default",
                    key: "org-shared",
                    name: None,
                }),
                Box::new(KeyedProvider {
                    kind: QuotaProviderKind::Omp,
                    account: "anthropic-98",
                    key: "org-shared",
                    name: Some("Shared Org"),
                }),
                Box::new(KeyedProvider {
                    kind: QuotaProviderKind::Omp,
                    account: "anthropic-99",
                    key: "org-other",
                    name: Some("Other Org"),
                }),
            ],
        );
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
        let snap = engine.collect_at(None, true, now).await.unwrap();
        assert_eq!(snap.buckets.len(), 1, "{:?}", snap.buckets);
        let b = &snap.buckets[0];
        assert_eq!(b.provider, "omp");
        assert_eq!(b.account, "anthropic-98");
        assert_eq!(b.account_name.as_deref(), Some("Shared Org"));
        assert_eq!(b.account_short.as_deref(), Some("S"));
        assert_eq!(b.account_order, Some(3));
        assert_eq!(b.account_key.as_deref(), Some(shared.as_str()));
    }

    #[tokio::test]
    async fn test_engine_isolates_errors_caches_and_filters() {
        let dir = TempDir::new().unwrap();
        let cfg = QuotaConfig {
            cache_ttl_secs: 60,
            cache_path: Some(dir.path().join("cache.json")),
            ..QuotaConfig::default()
        };

        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
        let resets_at = now + Duration::minutes(60); // 80% elapsed, 20% left -> PushHard when 50% used

        let engine = QuotaEngine::with_providers(
            cfg,
            vec![
                Box::new(OkProvider {
                    kind: QuotaProviderKind::Codex,
                    used_pct: 50.0,
                    resets_at,
                }),
                Box::new(ErrProvider(QuotaProviderKind::Zai)),
            ],
        );

        let snap1 = engine.collect_at(None, false, now).await.unwrap();
        assert!(!snap1.from_cache);
        assert_eq!(snap1.buckets.len(), 1);
        assert_eq!(snap1.buckets[0].pacing.state, PacingState::PushHard);
        assert_eq!(snap1.alerts.len(), 1);
        assert_eq!(snap1.provider_errors.len(), 1);
        assert_eq!(snap1.provider_errors[0].provider, "zai");

        // Second call within TTL hits cache and supports filtering
        let snap2 = engine
            .collect_at(
                Some(QuotaProviderKind::Codex),
                false,
                now + Duration::seconds(10),
            )
            .await
            .unwrap();
        assert!(snap2.from_cache);
        assert_eq!(snap2.buckets.len(), 1);
        assert!(snap2.provider_errors.is_empty());

        // --no-cache bypasses cache
        let snap3 = engine
            .collect_at(None, true, now + Duration::seconds(10))
            .await
            .unwrap();
        assert!(!snap3.from_cache);
    }

    #[tokio::test]
    async fn test_cached_omp_rows_hidden_once_omp_disabled() {
        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
        let resets_at = now + Duration::minutes(60);
        let mut cfg = QuotaConfig {
            cache_ttl_secs: 60,
            cache_path: Some(dir.path().join("cache.json")),
            ..QuotaConfig::default()
        };
        cfg.omp.enabled = true;
        let providers = || -> Vec<Box<dyn QuotaProvider>> {
            vec![
                Box::new(OkProvider {
                    kind: QuotaProviderKind::Omp,
                    used_pct: 50.0,
                    resets_at,
                }),
                Box::new(OkProvider {
                    kind: QuotaProviderKind::Codex,
                    used_pct: 50.0,
                    resets_at,
                }),
            ]
        };

        let first = QuotaEngine::with_providers(cfg.clone(), providers())
            .collect_at(None, false, now)
            .await
            .unwrap();
        assert!(first.buckets.iter().any(|b| b.provider == "omp"));

        cfg.omp.enabled = false;
        let later = now + Duration::seconds(10);
        let engine = QuotaEngine::with_providers(cfg, providers());
        let cached = engine.collect_at(None, false, later).await.unwrap();
        assert!(cached.from_cache);
        assert!(cached.buckets.iter().all(|b| b.provider != "omp"));
        assert!(cached.alerts.iter().all(|a| a.provider != "omp"));
        assert!(cached.buckets.iter().any(|b| b.provider == "codex"));
    }

    #[tokio::test]
    async fn test_engine_collect_alerts_deduplicates_and_dispatches_webhook() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hook_url = format!("http://{addr}/alerts");
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                let n = socket.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    let end = pos + 4;
                    header_end = Some(end);
                    let hdr = String::from_utf8_lossy(&raw[..end]);
                    for line in hdr.lines() {
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("content-length")
                        {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && raw.len() >= end + content_len
                {
                    break;
                }
            }
            let reply = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            socket.write_all(reply.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();
            String::from_utf8_lossy(&raw).to_string()
        });

        let dir = TempDir::new().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
        let resets_at = now + Duration::minutes(60);

        let cfg = QuotaConfig {
            cache_ttl_secs: 0,
            cache_path: Some(dir.path().join("cache.json")),
            alerts: crate::config::AlertConfig {
                cooldown_secs: 1800,
                state_path: Some(dir.path().join("alerts-state.json")),
                webhook_url: Some(hook_url),
                webhook_timeout_secs: 5,
                ..Default::default()
            },
            ..QuotaConfig::default()
        };

        let engine = QuotaEngine::with_providers(
            cfg,
            vec![Box::new(OkProvider {
                kind: QuotaProviderKind::Codex,
                used_pct: 50.0,
                resets_at,
            })],
        );

        let first = engine
            .collect_alerts_at(None, true, true, now)
            .await
            .unwrap();
        assert_eq!(first.alerts.len(), 1);
        assert!(first.provider_errors.is_empty());

        // Second check within cooldown returns 0 newly emitted alerts and sends no second webhook
        let second = engine
            .collect_alerts_at(None, true, true, now + Duration::minutes(5))
            .await
            .unwrap();
        assert!(second.alerts.is_empty());

        let req = handle.await.unwrap();
        assert!(req.starts_with("POST /alerts "));
        assert!(req.contains("ccstat.quota.alerts"));
    }
}
