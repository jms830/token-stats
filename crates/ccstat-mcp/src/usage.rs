//! Compact local token spend and active 5-hour block summarization for MCP tools.

use async_trait::async_trait;
use ccstat_core::error::Result;
use ccstat_core::provider::ProviderDataLoader;
use ccstat_core::types::{CostMode, UsageEntry};
use ccstat_pricing::{CostCalculator, PricingFetcher};
use ccstat_provider_claude::data_loader::DataLoader as ClaudeLoader;
use ccstat_provider_codex::DataLoader as CodexLoader;
use chrono::{DateTime, Duration, TimeZone, Utc};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Schema version for MCP `ccstat_usage_summary` payloads.
pub const USAGE_SUMMARY_SCHEMA_VERSION: u32 = 1;

/// Daily rollup row included in [`UsageSummaryPayload`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyUsageSummaryRow {
    pub date: String,
    pub tokens: u64,
    pub cost_usd: f64,
    pub models: Vec<String>,
}

/// Top-model spend breakdown included in [`UsageSummaryPayload`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelUsageSummaryRow {
    pub model: String,
    pub tokens: u64,
    pub cost_usd: f64,
}

/// Summary of the currently active 5-hour Claude/Codex billing block if any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveBlockSummary {
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub tokens: u64,
    pub cost_usd: f64,
    pub minutes_remaining: i64,
}

/// Structured usage summary returned by `ccstat_usage_summary`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageSummaryPayload {
    pub schema_version: u32,
    pub generated_at: DateTime<Utc>,
    pub days: u32,
    pub provider: String,
    pub total_tokens: u64,
    pub total_cost_usd: f64,
    pub daily: Vec<DailyUsageSummaryRow>,
    pub top_models: Vec<ModelUsageSummaryRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_block: Option<ActiveBlockSummary>,
}

/// Abstraction for usage summarization to enable isolated unit testing.
#[async_trait]
pub trait UsageSummaryProvider: Send + Sync {
    async fn summarize(
        &self,
        days: u32,
        provider: &str,
        now: DateTime<Utc>,
    ) -> Result<UsageSummaryPayload>;
}

/// Reads local Claude and Codex JSONL logs and computes compact spend & block summaries.
#[derive(Debug, Clone, Default)]
pub struct DefaultUsageSummaryProvider;

#[async_trait]
impl UsageSummaryProvider for DefaultUsageSummaryProvider {
    async fn summarize(
        &self,
        days: u32,
        provider: &str,
        now: DateTime<Utc>,
    ) -> Result<UsageSummaryPayload> {
        let clamped_days = days.clamp(1, 365);
        let start_day = (now.date_naive() - Duration::days((clamped_days - 1) as i64))
            .and_hms_opt(0, 0, 0)
            .expect("valid midnight");
        let window_start = Utc.from_utc_datetime(&start_day);
        let block_cutoff = now - Duration::hours(10);
        let scan_since = if block_cutoff < window_start {
            block_cutoff
        } else {
            window_start
        };

        let mut entries: Vec<UsageEntry> = Vec::new();
        if (provider == "all" || provider == "claude")
            && let Ok(loader) = ClaudeLoader::new().await
        {
            let stream = loader.load_usage_entries_parallel();
            tokio::pin!(stream);
            while let Some(item) = stream.next().await {
                if let Ok(entry) = item
                    && *entry.timestamp.inner() >= scan_since
                {
                    entries.push(entry);
                }
            }
        }

        if (provider == "all" || provider == "codex")
            && let Ok(loader) = CodexLoader::new().await
        {
            let mut stream = loader.load_entries();
            while let Some(item) = stream.next().await {
                if let Ok(entry) = item
                    && *entry.timestamp.inner() >= scan_since
                {
                    entries.push(entry);
                }
            }
        }

        let fetcher = Arc::new(PricingFetcher::new(true).await);
        let calculator = CostCalculator::new(fetcher);
        let mut costs = Vec::with_capacity(entries.len());
        for entry in &entries {
            let cost = calculator
                .calculate_with_mode(
                    &entry.tokens,
                    &entry.model,
                    entry.total_cost,
                    CostMode::Auto,
                )
                .await
                .unwrap_or(0.0);
            costs.push(cost);
        }

        Ok(summarize_entries(
            &entries,
            &costs,
            clamped_days,
            provider,
            now,
        ))
    }
}

fn truncate_to_hour(dt: DateTime<Utc>) -> DateTime<Utc> {
    let secs = dt.timestamp().div_euclid(3600) * 3600;
    Utc.timestamp_opt(secs, 0).single().unwrap_or(dt)
}

/// Pure aggregator computing daily, top-model, and active 5h block summaries from pre-priced entries.
pub fn summarize_entries(
    entries: &[UsageEntry],
    costs: &[f64],
    days: u32,
    provider: &str,
    now: DateTime<Utc>,
) -> UsageSummaryPayload {
    let clamped_days = days.clamp(1, 365);
    let start_naive = now.date_naive() - Duration::days((clamped_days - 1) as i64);
    let window_start = Utc.from_utc_datetime(&start_naive.and_hms_opt(0, 0, 0).unwrap());
    let window_end = now + Duration::minutes(5);

    let mut daily_map: BTreeMap<String, (u64, f64, BTreeSet<String>)> = BTreeMap::new();
    let mut model_map: BTreeMap<String, (u64, f64)> = BTreeMap::new();
    let mut total_tokens = 0u64;
    let mut total_cost_usd = 0.0f64;

    let mut chronological: Vec<(DateTime<Utc>, u64, f64)> = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let ts = *entry.timestamp.inner();
        let cost = costs.get(idx).copied().unwrap_or(0.0);
        let tokens = entry.tokens.total();

        if ts <= window_end {
            chronological.push((ts, tokens, cost));
        }

        if ts >= window_start && ts <= window_end {
            total_tokens = total_tokens.saturating_add(tokens);
            total_cost_usd += cost;

            let date_key = entry.timestamp.to_daily_date().format("%Y-%m-%d");
            let day_row = daily_map
                .entry(date_key)
                .or_insert_with(|| (0, 0.0, BTreeSet::new()));
            day_row.0 = day_row.0.saturating_add(tokens);
            day_row.1 += cost;
            day_row.2.insert(entry.model.as_str().to_string());

            let model_row = model_map
                .entry(entry.model.as_str().to_string())
                .or_insert((0, 0.0));
            model_row.0 = model_row.0.saturating_add(tokens);
            model_row.1 += cost;
        }
    }

    let daily: Vec<DailyUsageSummaryRow> = daily_map
        .into_iter()
        .map(|(date, (tokens, cost_usd, models))| DailyUsageSummaryRow {
            date,
            tokens,
            cost_usd,
            models: models.into_iter().collect(),
        })
        .collect();

    let mut top_models: Vec<ModelUsageSummaryRow> = model_map
        .into_iter()
        .map(|(model, (tokens, cost_usd))| ModelUsageSummaryRow {
            model,
            tokens,
            cost_usd,
        })
        .collect();
    top_models.sort_by(|a, b| {
        b.cost_usd
            .total_cmp(&a.cost_usd)
            .then_with(|| b.tokens.cmp(&a.tokens))
            .then_with(|| a.model.cmp(&b.model))
    });
    top_models.truncate(5);

    chronological.sort_by_key(|item| item.0);
    let five_hours = Duration::hours(5);
    let mut blocks: Vec<(DateTime<Utc>, DateTime<Utc>, u64, f64)> = Vec::new();
    for (ts, tokens, cost) in chronological {
        if let Some(last) = blocks.last_mut()
            && ts < last.1
        {
            last.2 = last.2.saturating_add(tokens);
            last.3 += cost;
            continue;
        }
        let start = truncate_to_hour(ts);
        blocks.push((start, start + five_hours, tokens, cost));
    }

    let active_block = blocks
        .into_iter()
        .rev()
        .find(|(start, end, _, _)| now >= *start && now < *end)
        .map(
            |(start_time, end_time, tokens, cost_usd)| ActiveBlockSummary {
                start_time,
                end_time,
                tokens,
                cost_usd,
                minutes_remaining: (end_time - now).num_minutes().max(0),
            },
        );

    UsageSummaryPayload {
        schema_version: USAGE_SUMMARY_SCHEMA_VERSION,
        generated_at: now,
        days: clamped_days,
        provider: provider.to_string(),
        total_tokens,
        total_cost_usd,
        daily,
        top_models,
        active_block,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccstat_core::types::{ISOTimestamp, ModelName, SessionId, TokenCounts};

    fn make_entry(ts: DateTime<Utc>, model: &str, input: u64, output: u64) -> UsageEntry {
        UsageEntry {
            session_id: SessionId::new("sess-1"),
            timestamp: ISOTimestamp::new(ts),
            model: ModelName::new(model),
            tokens: TokenCounts::new(input, output, 0, 0),
            total_cost: None,
            project: None,
            instance_id: None,
        }
    }

    #[test]
    fn test_summarize_entries_multi_day_and_active_block() {
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 12, 30, 0).unwrap();
        let entries = vec![
            // Outside 2-day window (3 days ago) and outside active 5h block
            make_entry(now - Duration::days(3), "claude-3-5-haiku", 100, 50),
            // Yesterday
            make_entry(
                Utc.with_ymd_and_hms(2026, 12, 10, 15, 0, 0).unwrap(),
                "claude-sonnet-4-5",
                1000,
                500,
            ),
            // Active 5h block (started 10:00 -> ends 15:00)
            make_entry(
                Utc.with_ymd_and_hms(2026, 12, 11, 10, 20, 0).unwrap(),
                "claude-opus-4-1",
                2000,
                1000,
            ),
        ];
        let costs = vec![0.01, 0.25, 1.50];

        let summary = summarize_entries(&entries, &costs, 2, "all", now);
        assert_eq!(summary.schema_version, USAGE_SUMMARY_SCHEMA_VERSION);
        assert_eq!(summary.days, 2);
        assert_eq!(summary.total_tokens, 4500);
        assert!((summary.total_cost_usd - 1.75).abs() < 1e-9);
        assert_eq!(summary.daily.len(), 2);
        assert_eq!(summary.top_models[0].model, "claude-opus-4-1");

        let block = summary.active_block.unwrap();
        assert_eq!(
            block.start_time,
            Utc.with_ymd_and_hms(2026, 12, 11, 10, 0, 0).unwrap()
        );
        assert_eq!(
            block.end_time,
            Utc.with_ymd_and_hms(2026, 12, 11, 15, 0, 0).unwrap()
        );
        assert_eq!(block.tokens, 3000);
        assert_eq!(block.minutes_remaining, 150);
    }

    #[test]
    fn test_summarize_entries_expired_block_returns_none() {
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 16, 0, 0).unwrap();
        let entries = vec![make_entry(
            Utc.with_ymd_and_hms(2026, 12, 11, 10, 15, 0).unwrap(),
            "claude-sonnet-4-5",
            1000,
            200,
        )];
        let summary = summarize_entries(&entries, &[0.10], 7, "claude", now);
        assert!(summary.active_block.is_none());
        assert_eq!(summary.total_tokens, 1200);
    }
}
