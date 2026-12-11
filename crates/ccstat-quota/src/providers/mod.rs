//! Built-in quota provider adapters.

pub mod antigravity;
pub mod codex;

pub use antigravity::AntigravityQuotaProvider;
pub use codex::CodexQuotaProvider;
