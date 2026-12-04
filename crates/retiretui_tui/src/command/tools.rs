//! The tools' own commands, each scoped to the tool's page.

use super::keys::character;
use super::{CommandSpec, Scope};
use retiretui_engine::market::{MonteCarlo, Runs};

use crate::nav::Page;
use crate::session;
use crate::tools;
use crate::tools::markets::MarketTool;
use crate::tools::tax::Pick;

pub const WRITE_LADDER: &str = "write-ladder";
pub const TAKE_LADDER: &str = "take-ladder";
pub const WRITE_CLAIMS: &str = "write-claims";
pub const TAKE_CLAIMS: &str = "take-claims";
pub const WRITE_ORDER: &str = "write-order";
pub const TAKE_ORDER: &str = "take-order";
pub const WRITE_SPENDING: &str = "write-spending";
pub const TAKE_SPENDING: &str = "take-spending";
pub const WRITE_RETIREMENT: &str = "write-retirement";
pub const TAKE_RETIREMENT: &str = "take-retirement";
pub const WRITE_ESTIMATE: &str = "write-estimate";
pub const TAKE_ESTIMATE: &str = "take-estimate";
pub const EDIT_PROPOSAL: &str = "edit-proposal";

/// Every row the Tools tab's pages add to the command table.
pub(super) fn commands() -> Vec<CommandSpec> {
    [
        ladders(),
        claims(),
        people(),
        orders(),
        market::<MonteCarlo>(),
        market::<Runs>(),
        spending(),
        retirement(),
        estimate(),
        estimate_moves(),
        estimate_menu(),
        tax(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The Roth Conversions page's rows.
fn ladders() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: WRITE_LADDER,
            scope: Scope::On(Page::RothConversions),
            doc: "write the highlighted ladder as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::ladders::write_picker)),
        },
        CommandSpec {
            name: TAKE_LADDER,
            scope: Scope::On(Page::RothConversions),
            doc: "take the highlighted ladder into the plan as conversions",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::ladders::adopt)),
        },
    ]
}

/// The SSA Benefits page's claim and record rows.
fn claims() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: WRITE_CLAIMS,
            scope: Scope::On(Page::SsaBenefits),
            doc: "write the highlighted claims as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::claims::write_picker)),
        },
        CommandSpec {
            name: TAKE_CLAIMS,
            scope: Scope::On(Page::SsaBenefits),
            doc: "take the highlighted claims into the plan as each income's start",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::claims::adopt)),
        },
        CommandSpec {
            name: "import-statement",
            scope: Scope::On(Page::SsaBenefits),
            doc: "record a Social Security statement's earnings on the person under the cursor",
            keys: vec![character("e")],
            hint: Some("statement"),
            register: Box::new(|world| world.register_system(tools::claims::import_statement)),
        },
        CommandSpec {
            name: "fill-career",
            scope: Scope::On(Page::SsaBenefits),
            doc: "estimate the cursor's person's earnings from a career at their salary",
            keys: vec![character("c")],
            hint: Some("career"),
            register: Box::new(|world| world.register_system(tools::claims::fill_career)),
        },
    ]
}

/// The SSA Benefits page's rows for the person under the cursor.
fn people() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "compute-benefit",
            scope: Scope::On(Page::SsaBenefits),
            doc: "compute the cursor's person's typed Social Security benefit from their record",
            keys: vec![character("k")],
            hint: Some("compute"),
            register: Box::new(|world| world.register_system(tools::claims::compute_benefit)),
        },
        CommandSpec {
            name: "person-actions",
            scope: Scope::On(Page::SsaBenefits),
            doc: "offer what can be done for the person under the cursor",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::claims::offer_actions)),
        },
        CommandSpec {
            name: "hold-claim",
            scope: Scope::On(Page::SsaBenefits),
            doc: "hold the claim of the person under the cursor while the others are searched, or let it go",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::claims::hold_claim)),
        },
        CommandSpec {
            name: "clear-record",
            scope: Scope::On(Page::SsaBenefits),
            doc: "empty the earnings record of the person under the cursor",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::claims::clear_record)),
        },
        CommandSpec {
            name: "remove-benefit",
            scope: Scope::On(Page::SsaBenefits),
            doc: "take the Social Security income of the person under the cursor out of the plan",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::claims::remove_benefit)),
        },
    ]
}

fn orders() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: WRITE_ORDER,
            scope: Scope::On(Page::WithdrawalOrder),
            doc: "write the highlighted order as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::orders::write_picker)),
        },
        CommandSpec {
            name: TAKE_ORDER,
            scope: Scope::On(Page::WithdrawalOrder),
            doc: "take the highlighted order into the plan as its withdrawal order",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::orders::adopt)),
        },
    ]
}

fn spending() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: WRITE_SPENDING,
            scope: Scope::On(Page::SpendingCeiling),
            doc: "write the highlighted ceiling as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::spending::write_picker)),
        },
        CommandSpec {
            name: TAKE_SPENDING,
            scope: Scope::On(Page::SpendingCeiling),
            doc: "take the highlighted ceiling into the plan as what its expenses spend",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::spending::adopt)),
        },
    ]
}

fn retirement() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: WRITE_RETIREMENT,
            scope: Scope::On(Page::RetirementDate),
            doc: "write retiring at the highlighted age as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::retirement::write_picker)),
        },
        CommandSpec {
            name: TAKE_RETIREMENT,
            scope: Scope::On(Page::RetirementDate),
            doc: "take retiring at the highlighted age into the plan",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::retirement::adopt)),
        },
    ]
}

/// The Spending Estimate page's rows.
fn estimate() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "add-export",
            scope: Scope::On(Page::SpendingEstimate),
            doc: "read a bank's export (CSV, OFX or QFX) into the estimate",
            keys: vec![character("f")],
            hint: Some("add file"),
            register: Box::new(|world| world.register_system(tools::estimate::add_picker)),
        },
        CommandSpec {
            name: "remove-export",
            scope: Scope::On(Page::SpendingEstimate),
            doc: "drop the export under the cursor from the estimate",
            keys: vec![character("x")],
            hint: Some("remove"),
            register: Box::new(|world| world.register_system(tools::estimate::remove_export)),
        },
        CommandSpec {
            name: EDIT_PROPOSAL,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "edit the highlighted proposal, or name what the highlighted payee was for",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::estimate::edit_row)),
        },
        CommandSpec {
            name: WRITE_ESTIMATE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "write the proposals applied as a scenario over the document",
            keys: vec![character("w")],
            hint: Some("write"),
            register: Box::new(|world| world.register_system(tools::estimate::write_picker)),
        },
        CommandSpec {
            name: TAKE_ESTIMATE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "take the proposals into the plan as its expenses' amounts",
            keys: vec![character("t")],
            hint: Some("take"),
            register: Box::new(|world| world.register_system(tools::estimate::adopt)),
        },
    ]
}

/// The Spending Estimate page's rows that move or ignore spending.
fn estimate_moves() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: tools::estimate::IGNORE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "ignore the highlighted record or unnamed payee, or count an ignored record again",
            keys: vec![character("i")],
            hint: Some("ignore"),
            register: Box::new(|world| world.register_system(tools::estimate::ignore)),
        },
        CommandSpec {
            name: tools::estimate::MOVE_PAYEE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "move every record of the highlighted payee to a category picked by its number",
            keys: vec![character("c")],
            hint: Some("move"),
            register: Box::new(|world| world.register_system(tools::estimate::move_payee)),
        },
        CommandSpec {
            name: tools::estimate::RECORD_ACTIONS,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "offer what can be done with the highlighted record",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::estimate::record_actions)),
        },
    ]
}

/// The rows the Spending Estimate's record menu runs.
fn estimate_menu() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: tools::estimate::MOVE_CONTAINING,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "move every payee containing some words to a category",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::estimate::move_containing)),
        },
        CommandSpec {
            name: tools::estimate::IGNORE_PAYEE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "ignore every record of the highlighted payee",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::estimate::ignore_payee)),
        },
        CommandSpec {
            name: tools::estimate::NAME_PAYEE,
            scope: Scope::On(Page::SpendingEstimate),
            doc: "list the highlighted payee under a name, with any others given it",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::estimate::name_payee)),
        },
    ]
}

/// A market tool's rows: ⏎ on a run and on an assumption, and `v`.
fn market<R: MarketTool>() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: R::VIEW,
            scope: Scope::On(R::PAGE),
            doc: "show the next view of the runs' spread",
            keys: vec![character("v")],
            hint: Some("view"),
            register: Box::new(|world| world.register_system(tools::markets::cycle_view::<R>)),
        },
        CommandSpec {
            name: R::OPEN,
            scope: Scope::On(R::PAGE),
            doc: "open the highlighted run in the Ledger",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::markets::open_run::<R>)),
        },
        CommandSpec {
            name: R::EDIT,
            scope: Scope::On(R::PAGE),
            doc: "turn to where the highlighted assumption is edited",
            keys: vec![],
            hint: None,
            register: Box::new(|world| world.register_system(tools::markets::edit_assumption::<R>)),
        },
    ]
}

/// The Tax Tables page's rows.
fn tax() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "tax-year-next",
            scope: Scope::On(Page::TaxTables),
            doc: "move the year a year on",
            keys: vec![character("]")],
            hint: Some("next year"),
            register: Box::new(|world| world.register_system(session::next_year)),
        },
        CommandSpec {
            name: "tax-year-previous",
            scope: Scope::On(Page::TaxTables),
            doc: "move the year a year back",
            keys: vec![character("[")],
            hint: Some("last year"),
            register: Box::new(|world| world.register_system(session::previous_year)),
        },
        CommandSpec {
            name: "tax-status",
            scope: Scope::On(Page::TaxTables),
            doc: "pick the filing status the tax tables are for",
            keys: vec![character("f")],
            hint: Some("status"),
            register: Box::new(|world| world.register_system(tools::tax::opens(Pick::Status))),
        },
        CommandSpec {
            name: "tax-state",
            scope: Scope::On(Page::TaxTables),
            doc: "pick the state the tax tables are for",
            keys: vec![character("t")],
            hint: Some("state"),
            register: Box::new(|world| world.register_system(tools::tax::opens(Pick::State))),
        },
    ]
}
