use std::path::{Path, PathBuf};

use clap::Args;
use retiretui_client::ladder::LadderConstraints;
use retiretui_client::replies::{LadderReply, SweepReply};
use retiretui_client::searches::run_refusal;
use retiretui_client::store::DiskStore;
use retiretui_engine::market::Progress;
use retiretui_engine::optimize::LadderStep;
use retiretui_engine::optimize::{
    BracketSweep, OptimizeOptions, OptimizedLadder, apply_ladder, optimize_conversions,
    sweep_brackets,
};
use retiretui_engine::params::TaxTables;
use retiretui_engine::plan::{Plan, overlay_of};
use retiretui_engine::project::Projection;

use crate::project::OutputFormat;
use retiretui_client::table::{align, display_dollars, summary_table};

/// Arguments of the `optimize` subcommand.
#[derive(Args, Debug)]
pub struct OptimizeArgs {
    /// Path to the plan or scenario TOML file.
    pub plan: PathBuf,
    /// Deferred source account id, drained in the given order (repeatable);
    /// absent means every deferred account of the destination's owner.
    #[arg(long)]
    pub from: Vec<String>,
    /// Roth destination account id; every source must share its owner.
    #[arg(long)]
    pub to: String,
    /// Bracket to fill, as a percent (e.g. 22); absent sweeps every
    /// fillable bracket and prints the comparison.
    #[arg(long)]
    pub bracket: Option<f64>,
    #[command(flatten)]
    pub constraints: LadderConstraints,
    /// Write the ladder as a scenario overlay file (requires --bracket).
    #[arg(long, requires = "bracket")]
    pub write: Option<PathBuf>,
    /// Show future (nominal) dollars instead of today's dollars.
    #[arg(long)]
    pub nominal: bool,
    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
    pub format: OutputFormat,
    /// Extra directory of tax parameter TOML files (repeatable).
    #[arg(long)]
    pub tax_dir: Vec<PathBuf>,
}

pub fn run(args: &OptimizeArgs) -> anyhow::Result<()> {
    let tables = retiretui_client::environment::load_tables(&args.tax_dir)?;
    let plan = crate::load_validated_plan(&args.plan, &tables)?;
    match args.bracket {
        Some(percent) => run_single(&plan, &tables, percent / 100.0, args),
        None => run_sweep(&plan, &tables, args),
    }
}

fn run_sweep(plan: &Plan, tables: &TaxTables, args: &OptimizeArgs) -> anyhow::Result<()> {
    let sweep = sweep_brackets(
        plan,
        tables,
        &args.constraints.options(&args.from, &args.to),
        &Progress::default(),
    )
    .map_err(|error| anyhow::Error::msg(run_refusal(error)))?;
    let deflated = !args.nominal;
    match args.format {
        OutputFormat::Json => {
            let reply = SweepReply::new(&sweep, deflated);
            println!("{}", serde_json::to_string_pretty(&reply)?);
        }
        OutputFormat::Table => print!("{}", sweep_table(&sweep, deflated)),
    }
    Ok(())
}

fn sweep_table(sweep: &BracketSweep, deflated: bool) -> String {
    let mut rows = vec![(
        vec!["baseline".to_owned(), "0".to_owned()],
        sweep.baseline.summary(deflated),
    )];
    rows.extend(sweep.brackets.iter().map(|bracket| {
        let cells = vec![
            format!("{:.0}%", bracket.rate * 100.0),
            bracket.converted(deflated).to_string(),
        ];
        (cells, bracket.optimized.summary(deflated))
    }));
    summary_table(&["bracket", "converted"], &[0], rows)
}

fn run_single(
    plan: &Plan,
    tables: &TaxTables,
    rate: f64,
    args: &OptimizeArgs,
) -> anyhow::Result<()> {
    let options = args.constraints.options(&args.from, &args.to);
    let ladder = optimize_conversions(plan, tables, &options, rate)
        .map_err(|issues| anyhow::Error::msg(retiretui_client::issues::issue_listing(&issues)))?;
    let deflated = !args.nominal;
    match args.format {
        OutputFormat::Json => {
            let reply = LadderReply::new(&ladder, deflated);
            println!("{}", serde_json::to_string_pretty(&reply)?);
        }
        OutputFormat::Table => {
            print!(
                "{}",
                ladder_table(&ladder.ladder.steps, &ladder.ladder.optimized, args.nominal)
            );
            println!();
            print!("{}", comparison_table(&ladder, deflated));
        }
    }
    if let Some(out) = &args.write {
        write_overlay(out, &args.plan, plan, &options, &ladder)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

/// Each step beside the taxable income it leaves that year with.
fn ladder_table(steps: &[LadderStep], optimized: &Projection, nominal: bool) -> String {
    let header: Vec<String> = ["year", "source", "amount", "taxable"]
        .map(str::to_owned)
        .into();
    let rows: Vec<Vec<String>> = steps
        .iter()
        .map(|step| {
            let row = optimized.row(step.year);
            let deflator = row.map_or(1.0, |row| row.deflator);
            let taxable = row.map_or(0, |row| row.taxes.ordinary_taxable);
            vec![
                step.year.to_string(),
                step.source.clone(),
                display_dollars(step.amount, deflator, nominal),
                display_dollars(taxable, deflator, nominal),
            ]
        })
        .collect();
    align(&header, &rows, &[1])
}

fn comparison_table(ladder: &OptimizedLadder, deflated: bool) -> String {
    let baseline = vec!["baseline".to_owned(), "0".to_owned()];
    let optimized = vec![
        "optimized".to_owned(),
        ladder.ladder.converted(deflated).to_string(),
    ];
    summary_table(
        &["plan", "converted"],
        &[0],
        vec![
            (baseline, ladder.baseline.summary(deflated)),
            (optimized, ladder.ladder.optimized.summary(deflated)),
        ],
    )
}

fn write_overlay(
    out: &Path,
    plan_path: &Path,
    plan: &Plan,
    options: &OptimizeOptions,
    ladder: &OptimizedLadder,
) -> anyhow::Result<()> {
    let base = retiretui_client::files::overlay_base(&DiskStore, out, plan_path)?;
    let overlay = overlay_of(&base, plan, |plan| {
        apply_ladder(plan, options, &ladder.ladder.steps);
    })?;
    retiretui_client::files::write_atomic(out, &overlay)?;
    Ok(())
}
