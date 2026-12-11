//! Stdio MCP JSON-RPC 2.0 server for `ccstat` quota, alerts, and usage summaries.

pub mod server;
pub mod usage;

pub use server::McpServer;
pub use usage::{
    ActiveBlockSummary, DailyUsageSummaryRow, DefaultUsageSummaryProvider, ModelUsageSummaryRow,
    USAGE_SUMMARY_SCHEMA_VERSION, UsageSummaryPayload, UsageSummaryProvider, summarize_entries,
};
