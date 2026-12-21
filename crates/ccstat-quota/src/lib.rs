//! Live quota collection, tokenmaxx pacing engine, and snapshot caching.

pub mod account;
pub mod alerts;
pub mod cache;
pub mod config;
pub mod engine;
pub mod http_server;
pub mod pacing;
pub mod prompt;
pub mod provider;
pub mod providers;
pub mod types;

pub use account::AccountConfig;
pub use alerts::{
    ALERT_STATE_SCHEMA_VERSION, AlertBucketRecord, AlertStateFile, AlertStore, WebhookAlertPayload,
    dispatch_alert_webhook, dispatch_alert_webhook_with_env,
};
pub use cache::QuotaCache;
pub use config::{
    AlertConfig, AntigravityQuotaConfig, ClaudeQuotaConfig, CliproxyHubConfig, CliproxyQuotaConfig,
    CodexQuotaConfig, OmpQuotaConfig, QuotaConfig, T3CodeConfig, ZaiQuotaConfig,
};
pub use engine::QuotaEngine;
pub use http_server::{
    QuotaHttpServer, T3HttpQuotaAccount, T3HttpQuotaResponse, T3HttpQuotaWindow,
    snapshot_to_t3_http_quota,
};
pub use pacing::{PacingThresholds, build_alerts, compute_pacing};
pub use prompt::{
    DEFAULT_PROMPT_TEMPLATE, PROMPT_TEMPLATE_FILE, PromptTemplate, load_prompt_template,
    prompt_template_path, render_kickoff_prompt, reset_prompt_template, save_prompt_template,
};
pub use provider::{ProviderFetchOutcome, QuotaProvider, RawQuotaBucket};
pub use types::{
    PacingMetrics, PacingState, ProviderQuotaError, QUOTA_SCHEMA_VERSION, QuotaBucket,
    QuotaProviderKind, QuotaSnapshot, SuggestedAction, TokenmaxxAlert, format_duration_short,
    format_window_label,
};
