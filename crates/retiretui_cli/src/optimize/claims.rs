use std::path::{Path, PathBuf};

use clap::Args;
use retiretui_client::replies::ClaimsReply;
use retiretui_client::searches::run_refusal;
use retiretui_client::store::DiskStore;
use retiretui_engine::market::Progress;
use retiretui_engine::optimize::{ClaimSearch, apply_claims, optimize_claims};
use retiretui_engine::plan::{Plan, overlay_of};

use crate::project::OutputFormat;
use retiretui_client::table::summary_table;

/// Arguments of `optimize claims`.
#[derive(Args, Debug)]
pub struct ClaimArgs {
    /// Path to the plan or scenario TOML file.
    pub plan: PathBuf,
    /// Id of a social-security income to search (repeatable); absent
    /// searches every income whose benefit is computed, and makes one up
    /// for each person with an earnings record and none.
    #[arg(long)]
    pub income: Vec<String>,
    /// Write the best-ranked claims as a scenario overlay file.
    #[arg(long)]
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

pub fn run(args: &ClaimArgs) -> anyhow::Result<()> {
    let tables = retiretui_client::environment::load_tables(&args.tax_dir)?;
    let plan = crate::load_validated_plan(&args.plan, &tables)?;
    let search = optimize_claims(&plan, &tables, &args.income, &[], &Progress::default())
        .map_err(|error| anyhow::Error::msg(run_refusal(error)))?;
    let deflated = !args.nominal;
    match args.format {
        OutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&ClaimsReply::new(&search, deflated))?
        ),
        OutputFormat::Table => print!("{}", claims_table(&search, deflated)),
    }
    if let Some(out) = &args.write {
        write_best(out, &args.plan, &plan, &search)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

/// The headings `rank` and each searched income, then the baseline with
/// `-` for each and a row per candidate with its rank and claim ages,
/// ahead of the summary figures.
fn claims_table(search: &ClaimSearch, deflated: bool) -> String {
    let mut leading = vec!["rank"];
    leading.extend(search.incomes.iter().map(String::as_str));
    let mut baseline = vec!["baseline".to_owned()];
    baseline.extend(search.incomes.iter().map(|_| "-".to_owned()));
    let mut rows = vec![(baseline, search.baseline.summary(deflated))];
    rows.extend(
        search
            .candidates
            .iter()
            .enumerate()
            .map(|(rank, candidate)| {
                let mut cells = vec![(rank + 1).to_string()];
                cells.extend(candidate.claims.iter().map(|claim| claim.age.to_string()));
                (cells, candidate.projection.summary(deflated))
            }),
    );
    summary_table(&leading, &[0], rows)
}

fn write_best(
    out: &Path,
    plan_path: &Path,
    plan: &Plan,
    search: &ClaimSearch,
) -> anyhow::Result<()> {
    let base = retiretui_client::files::overlay_base(&DiskStore, out, plan_path)?;
    let claims = &search.best().claims;
    let overlay = overlay_of(&base, plan, |plan| {
        apply_claims(plan, &search.added, claims);
    })?;
    retiretui_client::files::write_atomic(out, &overlay)?;
    Ok(())
}
