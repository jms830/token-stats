//! Quota configuration loading with safe defaults and zero secret exposure.

use crate::account::AccountConfig;
use crate::pacing::PacingThresholds;
use ccstat_core::error::{CcstatError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Codex local telemetry quota configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexQuotaConfig {
    pub enabled: bool,
    pub sessions_dir: Option<PathBuf>,
    pub max_files_to_scan: usize,
}

impl Default for CodexQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sessions_dir: None,
            max_files_to_scan: 20,
        }
    }
}

/// Antigravity (`agy usage --json`) quota configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AntigravityQuotaConfig {
    pub enabled: bool,
    pub binary_path: Option<PathBuf>,
    pub timeout_secs: u64,
}

impl Default for AntigravityQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            binary_path: None,
            timeout_secs: 15,
        }
    }
}

/// oh-my-pi (`omp usage --json`) quota configuration.
///
/// Opt-in: disabled by default, so an installed `omp` binary is never executed unless
/// `[quota.omp] enabled = true` is set. Once enabled, a machine without `omp` still yields no
/// buckets and no error.
///
/// `binary_path` (or `CCSTAT_OMP_BIN`) names an exact file; a relative value is resolved
/// against the current directory, never looked up on `PATH`. Without it, `omp` is searched on
/// `PATH`, then in `~/.local/bin` and `~/.bun/bin`; on Unix those discovered candidates must be
/// regular files with an executable bit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OmpQuotaConfig {
    pub enabled: bool,
    pub binary_path: Option<PathBuf>,
    pub timeout_secs: u64,
}

impl Default for OmpQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            binary_path: None,
            timeout_secs: 20,
        }
    }
}

/// Z.ai (Zhipu GLM) Coding Plan quota configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZaiQuotaConfig {
    pub enabled: bool,
    pub base_url: String,
    pub api_key_env: Option<String>,
    #[serde(skip_serializing)]
    pub api_key: Option<String>,
    pub organization: Option<String>,
    pub project: Option<String>,
    pub timeout_secs: u64,
}

impl Default for ZaiQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_url: "https://api.z.ai".to_string(),
            api_key_env: None,
            api_key: None,
            organization: None,
            project: None,
            timeout_secs: 15,
        }
    }
}

fn redact_debug_secret(val: Option<&str>) -> Option<&'static str> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|_| "[REDACTED]")
}

impl std::fmt::Debug for ZaiQuotaConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZaiQuotaConfig")
            .field("enabled", &self.enabled)
            .field("base_url", &self.base_url)
            .field("api_key_env", &self.api_key_env)
            .field("api_key", &redact_debug_secret(self.api_key.as_deref()))
            .field("organization", &self.organization)
            .field("project", &self.project)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// Individual CLIProxyAPI management hub endpoint configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CliproxyHubConfig {
    pub label: String,
    pub url: String,
    pub management_key_env: Option<String>,
    #[serde(skip_serializing)]
    pub management_key: Option<String>,
    pub api_version: String,
    pub enabled: bool,
}

impl Default for CliproxyHubConfig {
    fn default() -> Self {
        Self {
            label: "cliproxy".to_string(),
            url: String::new(),
            management_key_env: None,
            management_key: None,
            api_version: "auto".to_string(),
            enabled: true,
        }
    }
}

impl std::fmt::Debug for CliproxyHubConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CliproxyHubConfig")
            .field("label", &self.label)
            .field("url", &self.url)
            .field("management_key_env", &self.management_key_env)
            .field(
                "management_key",
                &redact_debug_secret(self.management_key.as_deref()),
            )
            .field("api_version", &self.api_version)
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// CLIProxyAPI multi-account hub quota configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CliproxyQuotaConfig {
    pub enabled: bool,
    pub hubs: Vec<CliproxyHubConfig>,
    pub import_t3_settings: bool,
    pub t3_settings_path: Option<PathBuf>,
    pub timeout_secs: u64,
}

impl Default for CliproxyQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hubs: Vec::new(),
            import_t3_settings: false,
            t3_settings_path: None,
            timeout_secs: 15,
        }
    }
}

/// Direct Claude OAuth and local 5-hour billing-block fallback quota configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeQuotaConfig {
    pub enabled: bool,
    pub oauth_usage_url: String,
    pub oauth_token_env: Option<String>,
    #[serde(skip_serializing)]
    pub oauth_token: Option<String>,
    pub credentials_path: Option<PathBuf>,
    pub use_oauth_api: bool,
    /// Use the real OAuth usage API automatically whenever a Claude Code login
    /// token is discoverable (`CLAUDE_CODE_OAUTH_TOKEN`, `~/.claude/.credentials.json`,
    /// or the macOS Keychain item `Claude Code-credentials`). Default `true`.
    pub auto_oauth: bool,
    pub fallback_local_blocks: bool,
    pub claude_data_dirs: Vec<PathBuf>,
    pub estimated_block_token_limit: u64,
    pub timeout_secs: u64,
}

impl Default for ClaudeQuotaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            oauth_usage_url: "https://api.anthropic.com/api/oauth/usage".to_string(),
            oauth_token_env: None,
            oauth_token: None,
            credentials_path: None,
            use_oauth_api: false,
            auto_oauth: true,
            fallback_local_blocks: true,
            claude_data_dirs: Vec::new(),
            estimated_block_token_limit: 5_000_000,
            timeout_secs: 15,
        }
    }
}

impl std::fmt::Debug for ClaudeQuotaConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeQuotaConfig")
            .field("enabled", &self.enabled)
            .field("oauth_usage_url", &self.oauth_usage_url)
            .field("oauth_token_env", &self.oauth_token_env)
            .field(
                "oauth_token",
                &redact_debug_secret(self.oauth_token.as_deref()),
            )
            .field("credentials_path", &self.credentials_path)
            .field("use_oauth_api", &self.use_oauth_api)
            .field("auto_oauth", &self.auto_oauth)
            .field("fallback_local_blocks", &self.fallback_local_blocks)
            .field("claude_data_dirs", &self.claude_data_dirs)
            .field(
                "estimated_block_token_limit",
                &self.estimated_block_token_limit,
            )
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// Stateful alert deduplication, cooldown, and webhook delivery configuration.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertConfig {
    pub cooldown_secs: u64,
    pub state_path: Option<PathBuf>,
    pub webhook_url: Option<String>,
    pub webhook_secret_env: Option<String>,
    #[serde(skip_serializing)]
    pub webhook_secret: Option<String>,
    pub webhook_timeout_secs: u64,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            cooldown_secs: 1_800,
            state_path: None,
            webhook_url: None,
            webhook_secret_env: None,
            webhook_secret: None,
            webhook_timeout_secs: 10,
        }
    }
}

impl std::fmt::Debug for AlertConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlertConfig")
            .field("cooldown_secs", &self.cooldown_secs)
            .field("state_path", &self.state_path)
            .field("webhook_url", &self.webhook_url)
            .field("webhook_secret_env", &self.webhook_secret_env)
            .field(
                "webhook_secret",
                &redact_debug_secret(self.webhook_secret.as_deref()),
            )
            .field("webhook_timeout_secs", &self.webhook_timeout_secs)
            .finish()
    }
}

/// Optional provider-to-T3-Code `providerInstanceId` mapping used by `ccstat serve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct T3CodeConfig {
    pub provider_instance_map: BTreeMap<String, String>,
}

impl Default for T3CodeConfig {
    fn default() -> Self {
        let mut map = BTreeMap::new();
        map.insert("codex".to_string(), "codex".to_string());
        map.insert("antigravity".to_string(), "antigravity".to_string());
        map.insert("claude".to_string(), "claudeAgent".to_string());
        map.insert("cliproxy".to_string(), "claude-cliproxyapi".to_string());
        Self {
            provider_instance_map: map,
        }
    }
}

/// Top-level quota engine configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuotaConfig {
    pub cache_ttl_secs: u64,
    pub cache_path: Option<PathBuf>,
    pub thresholds: PacingThresholds,
    pub codex: CodexQuotaConfig,
    pub antigravity: AntigravityQuotaConfig,
    pub zai: ZaiQuotaConfig,
    pub cliproxy: CliproxyQuotaConfig,
    pub claude: ClaudeQuotaConfig,
    pub omp: OmpQuotaConfig,
    pub alerts: AlertConfig,
    pub t3code: T3CodeConfig,
    /// Per-account name/short/order/hidden overrides keyed by `account_key` or `provider:account`.
    pub accounts: BTreeMap<String, AccountConfig>,
}

impl Default for QuotaConfig {
    fn default() -> Self {
        Self {
            cache_ttl_secs: 60,
            cache_path: None,
            thresholds: PacingThresholds::default(),
            codex: CodexQuotaConfig::default(),
            antigravity: AntigravityQuotaConfig::default(),
            zai: ZaiQuotaConfig::default(),
            cliproxy: CliproxyQuotaConfig::default(),
            claude: ClaudeQuotaConfig::default(),
            omp: OmpQuotaConfig::default(),
            alerts: AlertConfig::default(),
            t3code: T3CodeConfig::default(),
            accounts: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize)]
struct ConfigFileWrapper {
    quota: Option<QuotaConfig>,
}

impl QuotaConfig {
    /// Default configuration path (`~/.config/ccstat/config.toml`).
    pub fn default_config_path() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("ccstat").join("config.toml")
    }

    fn default_cache_dir() -> PathBuf {
        dirs::cache_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ccstat")
    }

    /// Resolve the cache file path (`~/.cache/ccstat/quota-snapshot.json` by default).
    pub fn resolved_cache_path(&self) -> PathBuf {
        if let Some(ref custom) = self.cache_path {
            return custom.clone();
        }
        Self::default_cache_dir().join("quota-snapshot.json")
    }

    /// Resolve the alert deduplication state file path (`~/.cache/ccstat/quota-alerts-state.json` by default).
    pub fn resolved_alert_state_path(&self) -> PathBuf {
        if let Some(ref custom) = self.alerts.state_path {
            return custom.clone();
        }
        Self::default_cache_dir().join("quota-alerts-state.json")
    }

    /// Load configuration from an explicit path or the default location.
    ///
    /// If `explicit_path` is `None` and the default config file does not exist,
    /// returns `QuotaConfig::default()`. If `explicit_path` is `Some(...)` and
    /// does not exist or cannot be parsed, returns `CcstatError::Config`.
    pub fn load(explicit_path: Option<&Path>) -> Result<Self> {
        let path = match explicit_path {
            Some(p) => {
                if !p.exists() {
                    return Err(CcstatError::Config(format!(
                        "Quota config file not found: {}",
                        p.display()
                    )));
                }
                p.to_path_buf()
            }
            None => {
                let default_path = Self::default_config_path();
                if !default_path.exists() {
                    return Ok(Self::default());
                }
                default_path
            }
        };

        let contents = std::fs::read_to_string(&path).map_err(|e| {
            CcstatError::Config(format!(
                "Failed to read quota config {}: {e}",
                path.display()
            ))
        })?;

        Self::parse_toml(&contents, &path)
    }

    fn parse_toml(contents: &str, path: &Path) -> Result<Self> {
        let wrapper: ConfigFileWrapper = toml::from_str(contents).map_err(|e| {
            CcstatError::Config(format!(
                "Invalid TOML in quota config {}: {e}",
                path.display()
            ))
        })?;

        if wrapper.quota.is_some() {
            return Self::validated(Self::merged_layout(contents, path)?, path);
        }

        let cfg = toml::from_str::<QuotaConfig>(contents).map_err(|e| {
            CcstatError::Config(format!(
                "Failed to decode quota config {}: {e}",
                path.display()
            ))
        })?;
        Self::validated(cfg, path)
    }

    /// Settings from a `[quota]` table, laid over any quota settings written at the root.
    /// A root-level file that gains `[quota.accounts."…"]` keeps its root settings, while
    /// `[quota]` wins where both set the same key.
    fn merged_layout(contents: &str, path: &Path) -> Result<Self> {
        let decode_err = |e: &dyn std::fmt::Display| {
            CcstatError::Config(format!(
                "Failed to decode quota config {}: {e}",
                path.display()
            ))
        };
        let mut root: toml::Table = toml::from_str(contents).map_err(|e| decode_err(&e))?;
        let Some(toml::Value::Table(quota)) = root.remove("quota") else {
            return Err(decode_err(&"`quota` must be a table"));
        };
        let mut merged = toml::Table::new();
        for key in QUOTA_KEYS {
            if let Some(value) = root.remove(key) {
                merged.insert(key.to_string(), value);
            }
        }
        merge_tables(&mut merged, quota);
        toml::Value::Table(merged)
            .try_into()
            .map_err(|e| decode_err(&e))
    }

    fn validated(cfg: Self, path: &Path) -> Result<Self> {
        for (key, account) in &cfg.accounts {
            account.validate(key).map_err(|e| {
                CcstatError::Config(format!("Invalid quota config {}: {e}", path.display()))
            })?;
        }
        Ok(cfg)
    }
}

/// Root keys that are quota settings (the fields of [`QuotaConfig`]); anything else at the
/// root of the config file is not ours.
const QUOTA_KEYS: [&str; 12] = [
    "cache_ttl_secs",
    "cache_path",
    "thresholds",
    "codex",
    "antigravity",
    "zai",
    "cliproxy",
    "claude",
    "omp",
    "alerts",
    "t3code",
    "accounts",
];

/// Recursively lay `over` onto `base`; `over` wins on conflicts.
fn merge_tables(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(over_inner)) => {
                merge_tables(inner, over_inner);
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn quota_keys_cover_every_config_field() {
        let cfg = QuotaConfig {
            cache_path: Some(PathBuf::from("/tmp/x")),
            ..QuotaConfig::default()
        };
        let value = toml::Value::try_from(cfg).unwrap();
        for key in value.as_table().unwrap().keys() {
            assert!(
                QUOTA_KEYS.contains(&key.as_str()),
                "QUOTA_KEYS is missing `{key}`"
            );
        }
    }

    #[test]
    fn root_settings_survive_an_added_quota_table() {
        let body = r#"
cache_ttl_secs = 30

[omp]
enabled = true

[quota]
cache_ttl_secs = 90

[quota.accounts."claude:default"]
name = "Work"
"#;
        let cfg = QuotaConfig::parse_toml(body, Path::new("mixed.toml")).unwrap();
        assert!(cfg.omp.enabled, "root-level [omp] must not be dropped");
        assert_eq!(cfg.cache_ttl_secs, 90, "[quota] wins on conflicts");
        assert_eq!(cfg.accounts["claude:default"].name.as_deref(), Some("Work"));
    }

    #[test]
    fn test_missing_explicit_config_errors() {
        let err = QuotaConfig::load(Some(Path::new("/nonexistent/ccstat/config.toml")));
        assert!(matches!(err, Err(CcstatError::Config(_))));
    }

    #[test]
    fn test_parse_quota_section_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota]
cache_ttl_secs = 120

[quota.codex]
enabled = true
max_files_to_scan = 10

[quota.thresholds]
upgrade_min_surplus_pct = 25.0
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert_eq!(cfg.cache_ttl_secs, 120);
        assert_eq!(cfg.codex.max_files_to_scan, 10);
        assert!((cfg.thresholds.upgrade_min_surplus_pct - 25.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_parse_root_level_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("quota.toml");
        std::fs::write(
            &path,
            r#"
cache_ttl_secs = 45

[codex]
enabled = false
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert_eq!(cfg.cache_ttl_secs, 45);
        assert!(!cfg.codex.enabled);
    }

    #[test]
    fn test_parse_antigravity_section_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.antigravity]
enabled = false
binary_path = "/custom/bin/agy"
timeout_secs = 7
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert!(!cfg.antigravity.enabled);
        assert_eq!(
            cfg.antigravity.binary_path,
            Some(PathBuf::from("/custom/bin/agy"))
        );
        assert_eq!(cfg.antigravity.timeout_secs, 7);
    }

    #[test]
    fn test_parse_omp_section_toml_and_default_disabled() {
        // Opt-in: never run an installed `omp` unless the user enables it.
        assert!(!QuotaConfig::default().omp.enabled);
        let partial =
            QuotaConfig::parse_toml("[quota.omp]\ntimeout_secs = 3\n", Path::new("x.toml"))
                .unwrap();
        assert!(!partial.omp.enabled);

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.omp]
enabled = true
binary_path = "/custom/bin/omp"
timeout_secs = 5
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert!(cfg.omp.enabled);
        assert_eq!(cfg.omp.binary_path, Some(PathBuf::from("/custom/bin/omp")));
        assert_eq!(cfg.omp.timeout_secs, 5);
    }

    #[test]
    fn test_parse_zai_section_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.zai]
enabled = false
base_url = "https://open.bigmodel.cn"
api_key_env = "CUSTOM_ZAI_KEY"
api_key = "inline-secret-value"
organization = "org-123"
project = "proj-456"
timeout_secs = 9
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert!(!cfg.zai.enabled);
        assert_eq!(cfg.zai.base_url, "https://open.bigmodel.cn");
        assert_eq!(cfg.zai.api_key_env.as_deref(), Some("CUSTOM_ZAI_KEY"));
        assert_eq!(cfg.zai.api_key.as_deref(), Some("inline-secret-value"));
        assert_eq!(cfg.zai.organization.as_deref(), Some("org-123"));
        assert_eq!(cfg.zai.project.as_deref(), Some("proj-456"));
        assert_eq!(cfg.zai.timeout_secs, 9);
    }

    #[test]
    fn test_zai_config_redacts_api_key_in_debug_and_serialization() {
        let secret = "zai_super_secret_token_987654";
        let cfg = QuotaConfig {
            zai: ZaiQuotaConfig {
                api_key: Some(secret.to_string()),
                ..Default::default()
            },
            ..Default::default()
        };

        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains(secret));
        assert!(dbg.contains("[REDACTED]"));

        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains(secret));

        let toml_str = toml::to_string(&cfg).unwrap();
        assert!(!toml_str.contains(secret));
    }

    #[test]
    fn test_shipped_cliproxy_example_config_parses() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../integrations/herdr-desktop-tokenmaxx/ccstat-cliproxy.example.toml");
        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert!(cfg.cliproxy.enabled);
        assert!(!cfg.cliproxy.import_t3_settings);
        assert_eq!(cfg.cliproxy.hubs.len(), 1);
        let hub = &cfg.cliproxy.hubs[0];
        assert_eq!(hub.api_version, "auto");
        assert!(hub.enabled);
        assert_eq!(hub.management_key.as_deref(), Some(""));
        assert!(hub.management_key_env.is_none());
    }

    #[test]
    fn test_parse_cliproxy_and_claude_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.cliproxy]
enabled = true
import_t3_settings = true
t3_settings_path = "/tmp/t3-settings.json"
timeout_secs = 12

[[quota.cliproxy.hubs]]
label = "Home-CLIProxyAPI"
url = "https://hub.example.ts.net:8317"
management_key_env = "HUB_MGMT_KEY"
api_version = "v8"
enabled = true

[quota.claude]
enabled = true
use_oauth_api = true
oauth_usage_url = "http://127.0.0.1:9000/api/oauth/usage"
oauth_token_env = "CLAUDE_OAUTH_TEST"
fallback_local_blocks = false
estimated_block_token_limit = 8000000
timeout_secs = 8
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert!(cfg.cliproxy.import_t3_settings);
        assert_eq!(
            cfg.cliproxy.t3_settings_path,
            Some(PathBuf::from("/tmp/t3-settings.json"))
        );
        assert_eq!(cfg.cliproxy.timeout_secs, 12);
        assert_eq!(cfg.cliproxy.hubs.len(), 1);
        assert_eq!(cfg.cliproxy.hubs[0].label, "Home-CLIProxyAPI");
        assert_eq!(cfg.cliproxy.hubs[0].api_version, "v8");

        assert!(cfg.claude.use_oauth_api);
        assert!(!cfg.claude.fallback_local_blocks);
        assert_eq!(cfg.claude.estimated_block_token_limit, 8_000_000);
        assert_eq!(cfg.claude.timeout_secs, 8);
    }

    #[test]
    fn test_cliproxy_and_claude_config_redacts_secrets() {
        let mgmt_secret = "mgmt_secret_value_abc123";
        let oauth_secret = "sk-ant-oat01-supersecret999";
        let cfg = QuotaConfig {
            cliproxy: CliproxyQuotaConfig {
                hubs: vec![CliproxyHubConfig {
                    label: "hub".to_string(),
                    url: "https://proxy.example".to_string(),
                    management_key: Some(mgmt_secret.to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            claude: ClaudeQuotaConfig {
                oauth_token: Some(oauth_secret.to_string()),
                ..Default::default()
            },
            ..Default::default()
        };

        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains(mgmt_secret));
        assert!(!dbg.contains(oauth_secret));
        assert!(dbg.contains("[REDACTED]"));

        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains(mgmt_secret));
        assert!(!json.contains(oauth_secret));

        let toml_str = toml::to_string(&cfg).unwrap();
        assert!(!toml_str.contains(mgmt_secret));
        assert!(!toml_str.contains(oauth_secret));
    }

    #[test]
    fn test_parse_alerts_section_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.alerts]
cooldown_secs = 900
state_path = "/tmp/custom-alerts.json"
webhook_url = "http://127.0.0.1:8080/hook"
webhook_secret_env = "ALERT_HOOK_SECRET"
webhook_timeout_secs = 4
"#,
        )
        .unwrap();

        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        assert_eq!(cfg.alerts.cooldown_secs, 900);
        assert_eq!(
            cfg.alerts.state_path,
            Some(PathBuf::from("/tmp/custom-alerts.json"))
        );
        assert_eq!(
            cfg.resolved_alert_state_path(),
            PathBuf::from("/tmp/custom-alerts.json")
        );
        assert_eq!(
            cfg.alerts.webhook_url.as_deref(),
            Some("http://127.0.0.1:8080/hook")
        );
        assert_eq!(
            cfg.alerts.webhook_secret_env.as_deref(),
            Some("ALERT_HOOK_SECRET")
        );
        assert_eq!(cfg.alerts.webhook_timeout_secs, 4);
    }

    #[test]
    fn test_parse_accounts_by_key_and_provider_account() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[quota.accounts."org:0123456789ab"]
name = "Work 1"
short = "1"
order = 1
hidden = false

[quota.accounts."omp:anthropic-99"]
hidden = true
"#,
        )
        .unwrap();
        let cfg = QuotaConfig::load(Some(&path)).unwrap();
        let by_key = &cfg.accounts["org:0123456789ab"];
        assert_eq!(by_key.name.as_deref(), Some("Work 1"));
        assert_eq!(by_key.short.as_deref(), Some("1"));
        assert_eq!(by_key.order, Some(1));
        assert!(!by_key.hidden);
        assert!(cfg.accounts["omp:anthropic-99"].hidden);
    }

    #[test]
    fn test_accounts_unknown_field_and_bad_short_are_errors() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[quota.accounts.\"org:x\"]\nnmae = \"typo\"\n").unwrap();
        let err = QuotaConfig::load(Some(&path)).unwrap_err().to_string();
        assert!(err.contains("nmae"), "{err}");

        std::fs::write(&path, "[quota.accounts.\"org:x\"]\nshort = \"toolong\"\n").unwrap();
        let err = QuotaConfig::load(Some(&path)).unwrap_err().to_string();
        assert!(err.contains("short"), "{err}");
    }

    #[test]
    fn test_alerts_config_redacts_webhook_secret() {
        let secret = "whsec_super_secret_alert_token_777";
        let cfg = QuotaConfig {
            alerts: AlertConfig {
                webhook_secret: Some(secret.to_string()),
                ..Default::default()
            },
            ..Default::default()
        };

        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains(secret));
        assert!(dbg.contains("[REDACTED]"));

        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains(secret));

        let toml_str = toml::to_string(&cfg).unwrap();
        assert!(!toml_str.contains(secret));
    }
}
