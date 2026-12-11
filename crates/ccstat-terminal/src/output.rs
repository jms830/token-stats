//! Output formatting module for ccstat
//!
//! This module provides formatters for displaying usage data in different formats:
//! - Table format for human-readable terminal output
//! - JSON format for machine-readable output and integration with other tools
//!
//! # Examples
//!
//! ```no_run
//! use ccstat_terminal::output::get_formatter;
//! use ccstat_core::aggregation_types::{DailyUsage, Totals};
//! use ccstat_core::types::{DailyDate, TokenCounts};
//! use chrono::NaiveDate;
//!
//! let daily_data = vec![
//!     DailyUsage {
//!         date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
//!         tokens: TokenCounts::new(1000, 500, 100, 50),
//!         total_cost: 0.025,
//!         models_used: vec!["claude-3-opus".to_string()],
//!         model_breakdown: vec![],
//!         entries: None,
//!     },
//! ];
//!
//! let totals = Totals::from_daily(&daily_data);
//!
//! // Get table formatter for human-readable output
//! let formatter = get_formatter(false, false);
//! println!("{}", formatter.format_daily(&daily_data, &totals));
//!
//! // Get JSON formatter for machine-readable output
//! let json_formatter = get_formatter(true, false);
//! println!("{}", json_formatter.format_daily(&daily_data, &totals));
//! ```

use ccstat_core::aggregation_types::{
    DailyInstanceUsage, DailyUsage, ModelCostBreakdown, MonthlyUsage, SessionBlock, SessionUsage,
    Totals, WeeklyUsage, YearlyUsage,
};
use ccstat_core::model_formatter::format_model_name;
use ccstat_core::tier::{ModelTier, compute_tier_mix as core_compute_tier_mix, render_tier_blocks};
use ccstat_core::types::TokenCounts;
use colored::{ColoredString, Colorize};
use console::Term;
use serde_json::json;
use std::io::{IsTerminal, stdout};

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Right,
}

#[derive(Clone)]
pub(crate) struct RenderRow {
    pub(crate) cells: Vec<String>,
    pub(crate) cost: Option<f64>,
    pub(crate) is_total: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct TableCharset {
    pub(crate) top_left: char,
    pub(crate) top_right: char,
    pub(crate) bottom_left: char,
    pub(crate) bottom_right: char,
    pub(crate) vertical: char,
    pub(crate) horizontal: char,
    pub(crate) header_left: char,
    pub(crate) header_mid: char,
    pub(crate) header_right: char,
    pub(crate) header_horiz: char,
    pub(crate) total_left: char,
    pub(crate) total_mid: char,
    pub(crate) total_right: char,
    pub(crate) total_horiz: char,
    pub(crate) top_mid: char,
    pub(crate) bottom_mid: char,
}

impl TableCharset {
    pub(crate) fn unicode() -> Self {
        Self {
            top_left: '╭',
            top_right: '╮',
            bottom_left: '╰',
            bottom_right: '╯',
            vertical: '│',
            horizontal: '─',
            header_left: '├',
            header_mid: '┼',
            header_right: '┤',
            header_horiz: '─',
            total_left: '╞',
            total_mid: '╪',
            total_right: '╡',
            total_horiz: '═',
            top_mid: '┬',
            bottom_mid: '┴',
        }
    }

    pub(crate) fn ascii() -> Self {
        Self {
            top_left: '+',
            top_right: '+',
            bottom_left: '+',
            bottom_right: '+',
            vertical: '|',
            horizontal: '-',
            header_left: '+',
            header_mid: '+',
            header_right: '+',
            header_horiz: '-',
            total_left: '+',
            total_mid: '+',
            total_right: '+',
            total_horiz: '-',
            top_mid: '+',
            bottom_mid: '+',
        }
    }
}

// ---------------------------------------------------------------------------
// Tier classification helpers (backed by ccstat_core::tier)
// ---------------------------------------------------------------------------

/// Compute the cost-share percentage (0.0–100.0) for each tier from a model breakdown.
fn compute_tier_mix(model_breakdown: &[ModelCostBreakdown]) -> Vec<(ModelTier, f64)> {
    let pairs: Vec<(String, f64)> = model_breakdown
        .iter()
        .map(|mb| (mb.model.clone(), mb.cost))
        .collect();
    core_compute_tier_mix(&pairs)
        .into_iter()
        .map(|(tier, fraction)| (tier, fraction * 100.0))
        .collect()
}

/// Render an 8-cell Unicode block-bar (`█` flagship, `▓` mid, `░` remaining).
fn render_tier_bar(flagship_pct: f64, mid_pct: f64, _big_pct: f64) -> String {
    render_tier_blocks(flagship_pct / 100.0, mid_pct / 100.0)
}

/// Trait for output formatters
///
/// This trait defines the interface for formatting various types of usage data.
/// Implementations can provide different output formats (table, JSON, CSV, etc.).
///
/// # Example Implementation
///
/// ```
/// use ccstat_terminal::output::OutputFormatter;
/// use ccstat_core::aggregation_types::{DailyUsage, DailyInstanceUsage, SessionUsage, MonthlyUsage, WeeklyUsage, YearlyUsage, SessionBlock, Totals};
///
/// struct CustomFormatter;
///
/// impl OutputFormatter for CustomFormatter {
///     fn format_daily(&self, data: &[DailyUsage], totals: &Totals) -> String {
///         format!("Total days: {}, Total cost: ${:.2}", data.len(), totals.total_cost)
///     }
///
///     fn format_daily_by_instance(&self, data: &[DailyInstanceUsage], totals: &Totals) -> String {
///         format!("Total instances: {}", data.len())
///     }
///
///     fn format_sessions(&self, data: &[SessionUsage], totals: &Totals, _tz: &chrono_tz::Tz) -> String {
///         format!("Total sessions: {}", data.len())
///     }
///
///     fn format_monthly(&self, data: &[MonthlyUsage], totals: &Totals) -> String {
///         format!("Total months: {}", data.len())
///     }
///
///     fn format_weekly(&self, data: &[WeeklyUsage], totals: &Totals) -> String {
///         format!("Total weeks: {}", data.len())
///     }
///
///     fn format_yearly(&self, data: &[YearlyUsage], totals: &Totals) -> String {
///         format!("Total years: {}", data.len())
///     }
///
///     fn format_all_time(&self, data: &YearlyUsage) -> String {
///         format!("All-time cost: ${:.2}", data.total_cost)
///     }
///
///     fn format_blocks(&self, data: &[SessionBlock], _tz: &chrono_tz::Tz) -> String {
///         format!("Total blocks: {}", data.len())
///     }
/// }
/// ```
pub trait OutputFormatter {
    /// Format daily usage data with totals
    fn format_daily(&self, data: &[DailyUsage], totals: &Totals) -> String;

    /// Format daily usage data grouped by instance
    fn format_daily_by_instance(&self, data: &[DailyInstanceUsage], totals: &Totals) -> String;

    /// Format session usage data with totals
    fn format_sessions(&self, data: &[SessionUsage], totals: &Totals, tz: &chrono_tz::Tz)
    -> String;

    /// Format monthly usage data with totals
    fn format_monthly(&self, data: &[MonthlyUsage], totals: &Totals) -> String;

    /// Format weekly usage data with totals
    fn format_weekly(&self, data: &[WeeklyUsage], totals: &Totals) -> String;

    /// Format yearly usage data with totals
    fn format_yearly(&self, data: &[YearlyUsage], totals: &Totals) -> String;

    /// Format all-time usage data
    fn format_all_time(&self, data: &YearlyUsage) -> String;

    /// Format billing blocks (5-hour windows)
    fn format_blocks(&self, data: &[SessionBlock], tz: &chrono_tz::Tz) -> String;
}

/// Table formatter for human-readable output
///
/// Produces nicely formatted ASCII tables suitable for terminal display.
/// Numbers are formatted with thousands separators and costs are shown
/// with dollar signs for clarity.
pub struct TableFormatter {
    /// Whether to show full model names or shortened versions
    pub full_model_names: bool,
    max_width: Option<usize>,
}

impl TableFormatter {
    /// Create a new TableFormatter
    pub fn new(full_model_names: bool) -> Self {
        Self {
            full_model_names,
            max_width: None,
        }
    }

    /// Override the detected terminal width for deterministic rendering.
    pub fn with_max_width(mut self, width: usize) -> Self {
        self.max_width = Some(width.max(40));
        self
    }

    pub(crate) fn supports_fancy_output() -> bool {
        if !Self::supports_unicode_output() || std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        let is_tty = stdout().is_terminal();
        if !is_tty {
            return false;
        }
        Term::stdout().is_term()
    }

    pub(crate) fn supports_unicode_output() -> bool {
        std::env::var("TERM")
            .map(|value| !value.eq_ignore_ascii_case("dumb"))
            .unwrap_or(true)
    }

    fn terminal_width() -> usize {
        if let Ok(val) = std::env::var("CCSTAT_WIDTH")
            && let Ok(width) = val.parse::<usize>()
            && width >= 60
        {
            return width;
        }
        // Check stdout TTY before querying terminal_size(), which otherwise falls
        // back to stdin/stderr PTY dimensions when stdout is piped or captured.
        if !stdout().is_terminal() {
            return 160;
        }
        terminal_size::terminal_size()
            .map(|(width, _)| width.0 as usize)
            .filter(|w| *w >= 60)
            .unwrap_or(160)
    }

    pub(crate) fn table_charset() -> TableCharset {
        if Self::supports_unicode_output() {
            TableCharset::unicode()
        } else {
            TableCharset::ascii()
        }
    }

    fn max_value_width(text: &str) -> usize {
        console::measure_text_width(text)
    }

    fn truncate_with_ellipsis(text: &str, width: usize) -> String {
        let vis_width = console::measure_text_width(text);
        if vis_width <= width {
            return text.to_string();
        }
        if width == 0 {
            return String::new();
        }
        if width == 1 {
            return "…".to_string();
        }
        console::truncate_str(text, width, "…").into_owned()
    }

    fn parse_compact_currency(value: &str) -> Option<f64> {
        let normalized = value.replace(['$', ','], "").trim().to_string();
        if normalized.is_empty() {
            return None;
        }
        normalized.parse::<f64>().ok()
    }

    fn style_cell(
        &self,
        text: &str,
        header: &str,
        row_cost: Option<f64>,
        max_cost: f64,
        is_total: bool,
        is_odd: bool,
    ) -> String {
        if !Self::supports_fancy_output() || text.contains('\x1b') {
            return text.to_string();
        }

        let header_lower = header.to_ascii_lowercase();
        let mut styled: ColoredString = text.normal();

        if is_total {
            styled = styled.bold();
        } else if is_odd {
            styled = styled.dimmed();
        }

        if header == "Cost" {
            let cost = row_cost.or_else(|| Self::parse_compact_currency(text));
            let ratio = if max_cost <= 0.0 {
                0.0
            } else {
                cost.unwrap_or(0.0) / max_cost
            };

            if ratio > 0.66 {
                styled = styled.red();
            } else if ratio > 0.33 {
                styled = styled.yellow();
            } else {
                styled = styled.green();
            }
        } else if header_lower == "cost" {
            styled = styled.bold();
        } else if header_lower.contains("model") {
            styled = styled.dimmed();
        }

        styled.to_string()
    }

    fn style_header(&self, text: &str) -> String {
        if !Self::supports_fancy_output() {
            text.to_string()
        } else {
            text.bold().cyan().to_string()
        }
    }

    /// Format a number with thousands separators
    fn format_number(n: u64) -> String {
        let s = n.to_string();
        let mut result = String::new();

        for (count, ch) in s.chars().rev().enumerate() {
            if count > 0 && count % 3 == 0 {
                result.push(',');
            }
            result.push(ch);
        }

        result.chars().rev().collect()
    }

    /// Format a model name for display, respecting the full_model_names setting
    fn format_model_display(&self, model: &str) -> String {
        format_model_name(model, self.full_model_names)
    }

    /// Format currency with dollar sign
    fn format_currency(amount: f64) -> String {
        format!("${amount:.2}")
    }

    // -----------------------------------------------------------------------
    // New tier-aware daily helpers
    // -----------------------------------------------------------------------

    /// Format tokens in compact human-readable form.
    ///
    /// - < 1 000 → raw number ("231")
    /// - < 1 000 000 → "82.9k"
    /// - < 1 000 000 000 → "8.49M"
    /// - ≥ 1 000 000 000 → "3.23B"
    fn format_compact_tokens(n: u64) -> String {
        if n < 1_000 {
            n.to_string()
        } else if n < 1_000_000 {
            let v = n as f64 / 1_000.0;
            let display = format!("{:.1}", v);
            if display.starts_with("1000") {
                format!("{:.0}k", v)
            } else if n.is_multiple_of(1_000) {
                format!("{:.0}k", n / 1_000)
            } else {
                format!("{}k", display)
            }
        } else if n < 1_000_000_000 {
            let v = n as f64 / 1_000_000.0;
            let display = format!("{:.2}", v);
            if display.starts_with("1000") {
                format!("{:.0}M", v)
            } else if n.is_multiple_of(1_000_000) {
                format!("{:.0}M", n / 1_000_000)
            } else {
                let trimmed = display.trim_end_matches('0');
                let trimmed = trimmed.strip_suffix('.').unwrap_or(trimmed);
                format!("{}M", trimmed)
            }
        } else {
            let v = n as f64 / 1_000_000_000.0;
            let display = format!("{:.2}", v);
            if display.starts_with("1000") {
                format!("{:.0}B", v)
            } else if n.is_multiple_of(1_000_000_000) {
                format!("{:.0}B", n / 1_000_000_000)
            } else {
                let trimmed = display.trim_end_matches('0');
                let trimmed = trimmed.strip_suffix('.').unwrap_or(trimmed);
                format!("{}B", trimmed)
            }
        }
    }

    /// Format currency compactly.
    ///
    /// - < 1 000 → "$103.8" (one decimal)
    /// - ≥ 1 000 → "$1,509" (integer, with comma separators)
    fn format_compact_currency(amount: f64) -> String {
        if amount < 1000.0 {
            if amount == amount.floor() {
                format!("${:.0}", amount)
            } else {
                format!("${:.1}", amount)
            }
        } else {
            let rounded = amount.round() as u64;
            let s = rounded.to_string();
            let mut result = String::new();
            for (count, ch) in s.chars().rev().enumerate() {
                if count > 0 && count % 3 == 0 {
                    result.push(',');
                }
                result.push(ch);
            }
            format!("${}", result.chars().rev().collect::<String>())
        }
    }

    fn render_horizontal_border(
        &self,
        visible: &[usize],
        widths: &[usize],
        left: char,
        mid: char,
        right: char,
        fill: char,
    ) -> String {
        let mut out = String::new();
        out.push(left);
        for (cell_pos, col_idx) in visible.iter().enumerate() {
            out.push_str(&fill.to_string().repeat(widths[*col_idx] + 2));
            if cell_pos + 1 < visible.len() {
                out.push(mid);
            } else {
                out.push(right);
            }
        }
        out
    }

    fn align_text(text: &str, width: usize, align: Align) -> String {
        let vis_width = console::measure_text_width(text);
        if vis_width > width {
            return Self::truncate_with_ellipsis(text, width);
        }

        let pad = width - vis_width;
        if pad == 0 {
            return text.to_string();
        }

        let spaces = " ".repeat(pad);
        match align {
            Align::Left => format!("{text}{spaces}"),
            Align::Right => format!("{spaces}{text}"),
        }
    }

    fn measure_widths(headers: &[String], rows: &[RenderRow], visible: &[usize]) -> Vec<usize> {
        let mut widths = vec![0usize; headers.len()];

        for &idx in visible {
            widths[idx] = console::measure_text_width(&headers[idx]);
        }

        for row in rows {
            for (idx, cell) in row.cells.iter().enumerate() {
                if visible.contains(&idx) {
                    widths[idx] = widths[idx].max(Self::max_value_width(cell.as_str()));
                }
            }
        }

        for value in widths.iter_mut() {
            if *value < 1 {
                *value = 1;
            }
        }

        widths
    }

    fn shrink_columns_to_fit(
        headers: &[String],
        visible: &[usize],
        widths: &mut [usize],
        max_width: usize,
    ) {
        // First pass: shrink widest columns while preserving each header's width
        while Self::table_width(widths, visible) > max_width {
            let candidate = visible
                .iter()
                .copied()
                .filter(|&idx| {
                    let header_min = console::measure_text_width(&headers[idx]).max(4);
                    widths[idx] > header_min
                })
                .max_by_key(|&idx| {
                    let header_min = console::measure_text_width(&headers[idx]).max(4);
                    widths[idx] - header_min
                });
            let Some(idx) = candidate else {
                break;
            };
            widths[idx] -= 1;
        }

        // Fallback pass: only if table is still wider than max_width
        while Self::table_width(widths, visible) > max_width {
            let candidate = visible
                .iter()
                .copied()
                .filter(|&idx| {
                    let min_w = if headers[idx].trim() == "Cost" { 4 } else { 3 };
                    widths[idx] > min_w
                })
                .max_by_key(|&idx| widths[idx]);
            let Some(idx) = candidate else {
                break;
            };
            widths[idx] -= 1;
        }
    }

    fn table_width(widths: &[usize], visible: &[usize]) -> usize {
        if visible.is_empty() {
            return 0;
        }
        let content_width: usize = visible.iter().map(|idx| widths[*idx]).sum();
        content_width + (visible.len() * 3) + 1
    }

    pub(crate) fn render_styled_table(
        &self,
        headers: Vec<&str>,
        mut rows: Vec<RenderRow>,
        alignments: Vec<Align>,
        collapse_priority: &[usize],
        indent: usize,
    ) -> String {
        if headers.is_empty() {
            return String::new();
        }

        let charset = Self::table_charset();
        let max_width = self.max_width.unwrap_or_else(Self::terminal_width);
        let header_cells: Vec<String> = headers.iter().map(|h| h.to_string()).collect();
        let header_width_len = header_cells.len();
        for row in rows.iter_mut() {
            if row.cells.len() < header_width_len {
                row.cells.resize_with(header_width_len, String::new);
            }
        }
        let mut visible: Vec<usize> = (0..header_width_len).collect();
        let mut widths = Self::measure_widths(&header_cells, &rows, &visible);

        let mut attempt = 0;
        while Self::table_width(&widths, &visible) > max_width && attempt < 16 {
            let mut removed = false;
            for candidate in collapse_priority.iter() {
                if let Some(pos) = visible.iter().position(|idx| idx == candidate) {
                    visible.remove(pos);
                    removed = true;
                    break;
                }
            }
            if !removed {
                break;
            }
            widths = Self::measure_widths(&header_cells, &rows, &visible);
            attempt += 1;
        }

        Self::shrink_columns_to_fit(&header_cells, &visible, &mut widths, max_width);

        if visible.is_empty() {
            return String::new();
        }

        let mut out = String::new();
        let indent_str = " ".repeat(indent);
        let cost_col = headers
            .iter()
            .position(|h| *h == "Cost")
            .or_else(|| headers.iter().position(|h| h.trim() == "Cost"));
        let max_cost = rows
            .iter()
            .filter_map(|row| row.cost)
            .max_by(|a, b| a.total_cmp(b))
            .unwrap_or(0.0);

        let top_border = self.render_horizontal_border(
            &visible,
            &widths,
            charset.top_left,
            charset.top_mid,
            charset.top_right,
            charset.horizontal,
        );
        let header_sep = self.render_horizontal_border(
            &visible,
            &widths,
            charset.header_left,
            charset.header_mid,
            charset.header_right,
            charset.header_horiz,
        );
        let total_sep = self.render_horizontal_border(
            &visible,
            &widths,
            charset.total_left,
            charset.total_mid,
            charset.total_right,
            charset.total_horiz,
        );
        let bottom_border = self.render_horizontal_border(
            &visible,
            &widths,
            charset.bottom_left,
            charset.bottom_mid,
            charset.bottom_right,
            charset.horizontal,
        );

        out.push_str(&indent_str);
        out.push_str(&top_border);
        out.push('\n');

        // Header row
        out.push_str(&indent_str);
        out.push(charset.vertical);
        for idx in visible.iter() {
            let width = widths[*idx];
            let align = alignments.get(*idx).copied().unwrap_or(Align::Left);
            let label = self.style_header(&TableFormatter::align_text(
                &header_cells[*idx],
                width,
                align,
            ));
            out.push_str(&format!(" {} ", label));
            out.push(charset.vertical);
        }
        out.push('\n');
        out.push_str(&indent_str);
        out.push_str(&header_sep);
        out.push('\n');

        let mut rendered_rows = 0usize;
        for row in rows.iter() {
            if row.is_total {
                out.push_str(&indent_str);
                out.push_str(&total_sep);
                out.push('\n');
            }

            out.push_str(&indent_str);
            out.push(charset.vertical);
            for (pos, idx) in visible.iter().enumerate() {
                let width = widths[*idx];
                let align = alignments.get(*idx).copied().unwrap_or(Align::Left);
                let source = row.cells.get(*idx).map_or("", String::as_str);
                let raw = TableFormatter::align_text(source, width, align);
                let is_cost = cost_col == Some(*idx);
                let styled = if row.is_total {
                    self.style_cell(
                        &raw,
                        headers[*idx],
                        row.cost.map(|_| row.cost.unwrap_or(0.0)),
                        max_cost,
                        true,
                        false,
                    )
                } else if is_cost {
                    self.style_cell(
                        &raw,
                        headers[*idx],
                        Some(row.cost.unwrap_or(0.0)),
                        max_cost,
                        false,
                        rendered_rows % 2 == 1,
                    )
                } else {
                    self.style_cell(
                        &raw,
                        headers[*idx],
                        row.cost,
                        max_cost,
                        false,
                        rendered_rows % 2 == 1,
                    )
                };

                out.push_str(&format!(" {} ", styled));
                out.push(charset.vertical);

                if pos + 1 == visible.len() {
                    break;
                }
            }
            out.push('\n');
            if !row.is_total {
                rendered_rows += 1;
            }
        }

        out.push_str(&indent_str);
        out.push_str(&bottom_border);

        out
    }

    /// Render the summary banner above any table.
    fn format_banner_generic(
        report_type: &str,
        period_label: &str,
        totals: &Totals,
        tier_costs: &std::collections::HashMap<ModelTier, f64>,
    ) -> String {
        Self::format_banner_generic_with_options(
            report_type,
            period_label,
            totals,
            tier_costs,
            Self::supports_fancy_output(),
            Self::table_charset(),
        )
    }

    fn format_banner_generic_with_options(
        report_type: &str,
        period_label: &str,
        totals: &Totals,
        tier_costs: &std::collections::HashMap<ModelTier, f64>,
        use_colors: bool,
        charset: TableCharset,
    ) -> String {
        let total_cost_str = Self::format_compact_currency(totals.total_cost);
        let total_tokens_str = Self::format_compact_tokens(totals.tokens.total());

        let total_cost_all: f64 = tier_costs.values().sum();

        let flagship_pct = if total_cost_all > 0.0 {
            tier_costs.get(&ModelTier::Flagship).copied().unwrap_or(0.0) / total_cost_all * 100.0
        } else {
            0.0
        };
        let mid_pct = if total_cost_all > 0.0 {
            tier_costs.get(&ModelTier::Mid).copied().unwrap_or(0.0) / total_cost_all * 100.0
        } else {
            0.0
        };
        let big_pct = if total_cost_all > 0.0 {
            tier_costs.get(&ModelTier::Big).copied().unwrap_or(0.0) / total_cost_all * 100.0
        } else {
            0.0
        };

        let mut summary_parts = vec![format!(
            "{} · Total {} · {} tokens",
            period_label, total_cost_str, total_tokens_str
        )];

        if flagship_pct > 0.0 {
            let label = if use_colors {
                "Flagship".bright_magenta().to_string()
            } else {
                "Flagship".to_string()
            };
            summary_parts.push(format!("{} {:.0}%", label, flagship_pct));
        }
        if mid_pct > 0.0 {
            let label = if use_colors {
                "Mid".blue().to_string()
            } else {
                "Mid".to_string()
            };
            summary_parts.push(format!("{} {:.0}%", label, mid_pct));
        }
        if big_pct > 0.0 {
            let label = if use_colors {
                "Big".cyan().to_string()
            } else {
                "Big".to_string()
            };
            summary_parts.push(format!("{} {:.0}%", label, big_pct));
        }

        // Show reasoning share if present
        if totals.tokens.reasoning_tokens > 0 {
            let reasoning_pct = if totals.tokens.output_tokens > 0 {
                totals.tokens.reasoning_tokens as f64 / totals.tokens.output_tokens as f64 * 100.0
            } else {
                0.0
            };
            summary_parts.push(format!("R {:.0}%", reasoning_pct));
        }

        let summary_line = summary_parts.join(" · ");

        let insight = if flagship_pct > 60.0 {
            "flagship-heavy period; majority spend on premium models".to_string()
        } else if big_pct > 30.0 {
            "big-model emphasis; significant lightweight usage".to_string()
        } else if flagship_pct > 0.0 || big_pct > 0.0 {
            "balanced tier mix across model categories".to_string()
        } else {
            "no tier data available for this report".to_string()
        };

        let headline = format!(
            "{} · {} · {}",
            if use_colors {
                "ccstat".bold().cyan().to_string()
            } else {
                "ccstat".to_string()
            },
            report_type,
            summary_line,
        );

        let line2 = if use_colors {
            format!("Insight: {}", insight.dimmed())
        } else {
            format!("Insight: {}", insight)
        };

        Self::render_banner_box(charset, &headline, &line2)
    }

    pub(crate) fn render_banner_box(charset: TableCharset, headline: &str, line2: &str) -> String {
        let h_width = console::measure_text_width(headline);
        let l2_width = console::measure_text_width(line2);
        let inner_width = h_width.max(l2_width).max(72);
        let box_width = inner_width + 2;

        let mut out = String::with_capacity(256);
        out.push(charset.top_left);
        out.push_str(&charset.horizontal.to_string().repeat(box_width));
        out.push(charset.top_right);
        out.push('\n');
        out.push_str(&format!(
            "{} {}{} {}\n",
            charset.vertical,
            headline,
            " ".repeat(inner_width.saturating_sub(h_width)),
            charset.vertical,
        ));
        out.push_str(&format!(
            "{} {}{} {}\n",
            charset.vertical,
            line2,
            " ".repeat(inner_width.saturating_sub(l2_width)),
            charset.vertical,
        ));
        out.push(charset.bottom_left);
        out.push_str(&charset.horizontal.to_string().repeat(box_width));
        out.push(charset.bottom_right);

        out
    }

    /// Compute tier costs from a slice of model breakdowns.
    #[allow(dead_code)]
    fn compute_tier_costs(
        breakdown: &[ModelCostBreakdown],
    ) -> std::collections::HashMap<ModelTier, f64> {
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for mb in breakdown {
            let tier = ModelTier::from_model(&mb.model);
            *tier_costs.entry(tier).or_default() += mb.cost;
        }
        tier_costs
    }

    /// Format the Tier Mix cell for a daily row.
    fn format_tier_mix(model_breakdown: &[ModelCostBreakdown]) -> String {
        let mix = compute_tier_mix(model_breakdown);
        if mix.is_empty() {
            return "-".to_string();
        }

        let flagship_pct = mix
            .iter()
            .find(|(t, _)| *t == ModelTier::Flagship)
            .map(|(_, p)| *p)
            .unwrap_or(0.0);
        let mid_pct = mix
            .iter()
            .find(|(t, _)| *t == ModelTier::Mid)
            .map(|(_, p)| *p)
            .unwrap_or(0.0);
        let big_pct = mix
            .iter()
            .find(|(t, _)| *t == ModelTier::Big)
            .map(|(_, p)| *p)
            .unwrap_or(0.0);

        let bar = render_tier_bar(flagship_pct, mid_pct, big_pct);

        let (dominant_tier, dominant_pct) = mix
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .copied()
            .unwrap_or((ModelTier::Unknown, 0.0));

        if Self::supports_fancy_output() {
            format!(
                "{} {} {:.0}%",
                bar.bright_magenta(),
                dominant_tier.label(),
                dominant_pct
            )
        } else {
            format!("{} {} {:>3.0}%", bar, dominant_tier.label(), dominant_pct)
        }
    }

    /// Format the Top Models cell for a daily row.
    fn format_top_models(
        model_breakdown: &[ModelCostBreakdown],
        day_cost: f64,
        full_model_names: bool,
    ) -> String {
        if model_breakdown.is_empty() {
            return "-".to_string();
        }

        // Sort by cost descending, take top 2
        let mut sorted: Vec<_> = model_breakdown.to_vec();
        sorted.sort_by(|a, b| {
            b.cost
                .partial_cmp(&a.cost)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        sorted.truncate(2);

        let parts: Vec<String> = sorted
            .iter()
            .map(|mb| {
                let name = format_model_name(&mb.model, full_model_names);
                let pct = if day_cost > 0.0 {
                    mb.cost / day_cost * 100.0
                } else {
                    0.0
                };
                format!("{} {:>3.0}%", name, pct)
            })
            .collect();

        if parts.is_empty() {
            "-".to_string()
        } else {
            parts.join(" · ")
        }
    }

    /// Format the Top Models cell for the TOTAL row (tier counts).
    fn format_top_models_totals(data: &[DailyUsage]) -> String {
        let mut tier_counts: std::collections::HashMap<ModelTier, usize> =
            std::collections::HashMap::new();
        for daily in data {
            // Collect unique models per day, classify each
            let mut seen_tiers = std::collections::HashSet::new();
            for mb in &daily.model_breakdown {
                let tier = ModelTier::from_model(&mb.model);
                seen_tiers.insert(tier);
            }
            for tier in seen_tiers {
                *tier_counts.entry(tier).or_default() += 1;
            }
        }

        let mut parts: Vec<String> = Vec::new();
        for tier in &[ModelTier::Flagship, ModelTier::Mid, ModelTier::Big] {
            if let Some(count) = tier_counts.get(tier)
                && *count > 0
            {
                parts.push(format!("{} {}", count, tier.label()));
            }
        }
        if parts.is_empty() {
            "-".to_string()
        } else {
            parts.join(" / ")
        }
    }

    /// Build the new-style totals row for the tier-aware daily table.
    fn format_new_totals_row(
        data: &[DailyUsage],
        totals: &Totals,
        _full_model_names: bool,
    ) -> RenderRow {
        let prompt_tokens = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;

        // Compute aggregate model breakdown across all days
        let mut agg_breakdown: std::collections::HashMap<String, (TokenCounts, f64)> =
            std::collections::HashMap::new();
        for daily in data {
            for mb in &daily.model_breakdown {
                let entry = agg_breakdown
                    .entry(mb.model.clone())
                    .or_insert((TokenCounts::default(), 0.0));
                entry.0 += mb.tokens;
                entry.1 += mb.cost;
            }
        }
        let all_breakdown: Vec<ModelCostBreakdown> = agg_breakdown
            .into_iter()
            .map(|(model, (tokens, cost))| ModelCostBreakdown {
                model,
                tokens,
                cost,
            })
            .collect();

        let tier_mix_str = Self::format_tier_mix(&all_breakdown);
        let top_models_str = Self::format_top_models_totals(data);

        RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                Self::format_compact_tokens(prompt_tokens),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                tier_mix_str,
                top_models_str,
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        }
    }

    /// Format a datetime with the specified timezone
    fn format_datetime_with_tz(dt: &chrono::DateTime<chrono::Utc>, tz: &chrono_tz::Tz) -> String {
        dt.with_timezone(tz).format("%Y-%m-%d %H:%M %Z").to_string()
    }

    /// Format a duration as "Xh Ym" or "Xm" if less than an hour
    fn format_duration(duration: chrono::Duration) -> String {
        if duration.num_seconds() <= 0 {
            return "0m".to_string();
        }
        let total_minutes = duration.num_minutes();
        if total_minutes < 60 {
            format!("{}m", total_minutes)
        } else {
            let hours = total_minutes / 60;
            let minutes = total_minutes % 60;
            format!("{}h {}m", hours, minutes)
        }
    }

    /// Format blocks with custom current time (for testing)
    pub(crate) fn format_blocks_with_now(
        &self,
        data: &[SessionBlock],
        tz: &chrono_tz::Tz,
        now: chrono::DateTime<chrono::Utc>,
    ) -> String {
        let mut output = String::new();

        // Compute totals and tier costs for banner
        let mut total_tokens = TokenCounts::default();
        let mut total_cost = 0.0f64;
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for block in data {
            if !block.is_gap {
                total_tokens += block.tokens;
                total_cost += block.total_cost;
            }
            for model in &block.models_used {
                // Approximate: no per-model cost in blocks, so count unique model presence
                let tier = ModelTier::from_model(model);
                *tier_costs.entry(tier).or_default() += if !block.is_gap {
                    block.total_cost / block.models_used.len().max(1) as f64
                } else {
                    0.0
                };
            }
        }

        let totals = Totals {
            tokens: total_tokens,
            total_cost,
        };

        // Banner
        let period_label = "billing blocks";
        output.push_str(&Self::format_banner_generic(
            "blocks",
            period_label,
            &totals,
            &tier_costs,
        ));
        output.push('\n');

        let mut rows = Vec::new();

        for block in data {
            let status = if block.is_gap {
                "GAP"
            } else if block.is_active {
                "ACTIVE"
            } else {
                "Complete"
            };

            let time_remaining = if block.is_active {
                let remaining = block.end_time - now;
                if remaining.num_seconds() > 0 {
                    format!(
                        "{}h {}m",
                        remaining.num_hours(),
                        remaining.num_minutes() % 60
                    )
                } else {
                    "Expired".to_string()
                }
            } else {
                "-".to_string()
            };

            let formatted_start = if block.is_gap {
                let gap_duration = block.end_time - block.start_time;
                format!(
                    "{} - {} ({} gap)",
                    Self::format_datetime_with_tz(&block.start_time, tz),
                    Self::format_datetime_with_tz(&block.end_time, tz),
                    Self::format_duration(gap_duration)
                )
            } else if block.is_active {
                let elapsed = now - block.start_time;
                format!(
                    "{} ({} elapsed)",
                    Self::format_datetime_with_tz(&block.start_time, tz),
                    Self::format_duration(elapsed)
                )
            } else if let (Some(start), Some(end)) =
                (block.actual_start_time, block.actual_end_time)
            {
                let activity_duration = end - start;
                format!(
                    "{} ({})",
                    Self::format_datetime_with_tz(&block.start_time, tz),
                    Self::format_duration(activity_duration)
                )
            } else {
                Self::format_datetime_with_tz(&block.start_time, tz)
            };

            let prompt_tokens = block.tokens.input_tokens
                + block.tokens.cache_creation_tokens
                + block.tokens.cache_read_tokens;

            rows.push(RenderRow {
                cells: vec![
                    formatted_start,
                    status.to_string(),
                    block.sessions.len().to_string(),
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(block.tokens.output_tokens),
                    Self::format_compact_tokens(block.tokens.reasoning_tokens),
                    Self::format_compact_tokens(block.tokens.total()),
                    Self::format_compact_currency(block.total_cost),
                    time_remaining,
                ],
                cost: Some(block.total_cost),
                is_total: false,
            });
        }

        let block_table = self.render_styled_table(
            vec![
                "Block Start",
                "Status",
                "Sessions",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Time Remaining",
            ],
            rows,
            vec![
                Align::Left,
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
            ],
            &[8],
            0,
        );

        output.push_str(&block_table);
        output
    }
}

impl OutputFormatter for TableFormatter {
    fn format_daily(&self, data: &[DailyUsage], totals: &Totals) -> String {
        let mut output = String::new();

        // Check if we have verbose entries
        let is_verbose = data.iter().any(|d| d.entries.is_some());

        if is_verbose {
            // Verbose mode: show detailed entries for each day
            for daily in data {
                // Day header
                output.push_str(&format!("\n=== {} ===\n", daily.date.format("%Y-%m-%d")));

                if let Some(ref entries) = daily.entries {
                    let mut rows: Vec<RenderRow> = Vec::new();
                    for entry in entries {
                        rows.push(RenderRow {
                            cells: vec![
                                entry.timestamp.format("%H:%M:%S").to_string(),
                                entry.session_id.to_string(),
                                format_model_name(&entry.model, self.full_model_names),
                                Self::format_number(entry.tokens.input_tokens),
                                Self::format_number(entry.tokens.output_tokens),
                                Self::format_number(entry.tokens.cache_creation_tokens),
                                Self::format_number(entry.tokens.cache_read_tokens),
                                Self::format_number(entry.tokens.total()),
                                Self::format_currency(entry.cost),
                            ],
                            cost: Some(entry.cost),
                            is_total: false,
                        });
                    }

                    output.push_str(&self.render_styled_table(
                        vec![
                            "Time",
                            "Session ID",
                            "Model",
                            "Input",
                            "Output",
                            "Cache Create",
                            "Cache Read",
                            "Total",
                            "Cost",
                        ],
                        rows,
                        vec![
                            Align::Left,
                            Align::Left,
                            Align::Left,
                            Align::Right,
                            Align::Right,
                            Align::Right,
                            Align::Right,
                            Align::Right,
                            Align::Right,
                        ],
                        &[],
                        0,
                    ));
                }

                // Day summary
                output.push_str(&format!(
                    "\nDay Total: {} tokens, {}\n",
                    Self::format_number(daily.tokens.total()),
                    Self::format_currency(daily.total_cost)
                ));
            }

            // Overall summary
            output.push_str("\n=== OVERALL SUMMARY ===\n");
        }

        // Banner (shown for both verbose and non-verbose)
        let mut tier_costs = std::collections::HashMap::new();
        for daily in data {
            for mb in &daily.model_breakdown {
                let tier = ModelTier::from_model(&mb.model);
                *tier_costs.entry(tier).or_default() += mb.cost;
            }
        }
        let month_year = if let Some(first) = data.first() {
            first.date.format("%b %Y").to_string()
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "daily",
            &month_year,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        // Tier-aware summary table
        let mut rows: Vec<RenderRow> = Vec::new();

        for entry in data {
            let prompt_tokens = entry.tokens.input_tokens
                + entry.tokens.cache_creation_tokens
                + entry.tokens.cache_read_tokens;
            let tier_mix_str = Self::format_tier_mix(&entry.model_breakdown);
            let top_models_str = Self::format_top_models(
                &entry.model_breakdown,
                entry.total_cost,
                self.full_model_names,
            );

            rows.push(RenderRow {
                cells: vec![
                    entry.date.format("%Y-%m-%d").to_string(),
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(entry.tokens.output_tokens),
                    Self::format_compact_tokens(entry.tokens.reasoning_tokens),
                    Self::format_compact_tokens(entry.tokens.total()),
                    Self::format_compact_currency(entry.total_cost),
                    tier_mix_str,
                    top_models_str,
                ],
                cost: Some(entry.total_cost),
                is_total: false,
            });
        }

        rows.push(Self::format_new_totals_row(
            data,
            totals,
            self.full_model_names,
        ));

        output.push_str(&self.render_styled_table(
            vec![
                "Date",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Tier Mix",
                "Top Models",
            ],
            rows,
            vec![
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
                Align::Left,
            ],
            &[7, 6],
            0,
        ));

        output
    }

    fn format_daily_by_instance(&self, data: &[DailyInstanceUsage], totals: &Totals) -> String {
        let mut output = String::new();

        // Compute tier costs for banner
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for entry in data {
            for mb in &entry.model_breakdown {
                let tier = ModelTier::from_model(&mb.model);
                *tier_costs.entry(tier).or_default() += mb.cost;
            }
        }
        let period_label = if let Some(first) = data.first() {
            first.date.format("%b %Y").to_string()
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "daily (by instance)",
            &period_label,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        let mut rows: Vec<RenderRow> = Vec::new();
        for entry in data {
            let prompt_tokens = entry.tokens.input_tokens
                + entry.tokens.cache_creation_tokens
                + entry.tokens.cache_read_tokens;
            let tier_mix_str = if !entry.model_breakdown.is_empty() {
                Self::format_tier_mix(&entry.model_breakdown)
            } else {
                "-".to_string()
            };
            let top_models_str = if !entry.model_breakdown.is_empty() {
                Self::format_top_models(
                    &entry.model_breakdown,
                    entry.total_cost,
                    self.full_model_names,
                )
            } else {
                "-".to_string()
            };

            rows.push(RenderRow {
                cells: vec![
                    entry.date.format("%Y-%m-%d").to_string(),
                    entry.instance_id.to_string(),
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(entry.tokens.output_tokens),
                    Self::format_compact_tokens(entry.tokens.reasoning_tokens),
                    Self::format_compact_tokens(entry.tokens.total()),
                    Self::format_compact_currency(entry.total_cost),
                    tier_mix_str,
                    top_models_str,
                ],
                cost: Some(entry.total_cost),
                is_total: false,
            });
        }

        let prompt_total = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;
        rows.push(RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                "".to_string(),
                Self::format_compact_tokens(prompt_total),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                "".to_string(),
                "".to_string(),
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        });

        output.push_str(&self.render_styled_table(
            vec![
                "Date",
                "Instance",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Tier Mix",
                "Top Models",
            ],
            rows,
            vec![
                Align::Left,
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
                Align::Left,
            ],
            &[8, 7],
            0,
        ));

        output
    }

    fn format_sessions(
        &self,
        data: &[SessionUsage],
        totals: &Totals,
        tz: &chrono_tz::Tz,
    ) -> String {
        let mut output = String::new();

        // Compute tier costs for banner — sessions have single model, use cost as weight
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for session in data {
            let tier = ModelTier::from_model(session.model.as_str());
            *tier_costs.entry(tier).or_default() += session.total_cost;
        }
        let period_label = if let (Some(first), Some(last)) = (data.first(), data.last()) {
            let s = first
                .start_time
                .with_timezone(tz)
                .format("%b %d")
                .to_string();
            let e = last.end_time.with_timezone(tz).format("%b %d").to_string();
            if s == e {
                s
            } else {
                format!("{} — {}", s, e)
            }
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "sessions",
            &period_label,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        let mut rows: Vec<RenderRow> = Vec::new();
        for session in data {
            let duration = session.end_time - session.start_time;
            let duration_str =
                format!("{}h {}m", duration.num_hours(), duration.num_minutes() % 60);
            let formatted_start = Self::format_datetime_with_tz(&session.start_time, tz);
            let prompt_tokens = session.tokens.input_tokens
                + session.tokens.cache_creation_tokens
                + session.tokens.cache_read_tokens;

            rows.push(RenderRow {
                cells: vec![
                    session.session_id.to_string(),
                    formatted_start,
                    duration_str,
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(session.tokens.output_tokens),
                    Self::format_compact_tokens(session.tokens.reasoning_tokens),
                    Self::format_compact_tokens(session.tokens.total()),
                    Self::format_compact_currency(session.total_cost),
                    self.format_model_display(session.model.as_str()),
                ],
                cost: Some(session.total_cost),
                is_total: false,
            });
        }

        let prompt_total = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;
        rows.push(RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                "".to_string(),
                "".to_string(),
                Self::format_compact_tokens(prompt_total),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                "".to_string(),
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        });

        output.push_str(&self.render_styled_table(
            vec![
                "Session ID",
                "Start Time",
                "Duration",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Model",
            ],
            rows,
            vec![
                Align::Left,
                Align::Left,
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
            ],
            &[8],
            0,
        ));

        output
    }

    fn format_monthly(&self, data: &[MonthlyUsage], totals: &Totals) -> String {
        let mut output = String::new();

        // Compute aggregate tier costs for banner
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for entry in data {
            for mb in &entry.model_breakdown {
                let tier = ModelTier::from_model(&mb.model);
                *tier_costs.entry(tier).or_default() += mb.cost;
            }
        }

        // Banner
        let period_label = if data.len() == 1 {
            data[0].month.clone()
        } else if let (Some(first), Some(last)) = (data.first(), data.last()) {
            format!("{} — {}", first.month, last.month)
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "monthly",
            &period_label,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        for entry in data {
            let prompt_tokens = entry.tokens.input_tokens
                + entry.tokens.cache_creation_tokens
                + entry.tokens.cache_read_tokens;

            let tier_mix_str = if !entry.model_breakdown.is_empty() {
                Self::format_tier_mix(&entry.model_breakdown)
            } else {
                "-".to_string()
            };
            let top_models_str = if !entry.model_breakdown.is_empty() {
                Self::format_top_models(
                    &entry.model_breakdown,
                    entry.total_cost,
                    self.full_model_names,
                )
            } else {
                "-".to_string()
            };

            output.push_str(&self.render_styled_table(
                vec![
                    "Month",
                    "Prompt",
                    "Output",
                    "Reasoning",
                    "Total",
                    "Cost",
                    "Tier Mix",
                    "Top Models",
                    "Days",
                ],
                vec![RenderRow {
                    cells: vec![
                        entry.month.to_string(),
                        Self::format_compact_tokens(prompt_tokens),
                        Self::format_compact_tokens(entry.tokens.output_tokens),
                        Self::format_compact_tokens(entry.tokens.reasoning_tokens),
                        Self::format_compact_tokens(entry.tokens.total()),
                        Self::format_compact_currency(entry.total_cost),
                        tier_mix_str,
                        top_models_str,
                        entry.active_days.to_string(),
                    ],
                    cost: Some(entry.total_cost),
                    is_total: false,
                }],
                vec![
                    Align::Left,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                    Align::Left,
                    Align::Left,
                    Align::Right,
                ],
                &[8, 7],
                0,
            ));

            // Model breakdown sub-table
            if !entry.model_breakdown.is_empty() {
                let mut model_rows: Vec<RenderRow> = Vec::new();
                for mb in &entry.model_breakdown {
                    let model_display = self.format_model_display(&mb.model);
                    let mb_prompt = mb.tokens.input_tokens
                        + mb.tokens.cache_creation_tokens
                        + mb.tokens.cache_read_tokens;
                    model_rows.push(RenderRow {
                        cells: vec![
                            format!("  {}", model_display),
                            Self::format_compact_tokens(mb_prompt),
                            Self::format_compact_tokens(mb.tokens.output_tokens),
                            Self::format_compact_tokens(mb.tokens.reasoning_tokens),
                            Self::format_compact_tokens(mb.tokens.total()),
                            Self::format_compact_currency(mb.cost),
                        ],
                        cost: Some(mb.cost),
                        is_total: false,
                    });
                }

                output.push('\n');
                output.push_str(&self.render_styled_table(
                    vec!["Model", "Prompt", "Output", "Reasoning", "Total", "Cost"],
                    model_rows,
                    vec![
                        Align::Left,
                        Align::Right,
                        Align::Right,
                        Align::Right,
                        Align::Right,
                        Align::Right,
                    ],
                    &[],
                    2,
                ));
            }

            output.push('\n');
        }

        let mut agg_breakdown: std::collections::HashMap<String, (TokenCounts, f64)> =
            std::collections::HashMap::new();
        for entry in data {
            for mb in &entry.model_breakdown {
                let e = agg_breakdown
                    .entry(mb.model.clone())
                    .or_insert((TokenCounts::default(), 0.0));
                e.0 += mb.tokens;
                e.1 += mb.cost;
            }
        }
        let all_breakdown: Vec<ModelCostBreakdown> = agg_breakdown
            .into_iter()
            .map(|(model, (tokens, cost))| ModelCostBreakdown {
                model,
                tokens,
                cost,
            })
            .collect();

        let tier_mix_str = Self::format_tier_mix(&all_breakdown);

        let prompt_total = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;

        let totals_row = RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                Self::format_compact_tokens(prompt_total),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                tier_mix_str,
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        };

        output.push_str(&self.render_styled_table(
            vec![
                "",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Tier Mix",
            ],
            vec![totals_row],
            vec![
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
            ],
            &[6],
            0,
        ));

        output
    }

    fn format_weekly(&self, data: &[WeeklyUsage], totals: &Totals) -> String {
        let mut output = String::new();

        // Banner — weekly has no model_breakdown so tier info is unavailable
        let tier_costs = std::collections::HashMap::new();
        let period_label = if let Some(first) = data.first() {
            first.week.clone()
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "weekly",
            &period_label,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        let mut rows: Vec<RenderRow> = Vec::new();
        for entry in data {
            let prompt_tokens = entry.tokens.input_tokens
                + entry.tokens.cache_creation_tokens
                + entry.tokens.cache_read_tokens;
            rows.push(RenderRow {
                cells: vec![
                    entry.week.to_string(),
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(entry.tokens.output_tokens),
                    Self::format_compact_tokens(entry.tokens.reasoning_tokens),
                    Self::format_compact_tokens(entry.tokens.total()),
                    Self::format_compact_currency(entry.total_cost),
                    entry.active_days.to_string(),
                ],
                cost: Some(entry.total_cost),
                is_total: false,
            });
        }

        let prompt_total = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;
        rows.push(RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                Self::format_compact_tokens(prompt_total),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                "".to_string(),
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        });

        output.push_str(&self.render_styled_table(
            vec![
                "Week",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Days",
            ],
            rows,
            vec![
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
            ],
            &[6],
            0,
        ));

        output
    }

    fn format_yearly(&self, data: &[YearlyUsage], totals: &Totals) -> String {
        let mut output = String::new();

        // Compute aggregate tier costs for banner
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for entry in data {
            for mb in &entry.model_breakdown {
                let tier = ModelTier::from_model(&mb.model);
                *tier_costs.entry(tier).or_default() += mb.cost;
            }
        }

        // Banner
        let period_label = if data.len() == 1 {
            data[0].year.clone()
        } else if let (Some(first), Some(last)) = (data.first(), data.last()) {
            format!("{} — {}", first.year, last.year)
        } else {
            "No data".to_string()
        };
        output.push_str(&Self::format_banner_generic(
            "yearly",
            &period_label,
            totals,
            &tier_costs,
        ));
        output.push('\n');

        let mut rows: Vec<RenderRow> = Vec::new();

        for entry in data {
            let prompt_tokens = entry.tokens.input_tokens
                + entry.tokens.cache_creation_tokens
                + entry.tokens.cache_read_tokens;

            let tier_mix_str = if !entry.model_breakdown.is_empty() {
                Self::format_tier_mix(&entry.model_breakdown)
            } else {
                "-".to_string()
            };
            let top_models_str = if !entry.model_breakdown.is_empty() {
                Self::format_top_models(
                    &entry.model_breakdown,
                    entry.total_cost,
                    self.full_model_names,
                )
            } else {
                "-".to_string()
            };

            rows.push(RenderRow {
                cells: vec![
                    entry.year.clone(),
                    Self::format_compact_tokens(prompt_tokens),
                    Self::format_compact_tokens(entry.tokens.output_tokens),
                    Self::format_compact_tokens(entry.tokens.reasoning_tokens),
                    Self::format_compact_tokens(entry.tokens.total()),
                    Self::format_compact_currency(entry.total_cost),
                    format!("{}mo", entry.active_months),
                    tier_mix_str,
                    top_models_str,
                ],
                cost: Some(entry.total_cost),
                is_total: false,
            });
        }

        // Aggregate model breakdown for totals sub-table
        let mut all_breakdown: Vec<ModelCostBreakdown> = data
            .iter()
            .flat_map(|e| e.model_breakdown.iter().cloned())
            .collect();
        let mut model_rows: Vec<RenderRow> = Vec::new();
        if !all_breakdown.is_empty() {
            // Merge duplicate models
            let mut merged: std::collections::HashMap<String, (TokenCounts, f64)> =
                std::collections::HashMap::new();
            for mb in &all_breakdown {
                let e = merged.entry(mb.model.clone()).or_default();
                e.0 += mb.tokens;
                e.1 += mb.cost;
            }
            all_breakdown = merged
                .into_iter()
                .map(|(model, (tokens, cost))| ModelCostBreakdown {
                    model,
                    tokens,
                    cost,
                })
                .collect();
            all_breakdown.sort_by(|a, b| {
                b.cost
                    .partial_cmp(&a.cost)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            let agg_breakdown = &all_breakdown;
            let _total_cost: f64 = agg_breakdown.iter().map(|mb| mb.cost).sum();
            for mb in agg_breakdown.iter().take(5) {
                let mb_prompt = mb.tokens.input_tokens
                    + mb.tokens.cache_creation_tokens
                    + mb.tokens.cache_read_tokens;
                model_rows.push(RenderRow {
                    cells: vec![
                        format!("  {}", self.format_model_display(&mb.model)),
                        Self::format_compact_tokens(mb_prompt),
                        Self::format_compact_tokens(mb.tokens.output_tokens),
                        Self::format_compact_tokens(mb.tokens.reasoning_tokens),
                        Self::format_compact_tokens(mb.tokens.total()),
                        Self::format_compact_currency(mb.cost),
                    ],
                    cost: Some(mb.cost),
                    is_total: false,
                });
            }
        }

        // TOTAL row
        let totals_prompt = totals.tokens.input_tokens
            + totals.tokens.cache_creation_tokens
            + totals.tokens.cache_read_tokens;
        rows.push(RenderRow {
            cells: vec![
                "TOTAL".to_string(),
                Self::format_compact_tokens(totals_prompt),
                Self::format_compact_tokens(totals.tokens.output_tokens),
                Self::format_compact_tokens(totals.tokens.reasoning_tokens),
                Self::format_compact_tokens(totals.tokens.total()),
                Self::format_compact_currency(totals.total_cost),
                String::new(),
                String::new(),
                String::new(),
            ],
            cost: Some(totals.total_cost),
            is_total: true,
        });

        output.push_str(&self.render_styled_table(
            vec![
                "Year",
                "Prompt",
                "Output",
                "Reasoning",
                "Total",
                "Cost",
                "Active",
                "Tier Mix",
                "Top Models",
            ],
            rows,
            vec![
                Align::Left,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
                Align::Left,
            ],
            &[],
            0,
        ));

        if !model_rows.is_empty() {
            output.push('\n');
            output.push_str(&self.render_styled_table(
                vec!["Model", "Prompt", "Output", "Reasoning", "Total", "Cost"],
                model_rows,
                vec![
                    Align::Left,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                    Align::Right,
                ],
                &[],
                2,
            ));
        }

        output
    }

    fn format_all_time(&self, data: &YearlyUsage) -> String {
        let mut output = String::new();

        // Compute tier costs for banner
        let mut tier_costs: std::collections::HashMap<ModelTier, f64> =
            std::collections::HashMap::new();
        for mb in &data.model_breakdown {
            let tier = ModelTier::from_model(&mb.model);
            *tier_costs.entry(tier).or_default() += mb.cost;
        }

        let totals = Totals {
            tokens: data.tokens,
            total_cost: data.total_cost,
        };

        output.push_str(&Self::format_banner_generic(
            "all-time",
            "All Time",
            &totals,
            &tier_costs,
        ));
        output.push('\n');

        let prompt_tokens = data.tokens.input_tokens
            + data.tokens.cache_creation_tokens
            + data.tokens.cache_read_tokens;

        let tier_mix_str = if !data.model_breakdown.is_empty() {
            Self::format_tier_mix(&data.model_breakdown)
        } else {
            "-".to_string()
        };

        // Single summary row
        let rows = vec![RenderRow {
            cells: vec![
                Self::format_compact_tokens(prompt_tokens),
                Self::format_compact_tokens(data.tokens.output_tokens),
                Self::format_compact_tokens(data.tokens.reasoning_tokens),
                Self::format_compact_tokens(data.tokens.total()),
                Self::format_compact_currency(data.total_cost),
                tier_mix_str,
            ],
            cost: Some(data.total_cost),
            is_total: false,
        }];

        output.push_str(&self.render_styled_table(
            vec!["Prompt", "Output", "Reasoning", "Total", "Cost", "Tier Mix"],
            rows,
            vec![
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Right,
                Align::Left,
            ],
            &[],
            0,
        ));

        // Model breakdown sub-table
        if !data.model_breakdown.is_empty() {
            output.push('\n');
            let mut model_rows: Vec<RenderRow> = Vec::new();
            let _total_cost: f64 = data.model_breakdown.iter().map(|mb| mb.cost).sum();
            for mb in data.model_breakdown.iter().take(10) {
                model_rows.push(RenderRow {
                    cells: vec![
                        if self.full_model_names {
                            mb.model.clone()
                        } else {
                            format_model_name(&mb.model, false)
                        },
                        Self::format_compact_tokens(mb.tokens.total()),
                        Self::format_compact_currency(mb.cost),
                    ],
                    cost: Some(mb.cost),
                    is_total: false,
                });
            }
            output.push_str(&self.render_styled_table(
                vec!["Model", "Tokens", "Cost"],
                model_rows,
                vec![Align::Left, Align::Right, Align::Right],
                &[],
                0,
            ));
        }

        output
    }

    fn format_blocks(&self, data: &[SessionBlock], tz: &chrono_tz::Tz) -> String {
        self.format_blocks_with_now(data, tz, chrono::Utc::now())
    }
}

/// JSON formatter for machine-readable output
///
/// Produces structured JSON output that can be easily parsed by other tools
/// or used in automation pipelines. All data is preserved in its raw form
/// for maximum flexibility.
pub struct JsonFormatter;

impl OutputFormatter for JsonFormatter {
    fn format_daily(&self, data: &[DailyUsage], totals: &Totals) -> String {
        let output = json!({
            "daily": data.iter().map(|d| {
                let mut day_json = json!({
                    "date": d.date.format("%Y-%m-%d"),
                    "tokens": {
                        "input_tokens": d.tokens.input_tokens,
                        "output_tokens": d.tokens.output_tokens,
                        "cache_creation_tokens": d.tokens.cache_creation_tokens,
                        "cache_read_tokens": d.tokens.cache_read_tokens,
                        "reasoning_tokens": d.tokens.reasoning_tokens,
                        "total": d.tokens.total(),
                    },
                    "total_cost": d.total_cost,
                    "models_used": d.models_used,
                });

                // Add verbose entries if available
                if let Some(ref entries) = d.entries {
                    day_json["entries"] = json!(entries.iter().map(|e| json!({
                        "timestamp": e.timestamp.to_rfc3339(),
                        "session_id": e.session_id,
                        "model": e.model,
                        "tokens": {
                            "input_tokens": e.tokens.input_tokens,
                            "output_tokens": e.tokens.output_tokens,
                            "cache_creation_tokens": e.tokens.cache_creation_tokens,
                            "cache_read_tokens": e.tokens.cache_read_tokens,
                            "reasoning_tokens": e.tokens.reasoning_tokens,
                            "total": e.tokens.total(),
                        },
                        "cost": e.cost,
                    })).collect::<Vec<_>>());
                }

                day_json
            }).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_daily_by_instance(&self, data: &[DailyInstanceUsage], totals: &Totals) -> String {
        let output = json!({
            "daily_by_instance": data.iter().map(|d| json!({
                "date": d.date.format("%Y-%m-%d"),
                "instance_id": d.instance_id,
                "tokens": {
                    "input_tokens": d.tokens.input_tokens,
                    "output_tokens": d.tokens.output_tokens,
                    "cache_creation_tokens": d.tokens.cache_creation_tokens,
                    "cache_read_tokens": d.tokens.cache_read_tokens,
                    "reasoning_tokens": d.tokens.reasoning_tokens,
                    "total": d.tokens.total(),
                },
                "total_cost": d.total_cost,
                "models_used": d.models_used,
            })).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_sessions(
        &self,
        data: &[SessionUsage],
        totals: &Totals,
        _tz: &chrono_tz::Tz,
    ) -> String {
        let output = json!({
            "sessions": data.iter().map(|s| json!({
                "session_id": s.session_id.as_str(),
                "start_time": s.start_time.to_rfc3339(),
                "end_time": s.end_time.to_rfc3339(),
                "duration_seconds": (s.end_time - s.start_time).num_seconds(),
                "tokens": {
                    "input_tokens": s.tokens.input_tokens,
                    "output_tokens": s.tokens.output_tokens,
                    "cache_creation_tokens": s.tokens.cache_creation_tokens,
                    "cache_read_tokens": s.tokens.cache_read_tokens,
                    "reasoning_tokens": s.tokens.reasoning_tokens,
                    "total": s.tokens.total(),
                },
                "total_cost": s.total_cost,
                "model": s.model.as_str(),
            })).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_monthly(&self, data: &[MonthlyUsage], totals: &Totals) -> String {
        let output = json!({
            "monthly": data.iter().map(|m| {
                let mut month_json = json!({
                    "month": m.month,
                    "tokens": {
                        "input_tokens": m.tokens.input_tokens,
                        "output_tokens": m.tokens.output_tokens,
                        "cache_creation_tokens": m.tokens.cache_creation_tokens,
                        "cache_read_tokens": m.tokens.cache_read_tokens,
                        "reasoning_tokens": m.tokens.reasoning_tokens,
                        "total": m.tokens.total(),
                    },
                    "total_cost": m.total_cost,
                    "active_days": m.active_days,
                });
                if !m.model_breakdown.is_empty() {
                    month_json.as_object_mut().unwrap().insert(
                        "model_breakdown".to_string(),
                        json!(m.model_breakdown.iter().map(|mb| json!({
                            "model": mb.model,
                            "tokens": {
                                "input_tokens": mb.tokens.input_tokens,
                                "output_tokens": mb.tokens.output_tokens,
                                "cache_creation_tokens": mb.tokens.cache_creation_tokens,
                                "cache_read_tokens": mb.tokens.cache_read_tokens,
                                "reasoning_tokens": mb.tokens.reasoning_tokens,
                                "total": mb.tokens.total(),
                            },
                            "cost": mb.cost,
                        })).collect::<Vec<_>>()),
                    );
                }
                month_json
            }).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_weekly(&self, data: &[WeeklyUsage], totals: &Totals) -> String {
        let output = json!({
            "weekly": data.iter().map(|w| json!({
                "week": w.week,
                "tokens": {
                    "input_tokens": w.tokens.input_tokens,
                    "output_tokens": w.tokens.output_tokens,
                    "cache_creation_tokens": w.tokens.cache_creation_tokens,
                    "cache_read_tokens": w.tokens.cache_read_tokens,
                    "reasoning_tokens": w.tokens.reasoning_tokens,
                    "total": w.tokens.total(),
                },
                "total_cost": w.total_cost,
                "active_days": w.active_days,
            })).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_yearly(&self, data: &[YearlyUsage], totals: &Totals) -> String {
        let output = json!({
            "yearly": data.iter().map(|y| {
                let mut year_json = json!({
                    "year": y.year,
                    "tokens": {
                        "input_tokens": y.tokens.input_tokens,
                        "output_tokens": y.tokens.output_tokens,
                        "cache_creation_tokens": y.tokens.cache_creation_tokens,
                        "cache_read_tokens": y.tokens.cache_read_tokens,
                        "reasoning_tokens": y.tokens.reasoning_tokens,
                        "total": y.tokens.total(),
                    },
                    "total_cost": y.total_cost,
                    "active_months": y.active_months,
                });
                if !y.model_breakdown.is_empty() {
                    year_json.as_object_mut().unwrap().insert(
                        "model_breakdown".to_string(),
                        json!(y.model_breakdown.iter().map(|mb| json!({
                            "model": mb.model,
                            "tokens": {
                                "input_tokens": mb.tokens.input_tokens,
                                "output_tokens": mb.tokens.output_tokens,
                                "cache_creation_tokens": mb.tokens.cache_creation_tokens,
                                "cache_read_tokens": mb.tokens.cache_read_tokens,
                                "reasoning_tokens": mb.tokens.reasoning_tokens,
                                "total": mb.tokens.total(),
                            },
                            "cost": mb.cost,
                        })).collect::<Vec<_>>()),
                    );
                }
                year_json
            }).collect::<Vec<_>>(),
            "totals": {
                "tokens": {
                    "input_tokens": totals.tokens.input_tokens,
                    "output_tokens": totals.tokens.output_tokens,
                    "cache_creation_tokens": totals.tokens.cache_creation_tokens,
                    "cache_read_tokens": totals.tokens.cache_read_tokens,
                    "reasoning_tokens": totals.tokens.reasoning_tokens,
                    "total": totals.tokens.total(),
                },
                "total_cost": totals.total_cost,
            }
        });

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_all_time(&self, data: &YearlyUsage) -> String {
        let mut output = json!({
            "all_time": {
                "tokens": {
                    "input_tokens": data.tokens.input_tokens,
                    "output_tokens": data.tokens.output_tokens,
                    "cache_creation_tokens": data.tokens.cache_creation_tokens,
                    "cache_read_tokens": data.tokens.cache_read_tokens,
                    "reasoning_tokens": data.tokens.reasoning_tokens,
                    "total": data.tokens.total(),
                },
                "total_cost": data.total_cost,
            }
        });

        if !data.model_breakdown.is_empty() {
            output
                .as_object_mut()
                .unwrap()
                .get_mut("all_time")
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert(
                    "model_breakdown".to_string(),
                    json!(
                        data.model_breakdown
                            .iter()
                            .map(|mb| json!({
                                "model": mb.model,
                                "tokens": {
                                    "input_tokens": mb.tokens.input_tokens,
                                    "output_tokens": mb.tokens.output_tokens,
                                    "cache_creation_tokens": mb.tokens.cache_creation_tokens,
                                    "cache_read_tokens": mb.tokens.cache_read_tokens,
                                    "reasoning_tokens": mb.tokens.reasoning_tokens,
                                    "total": mb.tokens.total(),
                                },
                                "cost": mb.cost,
                            }))
                            .collect::<Vec<_>>()
                    ),
                );
        }

        serde_json::to_string_pretty(&output).unwrap()
    }

    fn format_blocks(&self, data: &[SessionBlock], _tz: &chrono_tz::Tz) -> String {
        let output = json!({
            "blocks": data.iter().map(|b| json!({
                "start_time": b.start_time.to_rfc3339(),
                "end_time": b.end_time.to_rfc3339(),
                "is_active": b.is_active,
                "is_gap": b.is_gap,
                "session_count": b.sessions.len(),
                "tokens": {
                    "input_tokens": b.tokens.input_tokens,
                    "output_tokens": b.tokens.output_tokens,
                    "cache_creation_tokens": b.tokens.cache_creation_tokens,
                    "cache_read_tokens": b.tokens.cache_read_tokens,
                    "reasoning_tokens": b.tokens.reasoning_tokens,
                    "total": b.tokens.total(),
                },
                "total_cost": b.total_cost,
                "sessions": b.sessions.iter().map(|s| s.session_id.as_str()).collect::<Vec<_>>(),
                "models_used": &b.models_used,
            })).collect::<Vec<_>>()
        });

        serde_json::to_string_pretty(&output).unwrap()
    }
}

/// Get appropriate formatter based on JSON flag
///
/// This is the main entry point for obtaining a formatter. It returns the appropriate
/// formatter based on whether JSON output is requested.
///
/// # Arguments
///
/// * `json` - If true, returns a JSON formatter; otherwise returns a table formatter
/// * `full_model_names` - If true, shows full model names; otherwise shows shortened versions
///
/// # Returns
///
/// A boxed trait object implementing the OutputFormatter trait
///
/// # Examples
///
/// ```
/// use ccstat_terminal::output::{get_formatter, OutputFormatter};
/// use ccstat_core::aggregation_types::{DailyUsage, Totals};
/// use ccstat_core::types::{DailyDate, TokenCounts};
/// use chrono::NaiveDate;
///
/// // Get table formatter for human-readable output
/// let formatter = get_formatter(false, false);
///
/// // Get JSON formatter for machine-readable output
/// let json_formatter = get_formatter(true, false);
///
/// // Use with data
/// let daily_data = vec![
///     DailyUsage {
///         date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
///         tokens: TokenCounts::new(1000, 500, 0, 0),
///         total_cost: 0.025,
///         models_used: vec!["claude-3-opus".to_string()],
///         model_breakdown: vec![],
///         entries: None,
///     },
/// ];
/// let totals = Totals::from_daily(&daily_data);
///
/// let output = formatter.format_daily(&daily_data, &totals);
/// ```
pub fn get_formatter(json: bool, full_model_names: bool) -> Box<dyn OutputFormatter> {
    if json {
        Box::new(JsonFormatter)
    } else {
        Box::new(TableFormatter::new(full_model_names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccstat_core::aggregation_types::{MonthlyUsage, SessionBlock, SessionUsage};
    use ccstat_core::types::{DailyDate, ModelName, SessionId, TokenCounts};
    use chrono::{NaiveDate, TimeZone, Utc};

    #[test]
    fn test_number_formatting() {
        assert_eq!(TableFormatter::format_number(1234567), "1,234,567");
        assert_eq!(TableFormatter::format_number(999), "999");
        assert_eq!(TableFormatter::format_number(0), "0");
        assert_eq!(TableFormatter::format_number(1000000000), "1,000,000,000");
        assert_eq!(TableFormatter::format_number(42), "42");
    }

    #[test]
    fn test_currency_formatting() {
        assert_eq!(TableFormatter::format_currency(12.345), "$12.35");
        assert_eq!(TableFormatter::format_currency(0.0), "$0.00");
        assert_eq!(TableFormatter::format_currency(1000.0), "$1000.00");
        assert_eq!(TableFormatter::format_currency(0.001), "$0.00");
        assert_eq!(TableFormatter::format_currency(999999.99), "$999999.99");
    }

    #[test]
    fn test_get_formatter() {
        // Test JSON formatter
        let json_formatter = get_formatter(true, false);
        assert!(
            json_formatter
                .format_daily(&[], &Totals::default())
                .contains("\"daily\"")
        );

        // Test table formatter with full model names
        let table_formatter = get_formatter(false, true);
        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
            tokens: TokenCounts::new(100, 50, 10, 5),
            total_cost: 1.25,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![],
            entries: None,
        }];
        let totals = Totals::from_daily(&daily_data);
        let output = table_formatter.format_daily(&daily_data, &totals);
        assert!(output.contains("2024-01-01"));
    }

    #[test]
    fn test_table_formatter_daily() {
        let formatter = TableFormatter::new(false).with_max_width(160);

        // Test with empty data
        let empty_totals = Totals::default();
        let empty_output = formatter.format_daily(&[], &empty_totals);
        let empty_plain = console::strip_ansi_codes(&empty_output);
        assert!(empty_plain.contains("TOTAL"));

        // Test with single day
        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 2.50,
            models_used: vec!["claude-3-opus".to_string(), "claude-3-sonnet".to_string()],
            model_breakdown: vec![],
            entries: None,
        }];
        let totals = Totals::from_daily(&daily_data);
        let output = formatter.format_daily(&daily_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        assert!(plain.contains("2024-03-15"));
        // New compact format: prompt = input(1000) + cache_create(100) + cache_read(50) = 1150 → "1.1k"
        assert!(plain.contains("1.1k") || plain.contains("1.2k"));
        // Output tokens: 500 → "500"
        assert!(plain.contains("500"));
        // Cost: $2.50
        assert!(plain.contains("$2.5"));
        assert!(plain.contains("TOTAL"));

        // Test with multiple days
        let multi_day_data = vec![
            DailyUsage {
                date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
                tokens: TokenCounts::new(1000, 500, 0, 0),
                total_cost: 1.50,
                models_used: vec!["claude-3-opus".to_string()],
                model_breakdown: vec![],
                entries: None,
            },
            DailyUsage {
                date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 16).unwrap()),
                tokens: TokenCounts::new(2000, 1000, 200, 100),
                total_cost: 3.00,
                models_used: vec!["claude-3-sonnet".to_string()],
                model_breakdown: vec![],
                entries: None,
            },
        ];
        let multi_totals = Totals::from_daily(&multi_day_data);
        let multi_output = formatter.format_daily(&multi_day_data, &multi_totals);
        let multi_plain = console::strip_ansi_codes(&multi_output);

        assert!(multi_plain.contains("2024-03-15"));
        assert!(multi_plain.contains("2024-03-16"));
        // Total prompt tokens: input(3000) + cache(300) = 3300 → compact format
        assert!(multi_plain.contains("3.3k") || multi_plain.contains("3.2k"));
    }

    #[test]
    fn test_table_formatter_daily_verbose() {
        let formatter = TableFormatter::new(false).with_max_width(160);

        // Create verbose entries
        let timestamp = Utc.with_ymd_and_hms(2024, 3, 15, 10, 30, 0).unwrap();
        let verbose_entry = ccstat_core::aggregation_types::VerboseEntry {
            timestamp,
            session_id: "test-session".to_string(),
            model: "claude-3-opus".to_string(),
            tokens: TokenCounts::new(100, 50, 10, 5),
            cost: 0.25,
        };

        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            tokens: TokenCounts::new(100, 50, 10, 5),
            total_cost: 0.25,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![],
            entries: Some(vec![verbose_entry]),
        }];

        let totals = Totals::from_daily(&daily_data);
        let output = formatter.format_daily(&daily_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        // Verbose mode should show detailed entries
        assert!(plain.contains("=== 2024-03-15 ==="));
        assert!(plain.contains("test-session"));
        assert!(plain.contains("10:30:00"));
        assert!(plain.contains("Day Total"));
        assert!(plain.contains("OVERALL SUMMARY"));
    }

    #[test]
    fn test_table_formatter_daily_by_instance() {
        let formatter = TableFormatter::new(false).with_max_width(160);

        let instance_data = vec![
            DailyInstanceUsage {
                date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
                instance_id: "instance-1".to_string(),
                tokens: TokenCounts::new(1000, 500, 0, 0),
                total_cost: 1.50,
                models_used: vec!["claude-3-opus".to_string()],
                model_breakdown: vec![],
            },
            DailyInstanceUsage {
                date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
                instance_id: "instance-2".to_string(),
                tokens: TokenCounts::new(2000, 1000, 100, 50),
                total_cost: 3.00,
                models_used: vec!["claude-3-sonnet".to_string()],
                model_breakdown: vec![],
            },
        ];

        let totals = Totals::from_daily_instances(&instance_data);
        let output = formatter.format_daily_by_instance(&instance_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        assert!(plain.contains("instance-1"));
        assert!(plain.contains("instance-2"));
        assert!(plain.contains("2024-03-15"));
        assert!(plain.contains("Prompt"));
        assert!(plain.contains("3.1k")); // Total prompt tokens (compact)
        assert!(plain.contains("$4.5")); // Total cost
    }

    #[test]
    fn test_table_formatter_sessions() {
        let formatter = TableFormatter::new(false).with_max_width(160);
        let tz = chrono_tz::UTC;

        let start_time = Utc.with_ymd_and_hms(2024, 3, 15, 10, 0, 0).unwrap();
        let end_time = Utc.with_ymd_and_hms(2024, 3, 15, 12, 30, 0).unwrap();

        let sessions = vec![SessionUsage {
            session_id: SessionId::new("session-123"),
            start_time,
            end_time,
            tokens: TokenCounts::new(5000, 2500, 500, 250),
            total_cost: 7.50,
            model: ModelName::new("claude-3-opus"),
        }];

        let totals = Totals::from_sessions(&sessions);
        let output = formatter.format_sessions(&sessions, &totals, &tz);
        let plain = console::strip_ansi_codes(&output);

        assert!(plain.contains("session-123"));
        assert!(plain.contains("2h 30m")); // Duration
        assert!(plain.contains("Prompt"));
        assert!(plain.contains("5.8k")); // Prompt tokens (5000+500+250)
        assert!(plain.contains("$7.5"));
        assert!(plain.contains("Opus")); // Model name (shortened)
    }

    #[test]
    fn test_table_formatter_monthly() {
        let formatter = TableFormatter::new(true).with_max_width(160); // Test with full model names

        let monthly_data = vec![
            MonthlyUsage {
                month: "2024-01".to_string(),
                tokens: TokenCounts::new(100000, 50000, 10000, 5000),
                total_cost: 150.00,
                active_days: 15,
                model_breakdown: vec![],
            },
            MonthlyUsage {
                month: "2024-02".to_string(),
                tokens: TokenCounts::new(200000, 100000, 20000, 10000),
                total_cost: 300.00,
                active_days: 20,
                model_breakdown: vec![],
            },
        ];

        let totals = Totals::from_monthly(&monthly_data);
        let output = formatter.format_monthly(&monthly_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        assert!(plain.contains("2024-01"));
        assert!(plain.contains("2024-02"));
        assert!(plain.contains("Prompt"));
        assert!(plain.contains("115k")); // 100000+10000+5000 prompt tokens (compact)
        assert!(plain.contains("230k")); // 200000+20000+10000 output tokens (compact)
        assert!(plain.contains("$450")); // Total cost
        assert!(plain.contains("15")); // Active days
        assert!(plain.contains("20"));
    }

    #[test]
    fn test_table_formatter_blocks() {
        let formatter = TableFormatter::new(false).with_max_width(160);
        let tz = chrono_tz::US::Eastern;

        // Use fixed time for deterministic testing
        let now = Utc.with_ymd_and_hms(2024, 7, 15, 12, 0, 0).unwrap();

        // Create sessions for the blocks
        let session1 = SessionUsage {
            session_id: SessionId::new("session-1"),
            start_time: now - chrono::Duration::hours(2),
            end_time: now - chrono::Duration::hours(1),
            tokens: TokenCounts::new(1500, 750, 150, 75),
            total_cost: 2.25,
            model: ModelName::new("claude-3-opus"),
        };

        let session2 = SessionUsage {
            session_id: SessionId::new("session-2"),
            start_time: now - chrono::Duration::hours(1),
            end_time: now,
            tokens: TokenCounts::new(1500, 750, 150, 75),
            total_cost: 2.25,
            model: ModelName::new("claude-3-sonnet"),
        };

        let session3 = SessionUsage {
            session_id: SessionId::new("session-3"),
            start_time: now - chrono::Duration::hours(10),
            end_time: now - chrono::Duration::hours(9),
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 1.50,
            model: ModelName::new("claude-3-haiku"),
        };

        let active_block = SessionBlock {
            start_time: now - chrono::Duration::hours(2),
            end_time: now + chrono::Duration::hours(3),
            actual_start_time: Some(now - chrono::Duration::hours(2)),
            actual_end_time: Some(now - chrono::Duration::minutes(30)),
            is_active: true,
            is_gap: false,
            sessions: vec![session1, session2],
            tokens: TokenCounts::new(3000, 1500, 300, 150),
            total_cost: 4.50,
            models_used: vec!["claude-3-opus".to_string(), "claude-3-sonnet".to_string()],
            projects_used: vec![],
            warning: None,
        };

        let expired_block = SessionBlock {
            start_time: now - chrono::Duration::hours(10),
            end_time: now - chrono::Duration::hours(5),
            actual_start_time: Some(now - chrono::Duration::hours(10)),
            actual_end_time: Some(now - chrono::Duration::hours(5) - chrono::Duration::minutes(30)),
            is_active: false,
            is_gap: false,
            sessions: vec![session3],
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 1.50,
            models_used: vec!["claude-3-haiku".to_string()],
            projects_used: vec![],
            warning: None,
        };

        // Create a gap block for testing
        let gap_block = SessionBlock {
            start_time: now - chrono::Duration::hours(20),
            end_time: now - chrono::Duration::hours(15),
            actual_start_time: None,
            actual_end_time: None,
            is_active: false,
            is_gap: true,
            sessions: vec![],
            tokens: TokenCounts::new(0, 0, 0, 0),
            total_cost: 0.0,
            models_used: vec![],
            projects_used: vec![],
            warning: None,
        };

        let blocks = vec![gap_block, active_block, expired_block];
        let output = formatter.format_blocks_with_now(&blocks, &tz, now);
        let plain = console::strip_ansi_codes(&output);

        assert!(plain.contains("GAP"));
        assert!(plain.contains("ACTIVE"));
        assert!(plain.contains("Complete"));
        assert!(plain.contains("Prompt"));
        assert!(plain.contains("3.5k")); // Active block prompt (3000+300+150)
        assert!(plain.contains("1.1k")); // Expired block prompt (1000+100+50)
        assert!(plain.contains("$4.5"));
        assert!(plain.contains("$1.5"));
        // Now we can reliably test time remaining with fixed timestamp
        assert!(plain.contains("3h 0m")); // Active block has 3 hours remaining
    }

    #[test]
    fn test_json_formatter_daily() {
        let formatter = JsonFormatter;

        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 2.50,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![],
            entries: None,
        }];

        let totals = Totals::from_daily(&daily_data);
        let output = formatter.format_daily(&daily_data, &totals);

        // Parse JSON to verify structure
        let json: serde_json::Value =
            serde_json::from_str(&output).expect("Failed to parse JSON output");
        assert_eq!(json["daily"][0]["date"], "2024-03-15");
        assert_eq!(json["daily"][0]["tokens"]["input_tokens"], 1000);
        assert_eq!(json["daily"][0]["total_cost"], 2.5);
        assert_eq!(json["totals"]["total_cost"], 2.5);
    }

    #[test]
    fn test_json_formatter_daily_by_instance() {
        let formatter = JsonFormatter;

        let instance_data = vec![DailyInstanceUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            instance_id: "instance-1".to_string(),
            tokens: TokenCounts::new(1000, 500, 0, 0),
            total_cost: 1.50,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![],
        }];

        let totals = Totals::from_daily_instances(&instance_data);
        let output = formatter.format_daily_by_instance(&instance_data, &totals);

        let json: serde_json::Value =
            serde_json::from_str(&output).expect("Failed to parse JSON output");
        assert_eq!(json["daily_by_instance"][0]["instance_id"], "instance-1");
        assert_eq!(json["daily_by_instance"][0]["tokens"]["input_tokens"], 1000);
    }

    #[test]
    fn test_json_formatter_sessions() {
        let formatter = JsonFormatter;
        let tz = chrono_tz::UTC;

        let start_time = Utc.with_ymd_and_hms(2024, 3, 15, 10, 0, 0).unwrap();
        let end_time = Utc.with_ymd_and_hms(2024, 3, 15, 12, 30, 0).unwrap();

        let sessions = vec![SessionUsage {
            session_id: SessionId::new("session-123"),
            start_time,
            end_time,
            tokens: TokenCounts::new(5000, 2500, 0, 0),
            total_cost: 7.50,
            model: ModelName::new("claude-3-opus"),
        }];

        let totals = Totals::from_sessions(&sessions);
        let output = formatter.format_sessions(&sessions, &totals, &tz);

        let json: serde_json::Value =
            serde_json::from_str(&output).expect("Failed to parse JSON output");
        assert_eq!(json["sessions"][0]["session_id"], "session-123");
        assert_eq!(json["sessions"][0]["duration_seconds"], 9000); // 2.5 hours
        assert_eq!(json["sessions"][0]["total_cost"], 7.5);
    }

    #[test]
    fn test_json_formatter_monthly() {
        let formatter = JsonFormatter;

        let monthly_data = vec![MonthlyUsage {
            month: "2024-01".to_string(),
            tokens: TokenCounts::new(100000, 50000, 0, 0),
            total_cost: 150.00,
            active_days: 15,
            model_breakdown: vec![],
        }];

        let totals = Totals::from_monthly(&monthly_data);
        let output = formatter.format_monthly(&monthly_data, &totals);

        let json: serde_json::Value =
            serde_json::from_str(&output).expect("Failed to parse JSON output");
        assert_eq!(json["monthly"][0]["month"], "2024-01");
        assert_eq!(json["monthly"][0]["active_days"], 15);
        assert_eq!(json["totals"]["total_cost"], 150.0);
    }

    #[test]
    fn test_json_formatter_blocks() {
        let formatter = JsonFormatter;
        let tz = chrono_tz::UTC;

        // Use fixed time for deterministic testing
        let now = Utc.with_ymd_and_hms(2024, 7, 15, 12, 0, 0).unwrap();

        let session = SessionUsage {
            session_id: SessionId::new("session-1"),
            start_time: now - chrono::Duration::hours(2),
            end_time: now - chrono::Duration::hours(1),
            tokens: TokenCounts::new(3000, 1500, 0, 0),
            total_cost: 4.50,
            model: ModelName::new("claude-3-opus"),
        };

        let block = SessionBlock {
            start_time: now - chrono::Duration::hours(2),
            end_time: now + chrono::Duration::hours(3),
            actual_start_time: Some(now - chrono::Duration::hours(2)),
            actual_end_time: Some(now - chrono::Duration::hours(1)),
            is_active: true,
            is_gap: false,
            sessions: vec![session],
            tokens: TokenCounts::new(3000, 1500, 0, 0),
            total_cost: 4.50,
            models_used: vec!["claude-3-opus".to_string()],
            projects_used: vec![],
            warning: None,
        };

        let blocks = vec![block];
        let output = formatter.format_blocks(&blocks, &tz);

        let json: serde_json::Value =
            serde_json::from_str(&output).expect("Failed to parse JSON output");
        assert_eq!(json["blocks"][0]["is_active"], true);
        assert_eq!(json["blocks"][0]["session_count"], 1);
        assert_eq!(json["blocks"][0]["total_cost"], 4.5);
    }

    #[test]
    fn test_datetime_formatting_with_timezone() {
        let utc_time = Utc.with_ymd_and_hms(2024, 3, 15, 15, 30, 0).unwrap();

        // Test with UTC
        let utc_formatted = TableFormatter::format_datetime_with_tz(&utc_time, &chrono_tz::UTC);
        assert!(utc_formatted.contains("2024-03-15 15:30"));
        assert!(utc_formatted.contains("UTC"));

        // Test with Eastern timezone
        let est_formatted =
            TableFormatter::format_datetime_with_tz(&utc_time, &chrono_tz::US::Eastern);
        // On 2024-03-15, US/Eastern is in EDT (UTC-4)
        assert!(est_formatted.contains("2024-03-15 11:30"));
        assert!(est_formatted.contains("EDT"));
    }

    #[test]
    fn test_edge_cases() {
        let formatter = TableFormatter::new(false).with_max_width(160);

        // Test with zero tokens
        let zero_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
            tokens: TokenCounts::new(0, 0, 0, 0),
            total_cost: 0.0,
            models_used: vec![],
            model_breakdown: vec![],
            entries: None,
        }];
        let zero_totals = Totals::from_daily(&zero_data);
        let zero_output = formatter.format_daily(&zero_data, &zero_totals);
        let zero_plain = console::strip_ansi_codes(&zero_output);
        // Compact currency for 0 is "$0"
        assert!(zero_plain.contains("$0"));

        // Test with very large numbers
        let large_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
            tokens: TokenCounts::new(999999999, 888888888, 777777777, 666666666),
            total_cost: 9999999.99,
            models_used: vec!["model".to_string()],
            model_breakdown: vec![],
            entries: None,
        }];
        let large_totals = Totals::from_daily(&large_data);
        let large_output = formatter.format_daily(&large_data, &large_totals);
        let large_plain = console::strip_ansi_codes(&large_output);
        // Total tokens: 999999999+888888888+777777777+666666666 = 3,333,333,330 → "3.33B"
        assert!(large_plain.contains("3.33B"));
    }

    // -----------------------------------------------------------------------
    // Tests for new tier-aware formatting helpers
    // -----------------------------------------------------------------------

    #[test]
    fn test_compact_tokens() {
        assert_eq!(TableFormatter::format_compact_tokens(0), "0");
        assert_eq!(TableFormatter::format_compact_tokens(42), "42");
        assert_eq!(TableFormatter::format_compact_tokens(999), "999");
        assert_eq!(TableFormatter::format_compact_tokens(1000), "1k");
        assert_eq!(TableFormatter::format_compact_tokens(1500), "1.5k");
        assert_eq!(TableFormatter::format_compact_tokens(82900), "82.9k");
        assert_eq!(TableFormatter::format_compact_tokens(100_000), "100k");
        // 999,999 rounds up to 1000k with 1 decimal
        assert_eq!(TableFormatter::format_compact_tokens(999_999), "1000k");
        assert_eq!(TableFormatter::format_compact_tokens(1_000_000), "1M");
        assert_eq!(TableFormatter::format_compact_tokens(8_490_000), "8.49M");
        assert_eq!(TableFormatter::format_compact_tokens(1_000_000_000), "1B");
        assert_eq!(
            TableFormatter::format_compact_tokens(3_230_000_000),
            "3.23B"
        );
    }

    #[test]
    fn test_compact_currency() {
        assert_eq!(TableFormatter::format_compact_currency(0.0), "$0");
        assert_eq!(TableFormatter::format_compact_currency(2.5), "$2.5");
        assert_eq!(TableFormatter::format_compact_currency(103.8), "$103.8");
        assert_eq!(TableFormatter::format_compact_currency(999.9), "$999.9");
        assert_eq!(TableFormatter::format_compact_currency(1509.0), "$1,509");
        assert_eq!(
            TableFormatter::format_compact_currency(9999999.0),
            "$9,999,999"
        );
    }

    #[test]
    fn test_model_tier_classification() {
        assert_eq!(
            ModelTier::from_model("claude-opus-4-20250514"),
            ModelTier::Flagship
        );
        assert_eq!(ModelTier::from_model("claude-3-opus"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gpt-5"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("gpt-5.4"), ModelTier::Flagship);
        assert_eq!(ModelTier::from_model("o3-mini"), ModelTier::Big);
        assert_eq!(
            ModelTier::from_model("claude-sonnet-4-20250514"),
            ModelTier::Mid
        );
        assert_eq!(ModelTier::from_model("claude-3-sonnet"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("gpt-4o"), ModelTier::Mid);
        assert_eq!(ModelTier::from_model("claude-3-haiku"), ModelTier::Big);
        assert_eq!(ModelTier::from_model("gpt-4o-mini"), ModelTier::Big);
        assert_eq!(
            ModelTier::from_model("some-unknown-model"),
            ModelTier::Unknown
        );
    }

    #[test]
    fn test_tier_label_uses_big_not_small() {
        // The user-facing label must be "big", never "small"
        assert_eq!(ModelTier::Big.label(), "big");
        assert_eq!(ModelTier::Flagship.label(), "flagship");
        assert_eq!(ModelTier::Mid.label(), "mid");
        assert_eq!(ModelTier::Unknown.label(), "unknown");
    }

    #[test]
    fn test_render_tier_bar() {
        // 100% flagship
        let bar = render_tier_bar(100.0, 0.0, 0.0);
        assert!(bar.contains('█'));
        assert!(!bar.contains('▓'));
        assert!(!bar.contains('░'));
        assert_eq!(bar.chars().count(), 8);

        // 0% all tiers (empty)
        let bar = render_tier_bar(0.0, 0.0, 0.0);
        assert_eq!(bar.chars().count(), 8);
        assert!(bar.chars().all(|c| c == '░'));

        // Mixed
        let bar = render_tier_bar(60.0, 20.0, 20.0);
        assert_eq!(bar.chars().count(), 8);
    }

    #[test]
    fn test_format_tier_mix_empty() {
        let mix = TableFormatter::format_tier_mix(&[]);
        assert_eq!(mix, "-");
    }

    #[test]
    fn test_format_top_models_empty() {
        let models = TableFormatter::format_top_models(&[], 0.0, false);
        assert_eq!(models, "-");
    }

    #[test]
    fn test_daily_banner_present() {
        let formatter = TableFormatter::new(false).with_max_width(160);
        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 2.50,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![],
            entries: None,
        }];
        let totals = Totals::from_daily(&daily_data);
        let output = formatter.format_daily(&daily_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        // Banner should be present (Unicode on normal terminals, ASCII on TERM=dumb)
        if TableFormatter::supports_unicode_output() {
            assert!(plain.contains("╭"));
            assert!(plain.contains("╮"));
        } else {
            assert!(plain.contains("+"));
        }
        assert!(plain.contains("ccstat · daily"));
        assert!(plain.contains("Insight:"));
    }

    #[test]
    fn test_banner_line_widths_and_charsets() {
        let mut tier_costs = std::collections::HashMap::new();
        tier_costs.insert(ModelTier::Flagship, 12.5);
        tier_costs.insert(ModelTier::Mid, 2.5);
        let totals = Totals {
            tokens: TokenCounts::new(100_000, 50_000, 0, 0),
            total_cost: 15.0,
        };

        for charset in [TableCharset::unicode(), TableCharset::ascii()] {
            let banner = TableFormatter::format_banner_generic_with_options(
                "daily",
                "May 2026",
                &totals,
                &tier_costs,
                false,
                charset,
            );
            let widths: Vec<usize> = banner.lines().map(console::measure_text_width).collect();
            assert_eq!(widths.len(), 4);
            assert!(widths.windows(2).all(|w| w[0] == w[1]), "widths={widths:?}");
        }

        // Verify literal ANSI escape codes inside headline/insight align identically via measure_text_width
        let headline = "\x1b[1;36mccstat\x1b[0m · daily · May 2026 · Total $15 · 150k tokens";
        let line2 = "Insight: \x1b[2mflagship-heavy period\x1b[0m";
        let h_w = console::measure_text_width(headline);
        let l2_w = console::measure_text_width(line2);
        let inner = h_w.max(l2_w).max(72);
        let r1 = format!("│ {headline}{} │", " ".repeat(inner - h_w));
        let r2 = format!("│ {line2}{} │", " ".repeat(inner - l2_w));
        assert_eq!(
            console::measure_text_width(&r1),
            console::measure_text_width(&r2)
        );
    }

    #[test]
    fn test_align_text_unicode_and_ansi() {
        let bar = "████████ flagship 100%";
        let aligned = TableFormatter::align_text(bar, 24, Align::Left);
        assert_eq!(console::measure_text_width(&aligned), 24);
        assert!(aligned.starts_with(bar));

        // Test ANSI-escaped string without mutating global colored state
        let colored_cell = "\x1b[95m████████\x1b[0m flagship 100%";
        let aligned_colored = TableFormatter::align_text(colored_cell, 25, Align::Left);
        assert_eq!(console::measure_text_width(&aligned_colored), 25);
        assert!(aligned_colored.ends_with(' '));
    }

    #[test]
    fn test_collapse_priority_drops_top_models_before_tier_mix() {
        let headers = vec![
            "Date",
            "Prompt",
            "Output",
            "Reasoning",
            "Total",
            "Cost",
            "Tier Mix",
            "Top Models",
        ];
        let rows = vec![RenderRow {
            cells: vec![
                "2026-05-14".into(),
                "101.97M".into(),
                "422.5k".into(),
                "0".into(),
                "102.39M".into(),
                "$72.2".into(),
                "████████ flagship 100%".into(),
                "Opus 4.7 100% · Sonnet 4.5   0%".into(),
            ],
            cost: Some(72.2),
            is_total: false,
        }];
        let mut header_cells: Vec<String> = headers.iter().map(|h| h.to_string()).collect();
        let _ = &mut header_cells;
        let mut visible: Vec<usize> = (0..headers.len()).collect();
        let mut widths = TableFormatter::measure_widths(&header_cells, &rows, &visible);
        let collapse_priority = [7usize, 6usize];
        let max_width = 90usize;
        while TableFormatter::table_width(&widths, &visible) > max_width {
            let mut removed = false;
            for candidate in collapse_priority.iter() {
                if let Some(pos) = visible.iter().position(|idx| idx == candidate) {
                    visible.remove(pos);
                    removed = true;
                    break;
                }
            }
            if !removed {
                break;
            }
            widths = TableFormatter::measure_widths(&header_cells, &rows, &visible);
        }
        assert!(visible.contains(&6), "Tier Mix should stay visible");
        assert!(!visible.contains(&7), "Top Models should drop first");
    }

    #[test]
    fn test_narrow_width_end_to_end() {
        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2026, 5, 14).unwrap()),
            tokens: TokenCounts::new(101_970_000, 422_500, 0, 0),
            total_cost: 72.2,
            models_used: vec![
                "claude-opus-4-6".to_string(),
                "claude-sonnet-4-5".to_string(),
            ],
            model_breakdown: vec![
                ModelCostBreakdown {
                    model: "claude-opus-4-6".to_string(),
                    tokens: TokenCounts::new(90_000_000, 380_000, 0, 0),
                    cost: 65.0,
                },
                ModelCostBreakdown {
                    model: "claude-sonnet-4-5".to_string(),
                    tokens: TokenCounts::new(11_970_000, 42_500, 0, 0),
                    cost: 7.2,
                },
            ],
            entries: None,
        }];
        let totals = Totals::from_daily(&daily_data);

        // At 90 cols: Top Models drops first while Tier Mix stays visible
        let formatter_90 = TableFormatter::new(false).with_max_width(90);
        let output_90 = formatter_90.format_daily(&daily_data, &totals);
        let plain_90 = console::strip_ansi_codes(&output_90);
        assert!(plain_90.contains("Tier Mix"));
        assert!(!plain_90.contains("Top Models"));
        // Banner lines are the first 4 lines; check all rendered table lines <= 90 cols
        for line in plain_90.lines().skip(4) {
            assert!(
                console::measure_text_width(line) <= 90,
                "table line exceeded 90 cols ({}): {}",
                console::measure_text_width(line),
                line
            );
        }

        // At 80 cols: both Top Models and Tier Mix collapse so core numeric columns stay intact
        let formatter_80 = TableFormatter::new(false).with_max_width(80);
        let output_80 = formatter_80.format_daily(&daily_data, &totals);
        let plain_80 = console::strip_ansi_codes(&output_80);
        assert!(plain_80.contains("Prompt"));
        assert!(plain_80.contains("Cost"));
        assert!(!plain_80.contains("Top Models"));
        for line in plain_80.lines().skip(4) {
            assert!(
                console::measure_text_width(line) <= 80,
                "table line exceeded 80 cols ({}): {}",
                console::measure_text_width(line),
                line
            );
        }
    }

    #[test]
    fn test_daily_table_new_columns() {
        let formatter = TableFormatter::new(false).with_max_width(160);
        let daily_data = vec![DailyUsage {
            date: DailyDate::new(NaiveDate::from_ymd_opt(2024, 3, 15).unwrap()),
            tokens: TokenCounts::new(1000, 500, 100, 50),
            total_cost: 2.50,
            models_used: vec!["claude-3-opus".to_string()],
            model_breakdown: vec![ModelCostBreakdown {
                model: "claude-3-opus".to_string(),
                tokens: TokenCounts::new(1000, 500, 100, 50),
                cost: 2.50,
            }],
            entries: None,
        }];
        let totals = Totals::from_daily(&daily_data);
        let output = formatter.format_daily(&daily_data, &totals);
        let plain = console::strip_ansi_codes(&output);

        // New column headers should be present
        assert!(plain.contains("Prompt"));
        assert!(plain.contains("Reasoning"));
        assert!(plain.contains("Tier Mix"));
        assert!(plain.contains("Top Models"));

        // Old column headers should NOT be present
        assert!(!plain.contains("Cache Create"));
        assert!(!plain.contains("Cache Read"));
    }
}
