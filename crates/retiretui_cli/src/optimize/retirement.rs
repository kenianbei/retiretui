use std::path::{Path, PathBuf};

use anyhow::bail;
use clap::Args;
use retiretui_client::environment::{load_history, load_tables};
use retiretui_client::replies::RetirementReply;
use retiretui_client::searches::retirement::{DEFAULT_TARGET, Found, first_earner, search};
use retiretui_client::searches::run_refusal;
use retiretui_client::store::DiskStore;
use retiretui_client::table::{rate, summary_table};
use retiretui_engine::market::Progress;
use retiretui_engine::optimize::apply_retirement;
use retiretui_engine::plan::{Plan, overlay_of};

use crate::project::OutputFormat;

/// Arguments of `optimize retirement`.
#[derive(Args, Debug)]
pub struct RetirementArgs {
    /// Path to the plan or scenario TOML file.
    pub plan: PathBuf,
    /// Id of the person whose retirement age is searched; absent takes the
    /// first person with a salary.
    #[arg(long)]
    pub person: Option<String>,
    /// The share of random markets an age must last in, as a fraction.
    #[arg(long, default_value_t = DEFAULT_TARGET)]
    pub success: f64,
    /// Write the earliest age lasting in that share as a scenario overlay
    /// file.
    #[arg(long)]
    pub write: Option<PathBuf>,
    /// Show future (nominal) dollars instead of today's dollars.
    #[arg(long)]
    pub nominal: bool,
    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
    pub format: OutputFormat,
    /// A historical record of the embedded one's shape to run in its place.
    #[arg(long)]
    pub history: Option<PathBuf>,
    /// Extra directory of tax parameter TOML files (repeatable).
    #[arg(long)]
    pub tax_dir: Vec<PathBuf>,
}

pub fn run(args: &RetirementArgs) -> anyhow::Result<()> {
    let tables = load_tables(&args.tax_dir)?;
    let plan = crate::load_validated_plan(&args.plan, &tables)?;
    let history = load_history(args.history.as_deref())?;
    let person = args.person.clone().unwrap_or_else(|| first_earner(&plan));
    let asked = (person.as_str(), args.success);
    let found = search(&plan, &tables, &history, asked, &Progress::default())
        .map_err(|error| anyhow::Error::msg(run_refusal(error)))?;
    let deflated = !args.nominal;
    match args.format {
        OutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&RetirementReply::new(&found, deflated))?
        ),
        OutputFormat::Table => print!("{}", retirement_text(&plan, &found, deflated)),
    }
    if let Some(out) = &args.write {
        write_earliest(out, &args.plan, &plan, &found)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

/// The plan and each age a row, under the earliest ages in a line.
fn retirement_text(plan: &Plan, found: &Found, deflated: bool) -> String {
    let lasts = |is_lasting: bool, first_short: Option<i16>| match first_short {
        Some(year) if !is_lasting => format!("short from {year}"),
        _ if !is_lasting => "too little left".to_owned(),
        _ => "yes".to_owned(),
    };
    let baseline_summary = found.baseline.summary(deflated);
    let own_age = found.search.current;
    let baseline = vec![
        own_age.map_or_else(|| "plan".to_owned(), |age| format!("plan ({age})")),
        lasts(found.is_lasting, baseline_summary.first_unfunded_year),
        rate(found.success),
    ];
    let mut rows = vec![(baseline, baseline_summary)];
    rows.extend(found.search.ages.iter().map(|tried| {
        let summary = tried.projection.summary(deflated);
        let cells = vec![
            tried.age.to_string(),
            lasts(tried.is_lasting, summary.first_unfunded_year),
            rate(tried.success_rate),
        ];
        (cells, summary)
    }));
    let table = summary_table(&["retire at", "lasts", "success"], &[0], rows);
    let note = found
        .note(plan)
        .map_or_else(String::new, |note| format!("{note}\n"));
    format!("{}\n{note}\n{table}", found.headline())
}

fn write_earliest(out: &Path, plan_path: &Path, plan: &Plan, found: &Found) -> anyhow::Result<()> {
    let Some(earliest) = found.earliest_at_target() else {
        bail!(
            "no age lasts in {} of markets, so nothing was written",
            rate(found.target)
        );
    };
    let base = retiretui_client::files::overlay_base(&DiskStore, out, plan_path)?;
    let search = &found.search;
    let overlay = overlay_of(&base, plan, |plan| {
        apply_retirement(plan, &search.event, &search.owner, earliest.age);
    })?;
    retiretui_client::files::write_atomic(out, &overlay)?;
    Ok(())
}
