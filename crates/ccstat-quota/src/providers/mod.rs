//! Built-in quota provider adapters.

pub mod antigravity;
pub mod claude;
pub mod cliproxy;
pub mod codex;
pub mod zai;

pub use antigravity::AntigravityQuotaProvider;
pub use claude::ClaudeQuotaProvider;
pub use cliproxy::CliproxyQuotaProvider;
pub use codex::CodexQuotaProvider;
pub use zai::ZaiQuotaProvider;
