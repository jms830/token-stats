//! ccstat - Analyze AI coding tool usage data

use ccstat::{
    aggregation::{
        Aggregator, BillingBlockParams, Totals, create_and_filter_billing_blocks,
        filter_monthly_data,
    },
    cli::{
        BlocksArgs, Cli, Command, McpArgs, PromptAction, Provider, QuotaAction, QuotaArgs,
        QuotaPromptArgs, Report, ServeArgs, WeeklyArgs, is_statusline_command, parse_date_filter,
        parse_weekday, resolve_provider_report, validate_provider_report,
    },
    cost_calculator::CostCalculator,
    data_loader::DataLoader,
    error::{CcstatError, Result},
    filters::{MonthFilter, UsageFilter},
    live_monitor::{CommandType, LiveMonitor},
    output::get_formatter,
    pricing_fetcher::PricingFetcher,
    provider::ProviderDataLoader,
    quota::{QuotaConfig, QuotaEngine, QuotaSnapshot, dispatch_alert_webhook},
    timezone::TimezoneConfig,
};
use ccstat_terminal::quota_output::{
    format_quota_alerts_json, format_quota_alerts_statusline, format_quota_alerts_text,
    format_quota_json, format_quota_statusline, format_quota_table, format_quota_watch_frame,
};
use chrono::Datelike;
use clap::Parser;
use std::io::Write;
use std::sync::Arc;
use tracing::{info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

/// Approximate maximum tokens for a 5-hour billing block
const APPROX_MAX_TOKENS_PER_BLOCK: f64 = 10_000_000.0;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn create_aggregator_with_timezone(
    cost_calculator: Arc<CostCalculator>,
    show_progress: bool,
    timezone: Option<&str>,
    utc: bool,
) -> Result<Aggregator> {
    let tz_config = TimezoneConfig::from_cli(timezone, utc)?;
    info!("Using timezone: {}", tz_config.display_name());
    Ok(Aggregator::new(cost_calculator, tz_config).with_progress(show_progress))
}

async fn init_data_loader(show_progress: bool, intern: bool, arena: bool) -> Result<DataLoader> {
    Ok(DataLoader::new()
        .await?
        .with_progress(show_progress)
        .with_interning(intern)
        .with_arena(arena))
}

fn build_usage_filter(cli: &Cli, aggregator: &Aggregator) -> Result<UsageFilter> {
    let mut filter = UsageFilter::new();
    if let Some(since_str) = &cli.since {
        filter = filter.with_since(parse_date_filter(since_str)?);
    }
    if let Some(until_str) = &cli.until {
        filter = filter.with_until(parse_date_filter(until_str)?);
    }
    if let Some(project_name) = &cli.project {
        filter = filter.with_project(project_name.clone());
    }
    filter = filter.with_timezone(aggregator.timezone_config().tz);
    Ok(filter)
}

fn show_progress(cli: &Cli) -> bool {
    !cli.json && !cli.watch && is_terminal::is_terminal(std::io::stdout())
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Skip logging for statusline (it writes to stdout and must be fast).
    // For MCP stdio mode, write all logs to stderr so stdout carries pure JSON-RPC 2.0.
    if matches!(cli.command, Some(Command::Mcp(_)) | Some(Command::Serve(_))) {
        let default_level = if cli.verbose { "ccstat=info" } else { "warn" };
        let filter = tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_level));
        tracing_subscriber::registry()
            .with(filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(std::io::stderr)
                    .with_ansi(false),
            )
            .init();
    } else if !is_statusline_command(&cli.command) {
        let default_level = if cli.verbose { "ccstat=info" } else { "warn" };
        let filter = tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_level));
        // Logs go to stderr so `--json` output on stdout stays parseable.
        tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
            .init();
    }

    match &cli.command {
        // No command → show help
        None => {
            use clap::CommandFactory;
            Cli::command().print_help()?;
            println!();
            return Ok(());
        }

        // Hidden alias: watch → blocks --watch --active
        Some(Command::Watch(args)) => {
            info!("Running live billing block monitor");
            let mut cli_with_watch = cli.clone();
            cli_with_watch.watch = true;
            handle_blocks_command(
                &cli_with_watch,
                &BlocksArgs {
                    active: true,
                    recent: false,
                    token_limit: None,
                    session_duration: 5.0,
                    max_cost: args.max_cost,
                },
            )
            .await?;
        }

        // Quota & tokenmaxx pacing
        Some(Command::Quota(args)) => {
            handle_quota_command(&cli, args).await?;
        }

        // Stdio MCP server
        Some(Command::Mcp(args)) => {
            handle_mcp_command(args).await?;
        }

        // Loopback HTTP quota server for T3 Code `usageLimitSources`
        Some(Command::Serve(args)) => {
            handle_serve_command(args).await?;
        }

        // Provider/report commands (includes both explicit provider and shortcuts)
        Some(cmd) => {
            let (provider, report) = resolve_provider_report(cmd)
                .expect("Watch, Quota, Mcp, and Serve are handled above");
            validate_provider_report(provider, &report)?;

            dispatch_provider_report(&cli, provider, &report).await?;
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Report dispatch
// ---------------------------------------------------------------------------

async fn handle_mcp_command(args: &McpArgs) -> Result<()> {
    let config = QuotaConfig::load(args.config.as_deref())?;
    ccstat::mcp::McpServer::from_config(config)
        .serve_stdio()
        .await
}

async fn handle_serve_command(args: &ServeArgs) -> Result<()> {
    let config = QuotaConfig::load(args.config.as_deref())?;
    let engine = QuotaEngine::with_default_providers(config.clone());
    let token = match args.token_env.as_deref() {
        Some(var_name) => {
            let trimmed = var_name.trim();
            if trimmed.is_empty() {
                None
            } else {
                std::env::var(trimmed).ok().filter(|v| !v.trim().is_empty())
            }
        }
        None => std::env::var("CCSTAT_SERVE_TOKEN")
            .ok()
            .filter(|v| !v.trim().is_empty()),
    };

    let auth_mode = if token.is_some() {
        "bearer-protected"
    } else {
        "unauthenticated loopback"
    };
    let server = ccstat::quota::QuotaHttpServer::bind(
        &args.bind,
        engine,
        config,
        token,
        args.alert_interval,
    )
    .await?;
    let bound = server.local_addr()?;
    eprintln!("ccstat serve listening on http://{bound}/v1/quota-accounts ({auth_mode})");
    server
        .serve_until(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}

async fn handle_quota_command(cli: &Cli, args: &QuotaArgs) -> Result<()> {
    if let Some(QuotaAction::Prompt(prompt_args)) = &args.action {
        return handle_quota_prompt_command(cli, args, prompt_args).await;
    }
    let config = QuotaConfig::load(args.config.as_deref())?;
    let engine = QuotaEngine::with_default_providers(config.clone());
    let filter = args.provider.into_kind();

    if !cli.watch {
        let snapshot = collect_quota_snapshot_for_args(&config, &engine, args, filter).await?;
        render_quota_output(cli, args, &snapshot);
        return Ok(());
    }

    let interval_secs = cli.interval.max(1);
    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(interval_secs));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);

    let interactive_tty = !cli.json
        && !args.statusline
        && !args.alerts_only
        && is_terminal::is_terminal(std::io::stdout());

    if interactive_tty {
        print!("\x1b[2J\x1b[H");
        std::io::stdout().flush()?;
    }

    loop {
        tokio::select! {
            biased;
            _ = &mut ctrl_c => {
                if interactive_tty {
                    println!();
                }
                break;
            }
            _ = ticker.tick() => {
                tokio::select! {
                    biased;
                    _ = &mut ctrl_c => {
                        if interactive_tty {
                            println!();
                        }
                        break;
                    }
                    res = run_quota_watch_tick(cli, args, &config, &engine, filter, interval_secs, interactive_tty) => {
                        res?;
                    }
                }
            }
        }
    }

    Ok(())
}

async fn handle_quota_prompt_command(
    cli: &Cli,
    args: &QuotaArgs,
    prompt_args: &QuotaPromptArgs,
) -> Result<()> {
    use ccstat::quota::{
        load_prompt_template, prompt_template_path, render_kickoff_prompt, reset_prompt_template,
        save_prompt_template,
    };

    let path = prompt_template_path(args.config.as_deref());
    match &prompt_args.action {
        None => {
            let config = QuotaConfig::load(args.config.as_deref())?;
            let engine = QuotaEngine::with_default_providers(config.clone());
            let snapshot = engine
                .collect(args.provider.into_kind(), args.no_cache)
                .await?;
            let template = load_prompt_template(&path)?;
            let prompt = render_kickoff_prompt(&template.template, &snapshot, chrono::Utc::now());
            if cli.json {
                let out = serde_json::json!({
                    "prompt": prompt,
                    "template_path": template.path,
                    "custom": template.custom,
                    "generated_at": snapshot.generated_at,
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("{prompt}");
            }
        }
        Some(PromptAction::Show) => {
            let template = load_prompt_template(&path)?;
            if cli.json {
                let out = serde_json::json!({
                    "template_path": template.path,
                    "custom": template.custom,
                    "template": template.template,
                    "default_template": ccstat::quota::DEFAULT_PROMPT_TEMPLATE,
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                print!("{}", template.template);
            }
        }
        Some(PromptAction::Path) => println!("{}", path.display()),
        Some(PromptAction::Set { text, file }) => {
            let body = match (text, file) {
                (Some(text), _) => text.clone(),
                (None, Some(file)) if file.as_os_str() != "-" => std::fs::read_to_string(file)?,
                _ => {
                    if is_terminal::is_terminal(std::io::stdin()) {
                        return Err(CcstatError::InvalidArgument(
                            "pass --text, a file, or pipe the template on stdin".to_string(),
                        ));
                    }
                    let mut buf = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)?;
                    buf
                }
            };
            save_prompt_template(&path, &body)?;
            eprintln!("Saved tokenmaxx prompt template to {}", path.display());
        }
        Some(PromptAction::Reset) => {
            if reset_prompt_template(&path)? {
                eprintln!(
                    "Removed {}; the default prompt applies again",
                    path.display()
                );
            } else {
                eprintln!("No custom prompt template; the default already applies");
            }
        }
        Some(PromptAction::Edit) => {
            let template = load_prompt_template(&path)?;
            if !template.custom {
                save_prompt_template(&path, &template.template)?;
            }
            open_in_editor(&path)?;
            // An emptied file falls back to the default; say so instead of failing.
            if !load_prompt_template(&path)?.custom {
                eprintln!("The template is empty; the default prompt applies");
            }
        }
    }
    Ok(())
}

/// Open `path` in `$VISUAL`/`$EDITOR` (default `vi`, or `notepad` on Windows) and wait.
fn open_in_editor(path: &std::path::Path) -> Result<()> {
    let editor = ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "notepad".to_string()
            } else {
                "vi".to_string()
            }
        });

    // Run through the shell so editors configured with flags (`code --wait`) work.
    let status = if cfg!(windows) {
        std::process::Command::new("cmd")
            .arg("/C")
            .arg(&editor)
            .arg(path)
            .status()?
    } else {
        std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("{editor} \"$1\""))
            .arg("sh")
            .arg(path)
            .status()?
    };
    if !status.success() {
        return Err(CcstatError::InvalidArgument(format!(
            "editor `{editor}` exited with {status}"
        )));
    }
    Ok(())
}

async fn collect_quota_snapshot_for_args(
    config: &QuotaConfig,
    engine: &QuotaEngine,
    args: &QuotaArgs,
    filter: Option<ccstat::quota::QuotaProviderKind>,
) -> Result<QuotaSnapshot> {
    if args.alerts_only && !args.no_cooldown {
        return engine
            .collect_alerts(filter, args.no_cache, !args.no_webhook)
            .await;
    }

    let mut snapshot = engine.collect(filter, args.no_cache).await?;
    if args.alerts_only
        && !args.no_webhook
        && !snapshot.alerts.is_empty()
        && let Err(err) =
            dispatch_alert_webhook(&config.alerts, &snapshot.alerts, snapshot.generated_at).await
    {
        snapshot.provider_errors.push(err);
    }
    Ok(snapshot)
}

async fn run_quota_watch_tick(
    cli: &Cli,
    args: &QuotaArgs,
    config: &QuotaConfig,
    engine: &QuotaEngine,
    filter: Option<ccstat::quota::QuotaProviderKind>,
    interval_secs: u64,
    interactive_tty: bool,
) -> Result<()> {
    if args.alerts_only {
        let snapshot = collect_quota_snapshot_for_args(config, engine, args, filter).await?;
        if !snapshot.alerts.is_empty() || !snapshot.provider_errors.is_empty() {
            render_quota_output(cli, args, &snapshot);
        }
        return Ok(());
    }

    let mut snapshot = engine.collect(filter, args.no_cache).await?;
    if !args.no_webhook
        && let Ok((_, Some(err))) = engine
            .dispatch_new_alerts_for_snapshot(&snapshot, true, snapshot.generated_at)
            .await
    {
        snapshot.provider_errors.push(err);
    }

    if interactive_tty {
        let frame = format_quota_watch_frame(&snapshot, interval_secs, None);
        let mut stdout = std::io::stdout().lock();
        write!(stdout, "\x1b[H{frame}\n\x1b[J")?;
        stdout.flush()?;
    } else if cli.json || args.statusline {
        render_quota_output(cli, args, &snapshot);
    } else {
        println!(
            "{}",
            format_quota_watch_frame(&snapshot, interval_secs, None)
        );
    }

    Ok(())
}

fn render_quota_output(cli: &Cli, args: &QuotaArgs, snapshot: &QuotaSnapshot) {
    if args.alerts_only {
        if cli.json {
            println!("{}", format_quota_alerts_json(snapshot));
        } else if args.statusline {
            let line = format_quota_alerts_statusline(snapshot);
            if !line.is_empty() {
                println!("{line}");
            }
        } else {
            println!("{}", format_quota_alerts_text(snapshot));
        }
    } else if cli.json {
        println!("{}", format_quota_json(snapshot));
    } else if args.statusline {
        println!("{}", format_quota_statusline(snapshot));
    } else {
        println!("{}", format_quota_table(snapshot, None));
    }
}

/// Route a report to the appropriate provider-specific handler
async fn dispatch_provider_report(cli: &Cli, provider: Provider, report: &Report) -> Result<()> {
    match provider {
        Provider::Claude => dispatch_claude_report(cli, report).await,
        Provider::Codex => {
            dispatch_provider_with_loader::<ccstat_provider_codex::DataLoader>(cli, report, "codex")
                .await
        }
        Provider::Opencode => {
            dispatch_provider_with_loader::<ccstat_provider_opencode::DataLoader>(
                cli, report, "opencode",
            )
            .await
        }
        Provider::Amp => {
            dispatch_provider_with_loader::<ccstat_provider_amp::DataLoader>(cli, report, "amp")
                .await
        }
        Provider::Pi => {
            dispatch_provider_with_loader::<ccstat_provider_pi::DataLoader>(cli, report, "pi").await
        }
        Provider::Omp => {
            dispatch_provider_with_loader::<ccstat_provider_pi::OmpDataLoader>(cli, report, "omp")
                .await
        }
        #[cfg(feature = "hermes")]
        Provider::Hermes => {
            dispatch_provider_with_loader::<ccstat_provider_hermes::DataLoader>(
                cli, report, "hermes",
            )
            .await
        }
        #[cfg(not(feature = "hermes"))]
        Provider::Hermes => Err(CcstatError::Config(
            "This ccstat was built without Hermes support. Rebuild it with `--features hermes` \
             (e.g. `cargo install --path . --locked --features hermes`); that needs a C compiler."
                .into(),
        )),
        Provider::All => dispatch_all_report(cli, report).await,
    }
}

async fn dispatch_claude_report(cli: &Cli, report: &Report) -> Result<()> {
    match report {
        Report::Daily(args) => handle_daily_command(cli, args.instances, args.detailed).await,
        Report::Monthly => handle_monthly_command(cli).await,
        Report::Weekly(args) => handle_weekly_command(cli, args).await,
        Report::Yearly => handle_yearly_command(cli).await,
        Report::AllTime => handle_all_time_command(cli).await,
        Report::Session(_) => handle_session_command(cli).await,
        Report::Blocks(args) => handle_blocks_command(cli, args).await,
        Report::Statusline(args) => {
            ccstat::statusline::run(
                args.monthly_fee,
                args.no_color,
                args.show_date,
                args.show_git,
            )
            .await
        }
    }
}

/// Generic dispatch for non-Claude providers.
///
/// Creates the provider's data loader, feeds entries into the shared
/// aggregation pipeline, and formats output. Watch mode is not supported
/// for non-Claude providers.
async fn dispatch_provider_with_loader<T: ProviderDataLoader>(
    cli: &Cli,
    report: &Report,
    provider_name: &str,
) -> Result<()> {
    info!("Running {} provider report", provider_name);

    let sp = show_progress(cli);
    let data_loader = T::new().await?;
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator =
        create_aggregator_with_timezone(cost_calculator, sp, cli.timezone.as_deref(), cli.utc)?;
    let filter = build_usage_filter(cli, &aggregator)?;

    let entries = data_loader.load_entries();
    let filtered_entries = filter.filter_stream(entries).await;

    match report {
        Report::Daily(args) => {
            if args.instances {
                let instance_data = aggregator
                    .aggregate_daily_by_instance(filtered_entries, cli.mode)
                    .await?;
                let totals = Totals::from_daily_instances(&instance_data);
                let formatter = get_formatter(cli.json, cli.full_model_names);
                println!(
                    "{}",
                    formatter.format_daily_by_instance(&instance_data, &totals)
                );
            } else {
                let daily_data = aggregator
                    .aggregate_daily_detailed(filtered_entries, cli.mode, args.detailed)
                    .await?;
                let totals = Totals::from_daily(&daily_data);
                let formatter = get_formatter(cli.json, cli.full_model_names);
                println!("{}", formatter.format_daily(&daily_data, &totals));
            }
        }
        Report::Monthly => {
            let daily_data = aggregator
                .aggregate_daily(filtered_entries, cli.mode)
                .await?;
            let mut monthly_data = Aggregator::aggregate_monthly(&daily_data);
            let mut month_filter = MonthFilter::new();
            if let Some(since_str) = &cli.since {
                let since_date = parse_date_filter(since_str)?;
                month_filter = month_filter.with_since(since_date.year(), since_date.month());
            }
            if let Some(until_str) = &cli.until {
                let until_date = parse_date_filter(until_str)?;
                month_filter = month_filter.with_until(until_date.year(), until_date.month());
            }
            filter_monthly_data(&mut monthly_data, &month_filter);
            let totals = Totals::from_monthly(&monthly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_monthly(&monthly_data, &totals));
        }
        Report::Weekly(args) => {
            let start_of_week = parse_weekday(&args.start_of_week)?;
            let daily_data = aggregator
                .aggregate_daily(filtered_entries, cli.mode)
                .await?;
            let weekly_data = Aggregator::aggregate_weekly(&daily_data, start_of_week);
            let totals = Totals::from_weekly(&weekly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_weekly(&weekly_data, &totals));
        }
        Report::Yearly => {
            let daily_data = aggregator
                .aggregate_daily(filtered_entries, cli.mode)
                .await?;
            let monthly_data = Aggregator::aggregate_monthly(&daily_data);
            let yearly_data = Aggregator::aggregate_yearly(&monthly_data);
            let totals = Totals::from_yearly(&yearly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_yearly(&yearly_data, &totals));
        }
        Report::AllTime => {
            let daily_data = aggregator
                .aggregate_daily(filtered_entries, cli.mode)
                .await?;
            let all_time = Aggregator::aggregate_all_time(&daily_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_all_time(&all_time));
        }
        Report::Session(_) => {
            let session_data = aggregator
                .aggregate_sessions(filtered_entries, cli.mode)
                .await?;
            let totals = Totals::from_sessions(&session_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!(
                "{}",
                formatter.format_sessions(&session_data, &totals, &aggregator.timezone_config().tz)
            );
        }
        _ => {
            return Err(CcstatError::Config(format!(
                "Report type not supported for {} provider",
                provider_name
            )));
        }
    }

    Ok(())
}

/// Dispatch a report across all providers, merging results.
///
/// Loads data from every provider sequentially, collects all `DailyUsage`
/// into a single dataset, and produces a unified report with per-model
/// cost breakdown across every agent harness.
async fn dispatch_all_report(cli: &Cli, report: &Report) -> Result<()> {
    info!("Running all-providers report");

    let tz_config = TimezoneConfig::from_cli(cli.timezone.as_deref(), cli.utc)?;
    let mut all_daily: Vec<ccstat::aggregation::DailyUsage> = Vec::new();
    let mut all_sessions: Vec<ccstat::aggregation::SessionUsage> = Vec::new();

    // Collect a helper closure that loads one provider and extends the requested target
    macro_rules! collect_provider {
        ($result_expr:expr, $name:expr, $target:expr) => {
            match $result_expr {
                Ok(data) => $target.extend(data),
                Err(e) => {
                    warn!("Skipping {} provider: {}", $name, e);
                }
            }
        };
    }

    // --- Claude ---
    {
        let sp = false;
        let data_loader = init_data_loader(sp, cli.intern, cli.arena).await?;
        let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
        let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
        let aggregator =
            create_aggregator_with_timezone(cost_calculator, sp, cli.timezone.as_deref(), cli.utc)?;
        let filter = build_usage_filter(cli, &aggregator)?;
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let filtered = filter.filter_stream(entries).await;

        if matches!(report, Report::Session(_)) {
            let sessions = aggregator.aggregate_sessions(filtered, cli.mode).await;
            collect_provider!(sessions, "claude", &mut all_sessions);
        } else {
            let daily = aggregator.aggregate_daily(filtered, cli.mode).await;
            collect_provider!(daily, "claude", &mut all_daily);
        }
    }

    // --- Generic providers ---
    macro_rules! load_generic {
        ($loader_ty:ty, $name:expr) => {
            load_generic!(@loaded <$loader_ty>::new().await, $name)
        };
        (@loaded $loader:expr, $name:expr) => {
            load_generic!(@hooked $loader, $name, |_loader, _filter| {}, {})
        };
        // `$prepare` runs with the loader and the report filter before loading;
        // `$on_ok` runs only when the provider's report succeeded.
        (@hooked $loader:expr, $name:expr, |$l:ident, $f:ident| $prepare:block, $on_ok:block) => {{
            let sp = false;
            match $loader {
                Ok(mut loader) => {
                    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
                    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
                    let aggregator = create_aggregator_with_timezone(
                        cost_calculator,
                        sp,
                        cli.timezone.as_deref(),
                        cli.utc,
                    )?;
                    let filter = build_usage_filter(cli, &aggregator)?;
                    {
                        let $l = &mut loader;
                        let $f = &filter;
                        $prepare
                    }
                    let entries = loader.load_entries();
                    let filtered = filter.filter_stream(entries).await;

                    let ok = if matches!(report, Report::Session(_)) {
                        let sessions = aggregator.aggregate_sessions(filtered, cli.mode).await;
                        let ok = sessions.is_ok();
                        collect_provider!(sessions, $name, &mut all_sessions);
                        ok
                    } else {
                        let daily = aggregator.aggregate_daily(filtered, cli.mode).await;
                        let ok = daily.is_ok();
                        collect_provider!(daily, $name, &mut all_daily);
                        ok
                    };
                    if ok $on_ok
                }
                Err(e) => {
                    warn!("Skipping {} provider: {}", $name, e);
                }
            }
        }};
    }

    load_generic!(ccstat_provider_codex::DataLoader, "codex");
    load_generic!(ccstat_provider_opencode::DataLoader, "opencode");
    load_generic!(ccstat_provider_amp::DataLoader, "amp");
    // Pi and OMP roots can overlap (a symlinked or nested agent directory);
    // resolve that so no model call is counted twice.
    match (
        ccstat_provider_pi::DataLoader::new().await,
        ccstat_provider_pi::OmpDataLoader::new().await,
    ) {
        (Ok(pi), Ok(omp)) => {
            let resolved = ccstat_provider_pi::resolve_overlap(pi, omp);
            if let Some(note) = resolved.note {
                warn!("{note}");
            }
            // Pi stages what its report counts (after the report filter); OMP
            // skips it only if Pi's report succeeded.
            load_generic!(@hooked Ok::<_, CcstatError>(resolved.pi), "pi",
            |pi_loader, report_filter| {
                pi_loader.stage_copies_matching(report_filter.clone());
            },
            {
                resolved.copies.commit();
            });
            load_generic!(@loaded Ok::<_, CcstatError>(resolved.omp), "omp");
        }
        (pi, omp) => {
            load_generic!(@loaded pi, "pi");
            load_generic!(@loaded omp, "omp");
        }
    }

    // Hermes is optional: skip it entirely (no warning, no pricing setup) unless
    // support is compiled in and a Hermes database exists.
    #[cfg(feature = "hermes")]
    if ccstat_provider_hermes::has_data() {
        load_generic!(ccstat_provider_hermes::DataLoader, "hermes");
    }

    // Sort deterministically for stable output
    all_daily.sort_by_key(|d| *d.date.inner());
    all_sessions.sort_by_key(|s| s.start_time);

    match report {
        Report::Daily(_) => {
            let totals = Totals::from_daily(&all_daily);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_daily(&all_daily, &totals));
        }
        Report::Monthly => {
            let mut monthly_data = Aggregator::aggregate_monthly(&all_daily);
            let mut month_filter = MonthFilter::new();
            if let Some(since_str) = &cli.since {
                let since_date = parse_date_filter(since_str)?;
                month_filter = month_filter.with_since(since_date.year(), since_date.month());
            }
            if let Some(until_str) = &cli.until {
                let until_date = parse_date_filter(until_str)?;
                month_filter = month_filter.with_until(until_date.year(), until_date.month());
            }
            filter_monthly_data(&mut monthly_data, &month_filter);
            let totals = Totals::from_monthly(&monthly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_monthly(&monthly_data, &totals));
        }
        Report::Session(_) => {
            let totals = Totals::from_sessions(&all_sessions);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!(
                "{}",
                formatter.format_sessions(&all_sessions, &totals, &tz_config.tz)
            );
        }
        Report::Weekly(args) => {
            let start_of_week = parse_weekday(&args.start_of_week)?;
            let weekly_data = Aggregator::aggregate_weekly(&all_daily, start_of_week);
            let totals = Totals::from_weekly(&weekly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_weekly(&weekly_data, &totals));
        }
        Report::Yearly => {
            let monthly_data = Aggregator::aggregate_monthly(&all_daily);
            let yearly_data = Aggregator::aggregate_yearly(&monthly_data);
            let totals = Totals::from_yearly(&yearly_data);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_yearly(&yearly_data, &totals));
        }
        Report::AllTime => {
            let all_time = Aggregator::aggregate_all_time(&all_daily);
            let formatter = get_formatter(cli.json, cli.full_model_names);
            println!("{}", formatter.format_all_time(&all_time));
        }
        _ => {
            return Err(CcstatError::Config(
                "This report type is not supported for the 'all' provider".into(),
            ));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Command handlers
// ---------------------------------------------------------------------------

async fn handle_daily_command(cli: &Cli, instances: bool, detailed: bool) -> Result<()> {
    info!("Running daily usage report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);
    let filter = build_usage_filter(cli, &aggregator)?;

    if cli.watch {
        info!("Starting live monitoring mode");
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            None,
            cli.mode,
            cli.json,
            CommandType::Daily {
                instances,
                detailed,
            },
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else if instances {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let filtered_entries = filter.filter_stream(entries).await;
        let instance_data = aggregator
            .aggregate_daily_by_instance(filtered_entries, cli.mode)
            .await?;
        let totals = Totals::from_daily_instances(&instance_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!(
            "{}",
            formatter.format_daily_by_instance(&instance_data, &totals)
        );
        Ok(())
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let filtered_entries = filter.filter_stream(entries).await;
        let daily_data = aggregator
            .aggregate_daily_detailed(filtered_entries, cli.mode, detailed)
            .await?;
        let totals = Totals::from_daily(&daily_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!("{}", formatter.format_daily(&daily_data, &totals));
        Ok(())
    }
}

async fn handle_monthly_command(cli: &Cli) -> Result<()> {
    info!("Running monthly usage report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);

    let mut month_filter = MonthFilter::new();
    if let Some(since_str) = &cli.since {
        let since_date = parse_date_filter(since_str)?;
        month_filter = month_filter.with_since(since_date.year(), since_date.month());
    }
    if let Some(until_str) = &cli.until {
        let until_date = parse_date_filter(until_str)?;
        month_filter = month_filter.with_until(until_date.year(), until_date.month());
    }

    if cli.watch {
        info!("Starting live monitoring mode");
        let filter = UsageFilter::new();
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            Some(month_filter),
            cli.mode,
            cli.json,
            CommandType::Monthly,
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let daily_data = aggregator.aggregate_daily(entries, cli.mode).await?;
        let mut monthly_data = Aggregator::aggregate_monthly(&daily_data);
        filter_monthly_data(&mut monthly_data, &month_filter);
        let totals = Totals::from_monthly(&monthly_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!("{}", formatter.format_monthly(&monthly_data, &totals));
        Ok(())
    }
}

async fn handle_weekly_command(cli: &Cli, args: &WeeklyArgs) -> Result<()> {
    info!("Running weekly usage report");

    let start_of_week = parse_weekday(&args.start_of_week)?;

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);

    let mut month_filter = MonthFilter::new();
    if let Some(since_str) = &cli.since {
        let since_date = parse_date_filter(since_str)?;
        month_filter = month_filter.with_since(since_date.year(), since_date.month());
    }
    if let Some(until_str) = &cli.until {
        let until_date = parse_date_filter(until_str)?;
        month_filter = month_filter.with_until(until_date.year(), until_date.month());
    }

    if cli.watch {
        info!("Starting live monitoring mode");
        let filter = UsageFilter::new();
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            Some(month_filter),
            cli.mode,
            cli.json,
            CommandType::Weekly { start_of_week },
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let daily_data = aggregator.aggregate_daily(entries, cli.mode).await?;
        let mut weekly_data = Aggregator::aggregate_weekly(&daily_data, start_of_week);

        // Apply month filter to weekly data (filter by week start date)
        weekly_data.retain(|w| {
            if let Ok(date) = parse_date_filter(&w.week) {
                month_filter.matches_date(&date)
            } else {
                false
            }
        });

        let totals = Totals::from_weekly(&weekly_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!("{}", formatter.format_weekly(&weekly_data, &totals));
        Ok(())
    }
}

async fn handle_yearly_command(cli: &Cli) -> Result<()> {
    info!("Running yearly usage report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);

    let mut month_filter = MonthFilter::new();
    if let Some(since_str) = &cli.since {
        let since_date = parse_date_filter(since_str)?;
        month_filter = month_filter.with_since(since_date.year(), since_date.month());
    }
    if let Some(until_str) = &cli.until {
        let until_date = parse_date_filter(until_str)?;
        month_filter = month_filter.with_until(until_date.year(), until_date.month());
    }

    if cli.watch {
        info!("Starting live monitoring mode");
        let filter = UsageFilter::new();
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            Some(month_filter),
            cli.mode,
            cli.json,
            CommandType::Yearly,
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let daily_data = aggregator.aggregate_daily(entries, cli.mode).await?;
        let mut monthly_data = Aggregator::aggregate_monthly(&daily_data);
        filter_monthly_data(&mut monthly_data, &month_filter);
        let yearly_data = Aggregator::aggregate_yearly(&monthly_data);
        let totals = Totals::from_yearly(&yearly_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!("{}", formatter.format_yearly(&yearly_data, &totals));
        Ok(())
    }
}

async fn handle_all_time_command(cli: &Cli) -> Result<()> {
    info!("Running all-time usage report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);

    if cli.watch {
        info!("Starting live monitoring mode");
        let filter = UsageFilter::new();
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            None,
            cli.mode,
            cli.json,
            CommandType::AllTime,
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let daily_data = aggregator.aggregate_daily(entries, cli.mode).await?;
        let all_time = Aggregator::aggregate_all_time(&daily_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!("{}", formatter.format_all_time(&all_time));
        Ok(())
    }
}

async fn handle_session_command(cli: &Cli) -> Result<()> {
    info!("Running session usage report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);
    let filter = build_usage_filter(cli, &aggregator)?;

    if cli.watch {
        info!("Starting live monitoring mode");
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator.clone(),
            filter,
            None,
            cli.mode,
            cli.json,
            CommandType::Session,
            cli.interval,
            cli.full_model_names,
        );
        monitor.run().await
    } else {
        let entries = Box::pin(data_loader.load_usage_entries_parallel());
        let filtered_entries = filter.filter_stream(entries).await;
        let session_data = aggregator
            .aggregate_sessions(filtered_entries, cli.mode)
            .await?;
        let totals = Totals::from_sessions(&session_data);
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!(
            "{}",
            formatter.format_sessions(&session_data, &totals, &aggregator.timezone_config().tz)
        );
        Ok(())
    }
}

async fn handle_blocks_command(cli: &Cli, args: &BlocksArgs) -> Result<()> {
    info!("Running billing blocks report");

    let sp = show_progress(cli);
    let data_loader = Arc::new(init_data_loader(sp, cli.intern, cli.arena).await?);
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Arc::new(create_aggregator_with_timezone(
        cost_calculator,
        sp,
        cli.timezone.as_deref(),
        cli.utc,
    )?);
    let filter = build_usage_filter(cli, &aggregator)?;

    if cli.watch {
        info!("Starting live monitoring mode");
        let monitor = LiveMonitor::new(
            data_loader,
            aggregator,
            filter,
            None,
            cli.mode,
            cli.json,
            CommandType::Blocks {
                active: args.active,
                recent: args.recent,
                token_limit: args.token_limit.clone(),
                session_duration: args.session_duration,
            },
            cli.interval,
            cli.full_model_names,
        )
        .with_max_cost(args.max_cost);
        monitor.run().await
    } else {
        let since_date = filter.since_date;
        let until_date = filter.until_date;
        let params = BillingBlockParams {
            data_loader: &data_loader,
            aggregator: &aggregator,
            cost_mode: cli.mode,
            session_duration_hours: args.session_duration,
            project: cli.project.as_deref(),
            since_date,
            until_date,
            active: args.active,
            recent: args.recent,
            token_limit: args.token_limit.as_deref(),
            approx_max_tokens: APPROX_MAX_TOKENS_PER_BLOCK,
        };
        let blocks = create_and_filter_billing_blocks(params).await?;
        let formatter = get_formatter(cli.json, cli.full_model_names);
        println!(
            "{}",
            formatter.format_blocks(&blocks, &aggregator.timezone_config().tz)
        );
        Ok(())
    }
}
