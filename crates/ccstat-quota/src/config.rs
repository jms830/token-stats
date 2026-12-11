//! Quota configuration loading with safe defaults and zero secret exposure.

use crate::pacing::PacingThresholds;
use ccstat_core::error::{CcstatError, Result};
use serde::{Deserialize, Serialize};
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

impl std::fmt::Debug for ZaiQuotaConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let masked_key = self
            .api_key
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|_| "[REDACTED]");
        f.debug_struct("ZaiQuotaConfig")
            .field("enabled", &self.enabled)
            .field("base_url", &self.base_url)
            .field("api_key_env", &self.api_key_env)
            .field("api_key", &masked_key)
            .field("organization", &self.organization)
            .field("project", &self.project)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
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

    /// Resolve the cache file path (`~/.cache/ccstat/quota-snapshot.json` by default).
    pub fn resolved_cache_path(&self) -> PathBuf {
        if let Some(ref custom) = self.cache_path {
            return custom.clone();
        }
        let base = dirs::cache_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("ccstat").join("quota-snapshot.json")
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

        if let Some(quota) = wrapper.quota {
            return Ok(quota);
        }

        toml::from_str::<QuotaConfig>(contents).map_err(|e| {
            CcstatError::Config(format!(
                "Failed to decode quota config {}: {e}",
                path.display()
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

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
}
