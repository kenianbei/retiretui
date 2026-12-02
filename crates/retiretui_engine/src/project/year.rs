use std::collections::BTreeMap;

use crate::params::{Source, TaxTables};
use crate::plan::{Account, ColaAnchor, ColaSpec, Dollars, Income, Plan, Span, TreatmentClass};
use crate::tax::{Earnings, PersonIncome};

use super::benefit::{Derived, first_paid_months};
use super::collect::{default_cliff_end, seed_magi_lookback};
use super::invest::Holding;
use super::ira::IraBand;
use super::residence;
use super::resolve::{self, Resolver};
use super::{Action, ClassTotals, MarketPath, Projection, Taxes, YearRow, horizon_year};

pub(crate) struct Simulation<'a> {
    pub(super) plan: &'a Plan,
    pub(super) tables: &'a TaxTables,
    pub(super) path: &'a MarketPath,
    pub(super) resolver: Resolver,
    /// How each account's return is found, by account index.
    pub(super) holdings: Vec<Holding>,
    /// Each expense's phases that fire, by expense index.
    pub(super) phases: Vec<Vec<(usize, i32, Dollars)>>,
    pub(super) index_of: BTreeMap<&'a str, usize>,
    pub(super) start_year: i16,
    pub(super) end_year: i16,
    pub(super) balances: Vec<Dollars>,
    pub(super) bases: Vec<Dollars>,
    /// What each owner's Roth IRAs still hold of each conversion into them
    /// that was taxed, by the first year it is five years old, oldest
    /// first.
    pub(super) layers: BTreeMap<&'a str, Vec<(i16, Dollars)>>,
    /// The first year each Roth account has been held five years, by
    /// account index: the plan's first where it opens with money in, none
    /// while it has held nothing.
    pub(super) seasoned_from: Vec<Option<i16>>,
    pub(super) transfer_done: Vec<bool>,
    pub(super) conversion_done: Vec<bool>,
    pub(super) surplus_index: Option<usize>,
    /// `[MAGI(year - 2), MAGI(year - 1)]` for the year being stepped.
    pub(super) magi_lookback: [Dollars; 2],
    pub(super) default_cliff_end: i16,
    /// Salary paid so far by owner id and year, nominal: the covered
    /// earnings a computed Social Security benefit extends the owner's
    /// record with.
    pub(super) covered: BTreeMap<&'a str, BTreeMap<i16, Dollars>>,
    /// The computed Social Security benefit per income, in start-year
    /// dollars of the income's own escalation, once its claim year has
    /// been walked.
    pub(super) benefits: Vec<Option<Derived>>,
    /// The first month each income is paid for, where it is a Social
    /// Security benefit with a stated start.
    pub(super) first_paid: Vec<Option<i32>>,
}

#[derive(Default)]
pub(super) struct YearAcc {
    pub(super) income: BTreeMap<String, Dollars>,
    pub(super) cash: Dollars,
    /// Each person's taxable ordinary income, in the household's order.
    pub(super) taxed: Vec<PersonIncome>,
    /// What each person earned that payroll taxes reach, in the same order.
    pub(super) payroll: Vec<Earnings>,
    /// What employers took out of salaries before tax.
    pub(super) pretax: Dollars,
    /// What each person's earnings record gained this year, by person id.
    pub(super) covered: BTreeMap<String, Dollars>,
    /// What was paid into tax-deferred accounts and is deducted whatever
    /// the year's income.
    pub(super) deferred: Dollars,
    pub(super) ss_gross: Dollars,
    pub(super) gains: Dollars,
    pub(super) penalty_base: Dollars,
    pub(super) hsa_penalty_base: Dollars,
    pub(super) expenses: Dollars,
    pub(super) spending: BTreeMap<String, Dollars>,
    pub(super) essential: Dollars,
    pub(super) flexible: Dollars,
    /// The year's medical spending no HSA draw has yet paid.
    pub(super) medical: Dollars,
    pub(super) medicare: Dollars,
    pub(super) employee: Dollars,
    pub(super) employer: Dollars,
    pub(super) rmds: Dollars,
    pub(super) conversions: Dollars,
    pub(super) withdrawals: BTreeMap<String, Dollars>,
    pub(super) growth: BTreeMap<String, Dollars>,
    pub(super) drained_cash: Dollars,
    pub(super) pending: Vec<Dollars>,
    pub(super) surplus: Dollars,
    pub(super) unfunded: Dollars,
    pub(super) cliffs: Dollars,
    /// Traditional IRA contributions by account index whose deduction the
    /// year's MAGI decides, each with the band it phases out over.
    pub(super) ira_to_settle: Vec<(usize, IraBand, Dollars)>,
    pub(super) actions: Vec<Action>,
    /// Settle-loop drains per account index, in first-drain order.
    pub(super) funding: Vec<(usize, Dollars)>,
}

impl YearAcc {
    /// Records `amount` of taxable ordinary income, negative where it is a
    /// reduction, as the `person`th of the household's from `source`.
    pub(super) fn tax(&mut self, person: usize, source: Source, amount: Dollars) {
        self.taxed[person].add(source, amount);
    }

    pub(super) fn ordinary(&self) -> Dollars {
        let received: Dollars = self.taxed.iter().map(PersonIncome::total).sum();
        received - self.deferred
    }
}

impl<'a> Simulation<'a> {
    pub(crate) fn new(plan: &'a Plan, tables: &'a TaxTables, path: &'a MarketPath) -> Self {
        let index_of: BTreeMap<&str, usize> = plan
            .accounts
            .iter()
            .enumerate()
            .map(|(i, account)| (account.id.as_str(), i))
            .collect();
        let surplus_index = plan
            .surplus_account()
            .and_then(|id| index_of.get(id).copied());
        let resolver = Resolver::new(plan);
        let holdings = plan
            .accounts
            .iter()
            .map(|account| Holding::of(plan, &resolver, account))
            .collect();
        Self {
            plan,
            tables,
            path,
            resolver,
            holdings,
            phases: resolve::phase_months(plan),
            index_of,
            start_year: plan.plan.start_year,
            end_year: horizon_year(plan),
            balances: plan
                .accounts
                .iter()
                .map(|account| account.balance)
                .collect(),
            bases: plan.accounts.iter().map(Account::starting_basis).collect(),
            layers: BTreeMap::new(),
            seasoned_from: plan
                .accounts
                .iter()
                .map(|account| {
                    let is_held =
                        account.treatment() == TreatmentClass::Roth && account.balance > 0;
                    is_held.then_some(plan.plan.start_year)
                })
                .collect(),
            transfer_done: vec![false; plan.transfers.len()],
            conversion_done: vec![false; plan.conversions.len()],
            surplus_index,
            magi_lookback: seed_magi_lookback(plan),
            default_cliff_end: default_cliff_end(plan),
            covered: BTreeMap::new(),
            benefits: vec![None; plan.income.len()],
            first_paid: first_paid_months(plan),
        }
    }

    pub(crate) fn run(mut self) -> Projection {
        let years = (self.start_year..=self.end_year)
            .map(|year| self.step(year))
            .collect();
        Projection { years }
    }

    fn step(&mut self, year: i16) -> YearRow {
        let factor = self.path.deflator(year);
        let lived_in = residence::state_in(self.plan, &self.resolver, year);
        let params = self.tables.params_in(year, self.path.inflation(), lived_in);
        let people = &self.plan.household.people;
        let mut acc = YearAcc {
            pending: vec![0; self.plan.accounts.len()],
            taxed: people
                .iter()
                .map(|person| PersonIncome::new(person.birth))
                .collect(),
            payroll: vec![Earnings::default(); people.len()],
            ..YearAcc::default()
        };
        let snapshot = self.balances.clone();
        self.grow(year, &snapshot, &mut acc);
        self.execute_transfers(year, factor, &mut acc);
        self.take_rmds(year, &params, &snapshot, &mut acc);
        self.collect_income(year, &params, &mut acc);
        self.collect_expenses(year, &mut acc);
        self.collect_medicare(year, &params, &mut acc);
        self.collect_contributions(year, &params, &mut acc);
        acc.covered = self.record_covered(year, &acc.payroll);
        self.execute_conversions(year, &mut acc);
        let taxes = self.settle_cash(year, &params, &mut acc);
        self.settle_ira_bands(&params, &taxes, &mut acc);
        self.magi_lookback = [self.magi_lookback[1], taxes.magi];
        self.sweep_surplus(&mut acc);
        self.land(&acc);
        self.build_row(year, factor, taxes, acc)
    }

    /// Where the person with id `owner` stands in the household.
    pub(super) fn person_at(&self, owner: &str) -> usize {
        let people = &self.plan.household.people;
        people
            .iter()
            .position(|person| person.id == owner)
            .unwrap_or_default()
    }

    pub(super) fn cola_factor(&self, cola: ColaSpec, year: i16) -> f64 {
        self.factor_from(cola, self.start_year, year)
    }

    /// What `income`'s amount is escalated by in `year`: from the plan's
    /// start, or, where it says so, from its first year if that is later.
    pub(super) fn income_factor(&self, income: &Income, year: i16) -> f64 {
        let first = match income.cola_from {
            ColaAnchor::Plan => None,
            ColaAnchor::Start => self.resolver.first_year(&income.id),
        };
        let anchor = first.map_or(self.start_year, |first| first.max(self.start_year));
        self.factor_from(income.cola, anchor, year)
    }

    fn factor_from(&self, cola: ColaSpec, anchor: i16, year: i16) -> f64 {
        let prices = self.path.deflator(year) / self.path.deflator(anchor);
        cola.factor(prices, i32::from(year - anchor))
    }

    fn sweep_surplus(&mut self, acc: &mut YearAcc) {
        if acc.surplus <= 0 {
            return;
        }
        let Some(index) = self.surplus_index else {
            return;
        };
        acc.pending[index] += acc.surplus;
        if self.plan.accounts[index].kind.tracks_basis() {
            self.bases[index] += acc.surplus;
        }
    }

    /// What the year paid in - contributions, the surplus - lands at its
    /// close and earns nothing until next year.
    fn land(&mut self, acc: &YearAcc) {
        for (balance, pending) in self.balances.iter_mut().zip(&acc.pending) {
            *balance += pending;
        }
    }

    /// The year's actions in the order they ran: what the walk recorded,
    /// then the drains that funded it, then the surplus swept.
    fn executed(&self, acc: &mut YearAcc) -> Vec<Action> {
        let mut actions = std::mem::take(&mut acc.actions);
        for &(index, amount) in &acc.funding {
            actions.push(Action::Withdrawal {
                account: self.plan.accounts[index].id.clone(),
                amount,
            });
        }
        if let Some(index) = self.surplus_index
            && acc.surplus > 0
        {
            actions.push(Action::Surplus {
                account: self.plan.accounts[index].id.clone(),
                amount: acc.surplus,
            });
        }
        actions
    }

    fn build_row(&self, year: i16, factor: f64, taxes: Taxes, mut acc: YearAcc) -> YearRow {
        let ages = self
            .plan
            .household
            .people
            .iter()
            .map(|person| (person.id.clone(), person.age_in(year)))
            .collect();
        let mut class_totals = ClassTotals::default();
        let mut balances = BTreeMap::new();
        for (index, account) in self.plan.accounts.iter().enumerate() {
            class_totals.add(account.treatment(), self.balances[index]);
            balances.insert(account.id.clone(), self.balances[index]);
        }
        let net_worth = self.balances.iter().sum();
        let actions = self.executed(&mut acc);
        YearRow {
            year,
            ages,
            deflator: factor,
            total_income: acc.income.values().sum(),
            pretax: acc.pretax,
            covered: acc.covered,
            income: acc.income,
            expenses: acc.expenses,
            spending: acc.spending,
            expenses_essential: acc.essential,
            expenses_flexible: acc.flexible,
            contributions_employee: acc.employee,
            contributions_employer: acc.employer,
            rmds: acc.rmds,
            conversions: acc.conversions,
            withdrawals: acc.withdrawals,
            growth: acc.growth,
            actions,
            medicare: acc.medicare + acc.cliffs,
            taxes,
            surplus: acc.surplus,
            unfunded: acc.unfunded,
            balances,
            class_totals,
            net_worth,
        }
    }

    pub(super) fn item_active(&self, year: i16, span: Span<'_>) -> bool {
        self.resolver.is_active(self.plan, year, span)
    }
}
