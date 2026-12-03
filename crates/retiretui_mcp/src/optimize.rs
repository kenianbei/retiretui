use std::path::Path;

use retiretui_client::searches::run_refusal;
use retiretui_engine::market::Progress;
use retiretui_engine::optimize::{
    OptimizeOptions, apply_claims, apply_ladder, apply_order, apply_retirement, apply_spending,
    optimize_claims, optimize_conversions, optimize_order, sweep_brackets,
};
use retiretui_engine::plan::overlay_of;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PlanServer;
use retiretui_client::ladder::LadderConstraints;
use retiretui_client::replies::{
    ClaimsReply, LadderReply, OrderReply, RetirementReply, SpendingReply, SweepReply,
};
use retiretui_client::searches::{retirement, spending};

/// What the conversion tools take besides the ladder's constraints.
#[derive(Deserialize, JsonSchema)]
pub struct ConversionToolArgs {
    /// Plan or scenario path, relative to the served directory.
    pub path: String,
    /// Deferred source account ids, drained in the given order; empty or
    /// absent means every deferred account of the destination's owner.
    #[serde(default)]
    pub from: Vec<String>,
    /// Roth destination account id; every source must share its owner.
    pub to: String,
    #[serde(flatten)]
    pub constraints: LadderConstraints,
    /// Report nominal dollars instead of today's dollars.
    #[serde(default)]
    pub nominal: bool,
}

impl ConversionToolArgs {
    fn options(&self) -> OptimizeOptions {
        self.constraints.options(&self.from, &self.to)
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct OptimizeToolArgs {
    #[serde(flatten)]
    pub conversion: ConversionToolArgs,
    /// Bracket to fill, as a percent (e.g. 22).
    pub bracket: f64,
    /// Store the ladder as a scenario overlay at this path (`.toml`,
    /// relative to the served directory); its `base` points back at `path`.
    pub write_to: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ClaimToolArgs {
    /// Plan or scenario path, relative to the served directory.
    pub path: String,
    /// Ids of the social-security incomes to search; absent searches every
    /// income whose benefit is computed from an earnings record, and makes
    /// one up for each person with a record and none.
    #[serde(default)]
    pub incomes: Vec<String>,
    /// Report nominal dollars instead of today's dollars.
    #[serde(default)]
    pub nominal: bool,
    /// Store the best-ranked claims as a scenario overlay at this path
    /// (`.toml`, relative to the served directory); its `base` points back
    /// at `path`.
    pub write_to: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct OrderToolArgs {
    /// Plan or scenario path, relative to the served directory.
    pub path: String,
    /// Report nominal dollars instead of today's dollars.
    #[serde(default)]
    pub nominal: bool,
    /// Store the best-ranked order as a scenario overlay at this path
    /// (`.toml`, relative to the served directory); its `base` points back
    /// at `path`.
    pub write_to: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SpendingToolArgs {
    /// Plan or scenario path, relative to the served directory.
    pub path: String,
    /// The share of its Monte Carlo markets the spending must last in, as a
    /// fraction; 0.9 where absent.
    pub success: Option<f64>,
    /// Report nominal dollars instead of today's dollars.
    #[serde(default)]
    pub nominal: bool,
    /// Store the ceiling at that share as a scenario overlay at this path
    /// (`.toml`, relative to the served directory); its `base` points back
    /// at `path`.
    pub write_to: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct RetirementToolArgs {
    /// Plan or scenario path, relative to the served directory.
    pub path: String,
    /// Id of the person whose retirement age is searched; absent takes the
    /// first person with a salary.
    pub person: Option<String>,
    /// The share of its Monte Carlo markets an age must last in, as a
    /// fraction; 0.9 where absent.
    pub success: Option<f64>,
    /// Report nominal dollars instead of today's dollars.
    #[serde(default)]
    pub nominal: bool,
    /// Store the earliest age lasting in that share as a scenario overlay
    /// at this path (`.toml`, relative to the served directory); its `base`
    /// points back at `path`.
    pub write_to: Option<String>,
}

/// A search's reply with the overlay it emits.
#[derive(Serialize, JsonSchema)]
pub struct WithOverlay<T> {
    #[serde(flatten)]
    pub reply: T,
    /// The search's answer as a scenario overlay document.
    pub scenario_toml: String,
    /// Whether the overlay was stored at `write_to`.
    pub written: bool,
}

#[tool_router(router = optimize_router, vis = "pub(super)")]
impl PlanServer {
    /// Search a fill-bracket Roth conversion ladder for a plan and compare
    /// it to the baseline; use `sweep_conversion_brackets` first to pick
    /// the bracket. The ladder is returned as a scenario overlay document
    /// and, with `write_to`, stored through the validated write gate.
    #[tool]
    fn optimize_conversions(
        &self,
        Parameters(args): Parameters<OptimizeToolArgs>,
    ) -> Result<Json<WithOverlay<LadderReply>>, String> {
        let conversion = &args.conversion;
        let plan = self.load_valid_plan(&conversion.path)?;
        let options = conversion.options();
        let ladder = optimize_conversions(&plan, &self.tables, &options, args.bracket / 100.0)
            .map_err(|issues| retiretui_client::issues::issue_listing(&issues))?;
        let (scenario_toml, written) =
            self.emit_overlay(&conversion.path, args.write_to.as_deref(), |base| {
                overlay_of(base, &plan, |plan| {
                    apply_ladder(plan, &options, &ladder.ladder.steps);
                })
            })?;
        Ok(Json(WithOverlay {
            reply: LadderReply::new(&ladder, !conversion.nominal),
            scenario_toml,
            written,
        }))
    }

    /// Run the conversion optimizer once per fillable tax bracket and
    /// report each outcome beside the baseline, so the bracket worth
    /// filling can be chosen before `optimize_conversions` emits it.
    #[tool]
    fn sweep_conversion_brackets(
        &self,
        Parameters(args): Parameters<ConversionToolArgs>,
    ) -> Result<Json<SweepReply>, String> {
        let plan = self.load_valid_plan(&args.path)?;
        let sweep = sweep_brackets(&plan, &self.tables, &args.options(), &Progress::default())
            .map_err(run_refusal)?;
        Ok(Json(SweepReply::new(&sweep, !args.nominal)))
    }

    /// Try every claim age for each `social-security` income whose benefit
    /// is computed from an earnings record (see `import_earnings`), and for
    /// each person with a record but no `social-security` income under a
    /// computed `ss-<person>` one made up for them, jointly for a couple,
    /// and rank the grid by what the household ends with. The best claims
    /// are returned as a scenario overlay document - a made-up income as a
    /// whole appended item - and, with `write_to`, stored through the
    /// validated write gate.
    #[tool]
    fn optimize_claims(
        &self,
        Parameters(args): Parameters<ClaimToolArgs>,
    ) -> Result<Json<WithOverlay<ClaimsReply>>, String> {
        let plan = self.load_valid_plan(&args.path)?;
        let search = optimize_claims(
            &plan,
            &self.tables,
            &args.incomes,
            &[],
            &Progress::default(),
        )
        .map_err(run_refusal)?;
        let (scenario_toml, written) =
            self.emit_overlay(&args.path, args.write_to.as_deref(), |base| {
                overlay_of(base, &plan, |plan| {
                    apply_claims(plan, &search.added, &search.best().claims);
                })
            })?;
        Ok(Json(WithOverlay {
            reply: ClaimsReply::new(&search, !args.nominal),
            scenario_toml,
            written,
        }))
    }

    /// Try the treatment classes the plan's `withdrawal_order` lists in
    /// every order they can be drained in, and rank the orders by what the
    /// household ends with. A class the plan leaves out stays out, accounts
    /// with a `drain_priority` still drain first, and orders that project
    /// alike are one candidate. The best order is returned as a scenario
    /// overlay document stating `[plan] withdrawal_order` where it differs
    /// from the plan's and, with `write_to`, stored through the validated
    /// write gate.
    #[tool]
    fn optimize_order(
        &self,
        Parameters(args): Parameters<OrderToolArgs>,
    ) -> Result<Json<WithOverlay<OrderReply>>, String> {
        let plan = self.load_valid_plan(&args.path)?;
        let search =
            optimize_order(&plan, &self.tables, &Progress::default()).map_err(run_refusal)?;
        let (scenario_toml, written) =
            self.emit_overlay(&args.path, args.write_to.as_deref(), |base| {
                overlay_of(base, &plan, |plan| apply_order(plan, &search.best().order))
            })?;
        Ok(Json(WithOverlay {
            reply: OrderReply::new(&search, !args.nominal),
            scenario_toml,
            written,
        }))
    }

    /// Find the most the plan's flexible spending can be and still last.
    /// Every recurring expense not marked `essential` is scaled alike, and
    /// the plan judged whole at each step: once in its own market, and once
    /// in `success` of its Monte Carlo markets, a run succeeding as
    /// `monte_carlo` counts it. A plan that falls short is answered with
    /// less than it spends. The ceiling at `success` is returned as a
    /// scenario overlay document stating each expense's `amount` and
    /// `phases` the ceiling changes and, with `write_to`, stored through the
    /// validated write gate.
    #[tool]
    fn optimize_spending(
        &self,
        Parameters(args): Parameters<SpendingToolArgs>,
    ) -> Result<Json<WithOverlay<SpendingReply>>, String> {
        let plan = self.load_valid_plan(&args.path)?;
        let target = args.success.unwrap_or(spending::DEFAULT_TARGET);
        let found = spending::search(
            &plan,
            &self.tables,
            &self.history,
            target,
            &Progress::default(),
        )
        .map_err(run_refusal)?;
        let (scenario_toml, written) =
            self.emit_overlay(&args.path, args.write_to.as_deref(), |base| {
                overlay_of(base, &plan, |plan| {
                    apply_spending(plan, found.at_target.factor);
                })
            })?;
        Ok(Json(WithOverlay {
            reply: SpendingReply::new(&found, &plan, !args.nominal),
            scenario_toml,
            written,
        }))
    }

    /// Try every age one person could retire at: the event their salaries
    /// `end` on - which whatever else names it follows: contributions,
    /// expenses, a move, a pension - set to each whole age from theirs in
    /// the plan's first year through 75, each run through the plan's own
    /// market and its Monte Carlo markets, every age through the same
    /// markets. A salary ending on no event, salaries ending on different
    /// events, or someone already retired is refused. The earliest age
    /// lasting in `success` of its markets is returned as a scenario
    /// overlay document stating the event's `trigger` and, with `write_to`,
    /// stored through the validated write gate; where no age does,
    /// `scenario_toml` is empty and nothing can be stored.
    #[tool]
    fn optimize_retirement(
        &self,
        Parameters(args): Parameters<RetirementToolArgs>,
    ) -> Result<Json<WithOverlay<RetirementReply>>, String> {
        let plan = self.load_valid_plan(&args.path)?;
        let person = args
            .person
            .clone()
            .unwrap_or_else(|| retirement::first_earner(&plan));
        let target = args.success.unwrap_or(retirement::DEFAULT_TARGET);
        let found = retirement::search(
            &plan,
            &self.tables,
            &self.history,
            (&person, target),
            &Progress::default(),
        )
        .map_err(run_refusal)?;
        let reply = RetirementReply::new(&found, !args.nominal);
        let Some(earliest) = found.earliest_at_target() else {
            if args.write_to.is_some() {
                return Err(format!(
                    "no age lasts in {} of its markets, so nothing was stored",
                    retiretui_client::table::rate(target)
                ));
            }
            return Ok(Json(WithOverlay {
                reply,
                scenario_toml: String::new(),
                written: false,
            }));
        };
        let search = &found.search;
        let (scenario_toml, written) =
            self.emit_overlay(&args.path, args.write_to.as_deref(), |base| {
                overlay_of(base, &plan, |plan| {
                    apply_retirement(plan, &search.event, &search.owner, earliest.age);
                })
            })?;
        Ok(Json(WithOverlay {
            reply,
            scenario_toml,
            written,
        }))
    }
}

impl PlanServer {
    /// The overlay `serialize` gives against the right `base` - the plan's
    /// path relative to where the overlay is stored, or the path itself when
    /// it is not - and whether it was stored at `write_to` through the
    /// validated write gate.
    pub(super) fn emit_overlay<E: std::fmt::Display>(
        &self,
        plan_path: &str,
        write_to: Option<&str>,
        serialize: impl FnOnce(&str) -> Result<String, E>,
    ) -> Result<(String, bool), String> {
        let base = write_to.map_or_else(
            || plan_path.to_owned(),
            |target| relative_ref(target, plan_path),
        );
        let scenario_toml = serialize(&base).map_err(|err| err.to_string())?;
        let Some(target) = write_to else {
            return Ok((scenario_toml, false));
        };
        let reply = self.store_document(target, &scenario_toml)?;
        if !reply.issues.is_empty() {
            return Err(format!(
                "the overlay failed validation with {}",
                retiretui_client::present::issue_count(reply.issues.len())
            ));
        }
        Ok((scenario_toml, true))
    }
}

/// The `base` reference for an overlay stored at `write_to`: the plan's
/// root-relative path re-expressed relative to `write_to`'s directory.
fn relative_ref(write_to: &str, plan_path: &str) -> String {
    let out_dir = Path::new(write_to)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    retiretui_client::files::relative_path(out_dir, Path::new(plan_path))
}
