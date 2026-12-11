//! Stdio MCP JSON-RPC 2.0 server for `ccstat` quota, alerts, and usage summaries.

pub mod server;
pub mod ui;
pub mod usage;

pub use server::McpServer;
pub use ui::{MCP_APP_MIME_TYPE, QUOTA_APP_URI, render_quota_mcp_app_html, safe_embed_json};
pub use usage::{
    ActiveBlockSummary, DailyUsageSummaryRow, DefaultUsageSummaryProvider, ModelUsageSummaryRow,
    USAGE_SUMMARY_SCHEMA_VERSION, UsageSummaryPayload, UsageSummaryProvider, summarize_entries,
};
