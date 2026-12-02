use crate::plan::{ColaSpec, Conversion, Dollars, Plan, PlanDate, Trigger};

use super::{LadderStep, OptimizeOptions};

/// What every id a ladder gives out starts with, so a plan can tell the
/// optimizer's conversions from its own.
pub const LADDER_ID_PREFIX: &str = "opt-";

/// Whether `conversion` is one a ladder put in a plan: its id is exactly
/// `opt-<source>-<year>`, as a ladder names what it puts there.
#[must_use]
pub fn is_ladder(conversion: &Conversion) -> bool {
    conversion
        .id
        .rsplit_once('-')
        .and_then(|(_, year)| year.parse::<i16>().ok())
        .is_some_and(|year| ladder_id(&conversion.from, year) == conversion.id)
}

fn ladder_id(source: &str, year: i16) -> String {
    format!("{LADDER_ID_PREFIX}{source}-{year}")
}

/// Takes the ladder `steps` into `plan` as conversions of its own, in
/// place of any ladder it held.
pub fn apply_ladder(plan: &mut Plan, options: &OptimizeOptions, steps: &[LadderStep]) {
    plan.conversions.retain(|conversion| !is_ladder(conversion));
    plan.conversions.extend(ladder_conversions(options, steps));
}

/// The ladder as plan items: one conversion per step into
/// `options.destination`, on January 1st of its year, its nominal amount
/// frozen with `cola = false`, under the id `opt-<source>-<year>`.
#[must_use]
fn ladder_conversions(options: &OptimizeOptions, steps: &[LadderStep]) -> Vec<Conversion> {
    steps
        .iter()
        .map(|step| ladder_conversion(&step.source, &options.destination, step.year, step.amount))
        .collect()
}

pub(super) fn ladder_conversion(
    source: &str,
    destination: &str,
    year: i16,
    amount: Dollars,
) -> Conversion {
    Conversion {
        id: ladder_id(source, year),
        name: None,
        from: source.to_owned(),
        to: destination.to_owned(),
        amount,
        start: None,
        end: None,
        on: Some(Trigger {
            date: Some(PlanDate(
                jiff::civil::Date::new(year, 1, 1).expect("January 1st of a validated year"),
            )),
            age: None,
            owner: None,
            event: None,
            income: None,
            offset: None,
        }),
        cola: ColaSpec::Follows(false),
    }
}
