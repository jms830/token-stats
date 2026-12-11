//! Model tier classification for ccstat
//!
//! Classifies AI models into pricing/positioning tiers (Flagship, Mid, Big)
//! to support tier-aware terminal output.

use serde::{Deserialize, Serialize};

/// Model tier classification.
///
/// User-facing terminology uses "big" instead of "small" for the
/// lightweight/budget tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModelTier {
    Flagship,
    Mid,
    Big,
    Unknown,
}

impl ModelTier {
    /// Classify a model name into its tier.
    ///
    /// Matching is case-insensitive and substring-based. Classification order
    /// matters: flagship patterns are checked first, then mid, then big.
    /// Models containing "mini" that would otherwise match flagship or mid
    /// are downgraded to Big.
    pub fn from_model(model: &str) -> Self {
        let lower = model.to_lowercase();
        // "mini" as a standalone token, not inside "gemini" or "minimax"
        let has_mini = has_mini_token(&lower);

        // --- Flagship patterns ---
        if lower.contains("opus")
            || lower.contains("ultra")
            || is_flagship_gpt5(&lower)
            || is_flagship_o3(&lower)
            || is_flagship_o4(&lower)
            || lower.contains("gpt-4.5")
            || is_flagship_orchestrator(&lower)
            || is_flagship_claude4(&lower)
            || is_flagship_gemini(&lower)
        {
            return if has_mini {
                ModelTier::Big
            } else {
                ModelTier::Flagship
            };
        }

        // --- Mid patterns ---
        if lower.contains("sonnet")
            || lower.contains("gpt-4")
            || is_mid_gemini(&lower)
            || lower.contains("deepseek")
            || is_mid_glm(&lower)
        {
            return if has_mini {
                ModelTier::Big
            } else {
                ModelTier::Mid
            };
        }

        // --- Big patterns ---
        if lower.contains("haiku")
            || lower.contains("flash")
            || lower.contains("gpt-3")
            || lower.contains("hydrogen")
            || has_mini
        {
            return ModelTier::Big;
        }

        ModelTier::Unknown
    }

    /// Short display label for table rendering (lowercase).
    pub fn label(&self) -> &'static str {
        match self {
            Self::Flagship => "flagship",
            Self::Mid => "mid",
            Self::Big => "big",
            Self::Unknown => "unknown",
        }
    }
}

// ---------------------------------------------------------------------------
// Pattern helpers
// ---------------------------------------------------------------------------

/// Check for "mini" as a standalone token (e.g., "-mini", "mini-"),
/// avoiding false positives from substrings like "gemini" or "minimax".
fn has_mini_token(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    for (idx, _) in lower.match_indices("mini") {
        let before_is_boundary = idx == 0 || !bytes[idx - 1].is_ascii_alphabetic();
        let after_idx = idx + 4;
        let after_is_boundary = after_idx >= lower.len() || !bytes[after_idx].is_ascii_alphabetic();
        if before_is_boundary && after_is_boundary {
            return true;
        }
    }
    false
}

/// gpt-5 family (including gpt-5-codex, gpt-5.3-codex, gpt-5.4) is flagship,
/// unless downgraded by a standalone "mini" token.
fn is_flagship_gpt5(lower: &str) -> bool {
    lower.contains("gpt-5")
}

/// o3 family (not o3-mini) is flagship.
fn is_flagship_o3(lower: &str) -> bool {
    lower.contains("o3")
}

/// o4 family (not o4-mini) is flagship.
fn is_flagship_o4(lower: &str) -> bool {
    lower.contains("o4")
}

/// Orchestrator models (Neon, Carbon, Argon) are flagship.
fn is_flagship_orchestrator(lower: &str) -> bool {
    lower.contains("orchestrator")
        && (lower.contains("neon") || lower.contains("carbon") || lower.contains("argon"))
}

/// claude-4 models (excluding sonnet/haiku variants) are flagship.
fn is_flagship_claude4(lower: &str) -> bool {
    lower.contains("claude-4") && !lower.contains("sonnet") && !lower.contains("haiku")
}

/// Flagship Gemini models: gemini-2.5-pro and gemini-3 / gemini-4 (unless flash/hydrogen).
fn is_flagship_gemini(lower: &str) -> bool {
    if !lower.contains("gemini") {
        return false;
    }
    if lower.contains("2.5") && lower.contains("pro") {
        return true;
    }
    let is_gen3_or_4 = lower.contains("gemini-3")
        || lower.contains("gemini 3")
        || lower.contains("gemini-4")
        || lower.contains("gemini 4");
    is_gen3_or_4 && !lower.contains("flash") && !lower.contains("hydrogen")
}

/// Mid-tier gemini models (e.g., gemini-pro, gemini-1.5-pro, gemini-2.0-pro).
fn is_mid_gemini(lower: &str) -> bool {
    lower.contains("gemini")
        && lower.contains("pro")
        && !lower.contains("ultra")
        && !lower.contains("flash")
}

/// Mid-tier GLM models (glm-5, glm-4.7), excluding flash variants.
fn is_mid_glm(lower: &str) -> bool {
    (lower.contains("glm-5") || lower.contains("glm-4.7")) && !lower.contains("flash")
}

// ---------------------------------------------------------------------------
// Tier mix computation
// ---------------------------------------------------------------------------

/// Compute tier mix percentages from a list of model cost breakdowns.
///
/// Takes `model_breakdown` as a vec of (model_name, cost) tuples and returns
/// tier → percentage of total cost, sorted by cost descending, with only
/// tiers that have >0%.
pub fn compute_tier_mix(model_breakdown: &[(String, f64)]) -> Vec<(ModelTier, f64)> {
    let mut tier_costs: [f64; 4] = [0.0; 4]; // Flagship, Mid, Big, Unknown

    for (model, cost) in model_breakdown {
        let tier = ModelTier::from_model(model);
        let idx = match tier {
            ModelTier::Flagship => 0,
            ModelTier::Mid => 1,
            ModelTier::Big => 2,
            ModelTier::Unknown => 3,
        };
        tier_costs[idx] += cost;
    }

    let total: f64 = tier_costs.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }

    let tiers = [
        (ModelTier::Flagship, tier_costs[0]),
        (ModelTier::Mid, tier_costs[1]),
        (ModelTier::Big, tier_costs[2]),
        (ModelTier::Unknown, tier_costs[3]),
    ];

    let mut result: Vec<(ModelTier, f64)> = tiers
        .iter()
        .filter(|(_, cost)| *cost > 0.0)
        .map(|(tier, cost)| (*tier, cost / total))
        .collect();

    result.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    result
}

// ---------------------------------------------------------------------------
// Tier bar rendering
// ---------------------------------------------------------------------------

/// Render just the 8-character Unicode tier mix bar (`█` flagship, `▓` mid, `░` remaining).
///
/// `flagship_pct` and `mid_pct` are fractions in `0.0..=1.0`.
pub fn render_tier_blocks(flagship_pct: f64, mid_pct: f64) -> String {
    const BAR_WIDTH: usize = 8;

    let flagship_chars = (flagship_pct.clamp(0.0, 1.0) * BAR_WIDTH as f64).round() as usize;
    let mid_chars = (mid_pct.clamp(0.0, 1.0) * BAR_WIDTH as f64).round() as usize;

    // Clamp so we don't exceed bar width
    let flagship_chars = flagship_chars.min(BAR_WIDTH);
    let remaining = BAR_WIDTH.saturating_sub(flagship_chars);
    let mid_chars = mid_chars.min(remaining);
    let empty_chars = BAR_WIDTH.saturating_sub(flagship_chars + mid_chars);

    format!(
        "{}{}{}",
        "█".repeat(flagship_chars),
        "▓".repeat(mid_chars),
        "░".repeat(empty_chars),
    )
}

/// Render a tier mix bar like `"████▓▓░░  88%"`.
///
/// The bar is 8 characters wide using Unicode block characters:
/// - Full block (█) for flagship portion
/// - Medium shade (▓) for mid portion
/// - Light shade (░) for remaining
///
/// `flagship_pct` is 0.0–1.0 for the flagship tier percentage.
/// `mid_pct` is 0.0–1.0 for the mid tier percentage.
pub fn render_tier_bar(flagship_pct: f64, mid_pct: f64) -> String {
    let blocks = render_tier_blocks(flagship_pct, mid_pct);
    let total_pct = ((flagship_pct + mid_pct) * 100.0).round() as usize;
    format!("{} {:>3}%", blocks, total_pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- Flagship classification ---

    #[test]
    fn test_flagship_opus() {
        assert_eq!(
            ModelTier::from_model("claude-opus-4-20250514"),
            ModelTier::Flagship
        );
        assert_eq!(ModelTier::from_model("claude-3-opus"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("claude-opus-4"), ModelTier::Flagship);
    }

    #[test]
    fn test_flagship_gpt5() {
        assert_eq!(ModelTier::from_model("gpt-5"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gpt-5.4"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gpt-5.5"), ModelTier::Flagship);
    }

    #[test]
    fn test_flagship_o3() {
        assert_eq!(ModelTier::from_model("o3"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("o3-pro"), ModelTier::Flagship);
    }

    #[test]
    fn test_flagship_gemini_pro() {
        assert_eq!(ModelTier::from_model("gemini-2.5-pro"), ModelTier::Flagship);
    }

    #[test]
    fn test_flagship_ultra() {
        assert_eq!(ModelTier::from_model("gemini-ultra"), ModelTier::Flagship);
    }

    // --- Mid classification ---

    #[test]
    fn test_mid_sonnet() {
        assert_eq!(
            ModelTier::from_model("claude-sonnet-4-20250514"),
            ModelTier::Mid
        );
        assert_eq!(ModelTier::from_model("claude-3-sonnet"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("claude-3.5-sonnet"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("claude-sonnet-4"), ModelTier::Mid);
    }

    #[test]
    fn test_mid_gpt4() {
        assert_eq!(ModelTier::from_model("gpt-4"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("gpt-4o"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("gpt-4-turbo"), ModelTier::Mid);
    }

    #[test]
    fn test_mid_gemini_pro() {
        assert_eq!(ModelTier::from_model("gemini-pro"), ModelTier::Mid);
    }

    // --- Big classification ---

    #[test]
    fn test_big_haiku() {
        assert_eq!(ModelTier::from_model("claude-3-haiku"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("claude-haiku-4"), ModelTier::Big);
    }

    #[test]
    fn test_big_mini_variants() {
        assert_eq!(ModelTier::from_model("gpt-4o-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gpt-5-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("o3-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("o4-mini"), ModelTier::Big);
    }

    #[test]
    fn test_big_flash() {
        assert_eq!(ModelTier::from_model("gemini-flash"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gemini-2.0-flash"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gemini-2.5-flash"), ModelTier::Big);
    }

    // --- Unknown classification ---

    #[test]
    fn test_unknown() {
        assert_eq!(ModelTier::from_model("unknown"), ModelTier::Unknown);
        assert_eq!(ModelTier::from_model("custom-model"), ModelTier::Unknown);
        assert_eq!(ModelTier::from_model(""), ModelTier::Unknown);
    }

    // --- Case insensitivity ---

    #[test]
    fn test_case_insensitive() {
        assert_eq!(ModelTier::from_model("CLAUDE-OPUS-4"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("Claude-Sonnet-4"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("GPT-5"), ModelTier::Flagship);
    }

    // --- Codex and modern flagship models ---

    #[test]
    fn test_codex_flagship() {
        assert_eq!(ModelTier::from_model("gpt-5-codex"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gpt-5.3-codex"), ModelTier::Flagship);
    }

    #[test]
    fn test_modern_flagship_and_big_models() {
        assert_eq!(ModelTier::from_model("gemini-2.5-pro"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gemini-3.1-pro"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gemini-4-neon"), ModelTier::Flagship);
        assert_eq!(
            ModelTier::from_model("Orchestrator (Neon)"),
            ModelTier::Flagship
        );
        assert_eq!(ModelTier::from_model("gemini-4-hydrogen"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gemini-3-flash"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("o4"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("o4-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("claude-4.5-sonnet"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("glm-5"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("glm-4.7"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("glm-5.3-flash"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("deepseek-r1"), ModelTier::Mid);
        assert_eq!(
            ModelTier::from_model("gpt-4.5-preview"),
            ModelTier::Flagship
        );
        assert_eq!(ModelTier::from_model("gpt-3.5-turbo"), ModelTier::Big);
    }

    // --- Mini downgrade ---

    #[test]
    fn test_mini_downgrades_flagship() {
        assert_eq!(ModelTier::from_model("claude-opus-4-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gpt-5-mini"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("o3-mini"), ModelTier::Big);
    }

    #[test]
    fn test_mini_downgrades_mid() {
        assert_eq!(
            ModelTier::from_model("claude-sonnet-4-mini"),
            ModelTier::Big
        );
        assert_eq!(ModelTier::from_model("gpt-4-mini"), ModelTier::Big);
    }

    // --- Labels ---

    #[test]
    fn test_labels() {
        assert_eq!(ModelTier::Flagship.label(), "flagship");
        assert_eq!(ModelTier::Mid.label(), "mid");
        assert_eq!(ModelTier::Big.label(), "big");
        assert_eq!(ModelTier::Unknown.label(), "unknown");
    }

    // --- Tier mix computation ---

    #[test]
    fn test_compute_tier_mix_basic() {
        let breakdown = vec![
            ("claude-opus-4".to_string(), 100.0),
            ("claude-sonnet-4".to_string(), 50.0),
            ("claude-3-haiku".to_string(), 30.0),
        ];
        let mix = compute_tier_mix(&breakdown);
        assert_eq!(mix.len(), 3);
        assert_eq!(mix[0].0, ModelTier::Flagship);
        assert!((mix[0].1 - 100.0 / 180.0).abs() < 0.001);
        assert_eq!(mix[1].0, ModelTier::Mid);
        assert_eq!(mix[2].0, ModelTier::Big);
    }

    #[test]
    fn test_compute_tier_mix_empty() {
        let mix = compute_tier_mix(&[]);
        assert!(mix.is_empty());
    }

    #[test]
    fn test_compute_tier_mix_sorted_by_cost() {
        let breakdown = vec![
            ("claude-3-haiku".to_string(), 300.0),
            ("claude-opus-4".to_string(), 100.0),
            ("claude-sonnet-4".to_string(), 200.0),
        ];
        let mix = compute_tier_mix(&breakdown);
        assert_eq!(mix[0].0, ModelTier::Big);
        assert!(mix[0].1 > mix[1].1);
    }

    // --- Tier bar rendering ---

    #[test]
    fn test_render_tier_bar_pure_flagship() {
        let bar = render_tier_bar(1.0, 0.0);
        assert!(bar.contains("████████"));
        assert!(bar.contains("100%"));
    }

    #[test]
    fn test_render_tier_bar_mixed() {
        let bar = render_tier_bar(0.625, 0.25);
        assert!(bar.starts_with("█████▓▓░"));
        assert!(bar.contains("88%"));
    }

    #[test]
    fn test_render_tier_bar_all_mid() {
        let bar = render_tier_bar(0.0, 1.0);
        assert!(bar.contains("▓▓▓▓▓▓▓▓"));
    }

    #[test]
    fn test_render_tier_bar_empty() {
        let bar = render_tier_bar(0.0, 0.0);
        assert!(bar.contains("░░░░░░░░"));
    }
}
