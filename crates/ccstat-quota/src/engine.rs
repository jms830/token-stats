//! Quota collection orchestrator combining providers, pacing math, and caching.

use crate::cache::QuotaCache;
use crate::config::QuotaConfig;
use crate::pacing::{build_alerts, compute_pacing};
use crate::provider::QuotaProvider;
use crate::providers::{
    AntigravityQuotaProvider, ClaudeQuotaProvider, CliproxyQuotaProvider, CodexQuotaProvider,
    ZaiQuotaProvider,
};
use crate::types::{
    ProviderQuotaError, QUOTA_SCHEMA_VERSION, QuotaBucket, QuotaProviderKind, QuotaSnapshot,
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
            providers.push(Box::new(ClaudeQuotaProvider::new(config.claude.clone())));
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
        if !no_cache && let Some(cached) = self.cache.read_fresh(now, self.config.cache_ttl_secs) {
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
                    source: raw.source,
                    fetched_at: raw.observed_at,
                    pacing,
                });
            }
        }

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
}
