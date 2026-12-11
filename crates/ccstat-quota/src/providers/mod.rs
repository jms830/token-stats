//! Built-in quota provider adapters.

pub mod antigravity;
pub mod codex;
pub mod zai;

pub use antigravity::AntigravityQuotaProvider;
pub use codex::CodexQuotaProvider;
pub use zai::ZaiQuotaProvider;
