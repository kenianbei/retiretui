//! The `optimize` subcommands: the Roth conversion ladder, the Social
//! Security claim search, the withdrawal-order search, the spending
//! ceiling and the retirement search.

mod claims;
mod conversions;
mod order;
mod retirement;
mod spending;

use clap::Subcommand;

pub use claims::ClaimArgs;
pub use conversions::OptimizeArgs;
pub use order::OrderArgs;
pub use retirement::RetirementArgs;
pub use spending::SpendingArgs;

/// What `optimize` searches.
#[derive(Subcommand, Debug)]
pub enum OptimizeCommand {
    /// Search a fill-bracket Roth conversion ladder and compare it to the
    /// baseline.
    Conversions(OptimizeArgs),
    /// Try every claim age for each computed Social Security benefit and
    /// rank them by what the household ends with.
    Claims(ClaimArgs),
    /// Try every order the classes the plan withdraws from can be drained
    /// in and rank them by what the household ends with.
    Order(OrderArgs),
    /// Find the most the plan's flexible spending can be and still last: in
    /// its own market, and in a share of its random markets.
    Spending(SpendingArgs),
    /// Try every age one person could retire at, with everything the plan
    /// hangs on their retirement moved with it: in its own market, and in a
    /// share of its random markets.
    Retirement(RetirementArgs),
}

pub fn run(command: &OptimizeCommand) -> anyhow::Result<()> {
    match command {
        OptimizeCommand::Conversions(args) => conversions::run(args),
        OptimizeCommand::Claims(args) => claims::run(args),
        OptimizeCommand::Order(args) => order::run(args),
        OptimizeCommand::Spending(args) => spending::run(args),
        OptimizeCommand::Retirement(args) => retirement::run(args),
    }
}
