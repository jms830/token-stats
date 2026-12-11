//! Quota provider trait and raw provider response model.

use crate::types::{ProviderQuotaError, QuotaProviderKind};
use async_trait::async_trait;
use chrono::{DateTime, Utc};

/// Raw un-paced quota window returned by an individual [`QuotaProvider`].
#[derive(Debug, Clone, PartialEq)]
pub struct RawQuotaBucket {
    pub id: String,
    pub provider: String,
    pub account: String,
    pub group: Option<String>,
    pub window_label: String,
    pub window_minutes: Option<u64>,
    pub used_pct: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub credits_balance: Option<f64>,
    pub plan_type: Option<String>,
    pub source: String,
    pub observed_at: DateTime<Utc>,
}

/// Asynchronous quota source adapter.
#[async_trait]
pub trait QuotaProvider: Send + Sync {
    /// Identify which provider kind this adapter supplies.
    fn kind(&self) -> QuotaProviderKind;

    /// Collect all current quota windows from this source.
    async fn fetch(&self) -> std::result::Result<Vec<RawQuotaBucket>, ProviderQuotaError>;
}
