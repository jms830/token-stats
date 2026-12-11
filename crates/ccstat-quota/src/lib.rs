//! Live quota collection, tokenmaxx pacing engine, and snapshot caching.

pub mod alerts;
pub mod cache;
pub mod config;
pub mod engine;
pub mod pacing;
pub mod provider;
pub mod providers;
pub mod types;

pub use alerts::{
    ALERT_STATE_SCHEMA_VERSION, AlertBucketRecord, AlertStateFile, AlertStore, WebhookAlertPayload,
    dispatch_alert_webhook, dispatch_alert_webhook_with_env,
};
pub use cache::QuotaCache;
pub use config::{
    AlertConfig, AntigravityQuotaConfig, ClaudeQuotaConfig, CliproxyHubConfig, CliproxyQuotaConfig,
    CodexQuotaConfig, QuotaConfig, ZaiQuotaConfig,
};
pub use engine::QuotaEngine;
pub use pacing::{PacingThresholds, build_alerts, compute_pacing};
pub use provider::{ProviderFetchOutcome, QuotaProvider, RawQuotaBucket};
pub use types::{
    PacingMetrics, PacingState, ProviderQuotaError, QUOTA_SCHEMA_VERSION, QuotaBucket,
    QuotaProviderKind, QuotaSnapshot, SuggestedAction, TokenmaxxAlert, format_duration_short,
    format_window_label,
};
