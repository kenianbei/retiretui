//! Federal tax formula tests, hand-checked against published 2026 figures.

use std::path::Path;

use retiretui_engine::params::{Inflation, TaxTables};
use retiretui_engine::plan::{AccountKind, FilingStatus, PlanDate};
use retiretui_engine::tax;

const INFLATION: f64 = 0.02;

fn params_2026() -> retiretui_engine::params::TaxParams {
    TaxTables::embedded().params_for(2026, &Inflation::constant(INFLATION))
}

#[test]
fn embedded_tables_load() {
    let tables = TaxTables::embedded();
    assert_eq!(tables.latest_known_year(), Some(2027));
    let params = tables.params_for(2026, &Inflation::constant(INFLATION));
    assert_eq!(params.year, 2026);
    assert_eq!(params.deductions.standard.single, 16100);
    assert_eq!(params.deductions.standard.married_joint, 32200);
    let params = tables.params_for(2027, &Inflation::constant(INFLATION));
    assert_eq!(params.deductions.standard.single, 16600);
    assert_eq!(params.deductions.standard.married_joint, 33200);
}

#[test]
fn ordinary_tax_matches_hand_computation() {
    let params = params_2026();
    // Single, 100,000 taxable: 1,240 + 4,560 + 10,912.
    assert_eq!(
        tax::ordinary_tax(&params, FilingStatus::Single, 100_000),
        16_712
    );
    // MFJ, 200,000 taxable: 2,480 + 9,120 + 21,824.
    assert_eq!(
        tax::ordinary_tax(&params, FilingStatus::MarriedJoint, 200_000),
        33_424
    );
    assert_eq!(tax::ordinary_tax(&params, FilingStatus::Single, 0), 0);
    assert_eq!(tax::ordinary_tax(&params, FilingStatus::Single, -5_000), 0);
}

#[test]
fn ltcg_stacks_on_ordinary_income() {
    let params = params_2026();
    // MFJ: 48,900 of the gains fill the zero band, 11,100 at 15%.
    assert_eq!(
        tax::ltcg_tax(&params, FilingStatus::MarriedJoint, 50_000, 60_000),
        1_665
    );
    // Single straddling all three bands:
    // 9,450 at 0%, 496,050 at 15%, 94,500 at 20%.
    assert_eq!(
        tax::ltcg_tax(&params, FilingStatus::Single, 40_000, 600_000),
        93_308
    );
    assert_eq!(tax::ltcg_tax(&params, FilingStatus::Single, 40_000, 0), 0);
}

#[test]
fn social_security_taxation_regions() {
    let params = params_2026();
    // Below the base threshold: nothing taxable.
    assert_eq!(
        tax::taxable_social_security(&params, FilingStatus::Single, 10_000, 20_000),
        0
    );
    // Between thresholds: half the excess over the base.
    assert_eq!(
        tax::taxable_social_security(&params, FilingStatus::Single, 20_000, 20_000),
        2_500
    );
    // Above the upper threshold, capped at 85% of the benefit.
    assert_eq!(
        tax::taxable_social_security(&params, FilingStatus::Single, 40_000, 20_000),
        17_000
    );
}

#[test]
fn rmd_uses_the_uniform_lifetime_table() {
    let params = params_2026();
    assert_eq!(tax::rmd(&params, 73, 265_000), 10_000);
    assert_eq!(tax::rmd(&params, 71, 265_000), 0);
    assert_eq!(tax::rmd(&params, 130, 20_000), 10_000);
    assert_eq!(tax::rmd(&params, 80, 0), 0);
}

#[test]
fn rmd_start_age_follows_birth_year() {
    assert_eq!(tax::rmd_start_age(1955), 73);
    assert_eq!(tax::rmd_start_age(1959), 73);
    assert_eq!(tax::rmd_start_age(1960), 75);
    assert_eq!(tax::rmd_start_age(1980), 75);
}

#[test]
fn employee_limits_by_kind_and_age() {
    let params = params_2026();
    let limit = |kind, age| tax::employee_limit(&params, FilingStatus::MarriedJoint, kind, age);
    assert_eq!(limit(AccountKind::K401k, 49), Some(24_500));
    assert_eq!(limit(AccountKind::K401k, 52), Some(32_500));
    assert_eq!(limit(AccountKind::K401k, 61), Some(35_750));
    assert_eq!(limit(AccountKind::K401k, 64), Some(32_500));
    assert_eq!(limit(AccountKind::Ira, 52), Some(8_600));
    assert_eq!(limit(AccountKind::SimpleIra, 61), Some(22_250));
    assert_eq!(limit(AccountKind::Hsa, 56), Some(9_750));
    assert_eq!(
        tax::employee_limit(&params, FilingStatus::Single, AccountKind::Hsa, 45),
        Some(4_400)
    );
    assert_eq!(limit(AccountKind::K414k, 40), None);
    assert_eq!(limit(AccountKind::Brokerage, 40), None);
}

#[test]
fn penalty_exemption_covers_457b() {
    assert!(tax::is_penalty_exempt(AccountKind::K457b));
    assert!(!tax::is_penalty_exempt(AccountKind::K401k));
    assert!(!tax::is_penalty_exempt(AccountKind::Ira));
}

#[test]
fn iowa_deducts_the_federal_standard_deduction_in_every_table() {
    let tables = TaxTables::embedded();
    for year in 2026..=tables.latest_known_year().unwrap() {
        let params = tables.params_for(year, &Inflation::constant(INFLATION));
        assert_eq!(
            params.states["ia"].deduction, params.deductions.standard,
            "{year}"
        );
    }
}

#[test]
fn future_years_inflate_indexed_values_only() {
    let tables = TaxTables::embedded();
    let latest = tables.latest_known_year().unwrap();
    let base = tables.params_for(latest, &Inflation::constant(INFLATION));
    let params = tables.params_for(2036, &Inflation::constant(INFLATION));
    assert_eq!(params.year, 2036);
    let factor = 1.02f64.powi(i32::from(2036 - latest));
    let expected = (base.deductions.standard.single as f64 * factor).round() as i64;
    assert_eq!(params.deductions.standard.single, expected);
    // Statutory Social Security thresholds never move.
    assert_eq!(params.social_security.provisional_base.single, 25_000);
    // Divisors never move.
    assert!((params.rmd.divisors[1].divisor - 26.5).abs() < f64::EPSILON);
}

#[test]
fn override_directory_replaces_and_extends_years() {
    let mut tables = TaxTables::embedded();
    tables
        .add_dir(Path::new("tests/fixtures/tax-override"))
        .unwrap();
    assert_eq!(tables.latest_known_year(), Some(2027));
    let params = tables.params_for(2027, &Inflation::constant(INFLATION));
    assert_eq!(params.deductions.standard.single, 16_500);
    // 2026 still answers from the embedded table.
    let params = tables.params_for(2026, &Inflation::constant(INFLATION));
    assert_eq!(params.deductions.standard.single, 16_100);
    let later =
        include_str!("fixtures/tax-override/2027.toml").replacen("year = 2027", "year = 2099", 1);
    tables.add_source(&later, "later").unwrap();
    assert_eq!(tables.latest_known_year(), Some(2099));
    // A missing directory adds nothing and is not an error.
    tables
        .add_dir(Path::new("tests/fixtures/no-such-dir"))
        .unwrap();
}

#[test]
fn irmaa_tiers_are_cliffs() {
    let params = params_2026();
    let single = FilingStatus::Single;
    assert_eq!(tax::irmaa_surcharge(&params, single, 109_000, true), 0);
    assert_eq!(
        tax::irmaa_surcharge(&params, single, 109_001, true),
        974 + 174,
        "one dollar over buys the whole first tier"
    );
    assert_eq!(
        tax::irmaa_surcharge(&params, single, 109_001, false),
        974,
        "part D can be excluded"
    );
    assert_eq!(
        tax::irmaa_surcharge(&params, single, 600_000, true),
        5_844 + 1_092,
        "the top tier is open-ended"
    );
    assert_eq!(
        tax::irmaa_surcharge(&params, FilingStatus::MarriedJoint, 218_001, true),
        974 + 174,
        "married thresholds differ"
    );
}

#[test]
fn irmaa_extends_with_inflation() {
    let tables = TaxTables::embedded();
    let extended = tables.params_for(2046, &Inflation::constant(INFLATION));
    let base = tables.params_for(2026, &Inflation::constant(INFLATION));
    assert!(extended.irmaa[0].magi_over.single > base.irmaa[0].magi_over.single);
    assert!(extended.irmaa[0].part_b > base.irmaa[0].part_b);
    assert_eq!(extended.irmaa.len(), base.irmaa.len());
}

/// SSA's "case A" for workers retiring in 2026: born 1964, these nominal
/// earnings 1986-2025, AIME 5,825, PIA 2,609.80, and 1,826 a month at 62.
const CASE_A_EARNINGS: [(i16, i64); 40] = [
    (1986, 16_196),
    (1987, 17_283),
    (1988, 18_191),
    (1989, 18_971),
    (1990, 19_909),
    (1991, 20_715),
    (1992, 21_850),
    (1993, 22_107),
    (1994, 22_770),
    (1995, 23_755),
    (1996, 24_994),
    (1997, 26_533),
    (1998, 28_007),
    (1999, 29_657),
    (2000, 31_392),
    (2001, 32_238),
    (2002, 32_660),
    (2003, 33_558),
    (2004, 35_224),
    (2005, 36_621),
    (2006, 38_419),
    (2007, 40_281),
    (2008, 41_330),
    (2009, 40_826),
    (2010, 41_914),
    (2011, 43_354),
    (2012, 44_839),
    (2013, 45_544),
    (2014, 47_298),
    (2015, 49_085),
    (2016, 49_783),
    (2017, 51_651),
    (2018, 53_677),
    (2019, 55_848),
    (2020, 57_590),
    (2021, 62_889),
    (2022, 66_421),
    (2023, 69_560),
    (2024, 73_133),
    (2025, 75_868),
];

/// Someone born mid-`year`, whose benefit is figured on that year.
fn born_mid(year: i16) -> PlanDate {
    PlanDate(jiff::civil::date(year, 6, 15))
}

fn benefit_params() -> retiretui_engine::params::BenefitParams {
    params_2026().social_security.benefit.unwrap()
}

#[test]
fn social_security_benefit_matches_ssa_case_a() {
    let params = benefit_params();
    let earnings = std::collections::BTreeMap::from(CASE_A_EARNINGS);
    let at = |age| tax::social_security_benefit(&params, born_mid(1964), age * 12, &earnings, &[]);
    // 60 months early: 20% for the first 36, 10% for the rest of 2,609.80.
    assert_eq!(at(62), 1_826 * 12);
    assert_eq!(at(67), 2_609 * 12);
    // 36 months late: 24% more; nothing past 70.
    assert_eq!(at(70), 3_236 * 12);
    assert_eq!(at(75), at(70));
}

#[test]
fn a_pia_is_truncated_to_the_dime_after_each_cola() {
    let params = benefit_params();
    let earnings = std::collections::BTreeMap::from(CASE_A_EARNINGS);
    let colas = [0.087, 0.032, 0.025, 0.028];
    // 2,609.80 carried a step at a time is 3,084.60, credited 24% at 70;
    // truncated once at the end it would be 3,084.80 and pay 3,825.
    let at_70 = tax::social_security_benefit(&params, born_mid(1964), 70 * 12, &earnings, &colas);
    assert_eq!(at_70, 3_824 * 12);
}

#[test]
fn the_published_colas_are_embedded_by_the_year_they_took_effect() {
    let cola = benefit_params().cola;
    assert_eq!(cola.keys().next(), Some(&1975));
    assert_eq!(cola.keys().next_back(), Some(&2026));
    assert_eq!(cola.len(), 52);
    assert!((cola[&1999] - 0.025).abs() < f64::EPSILON);
    assert!((cola[&2022] - 0.087).abs() < f64::EPSILON);
    assert!(cola[&2009].abs() < f64::EPSILON);
    assert!((cola[&2026] - 0.036).abs() < f64::EPSILON);
}

#[test]
fn social_security_benefit_caps_and_pads_the_record() {
    let params = benefit_params();
    let one_year = |amount| {
        let earnings = std::collections::BTreeMap::from([(2026, amount)]);
        tax::social_security_benefit(&params, born_mid(1964), 67 * 12, &earnings, &[])
    };
    // One year of 2026's 184,500 over 420 months: AIME 439, all in the 90%
    // band.
    assert_eq!(one_year(184_500), 395 * 12);
    assert_eq!(one_year(1_000_000), one_year(184_500));
    let empty = std::collections::BTreeMap::new();
    assert_eq!(
        tax::social_security_benefit(&params, born_mid(1964), 67 * 12, &empty, &[]),
        0
    );
}

#[test]
fn benefit_params_derive_the_published_amounts_from_the_index() {
    let params = benefit_params();
    assert_eq!(params.wage_index.keys().next_back(), Some(&2025));
    assert_eq!(params.average_wage(2025), Some(72_800.33));
    assert_eq!(params.bend_points(2026), [1_286, 7_749]);
    assert_eq!(params.bend_points(2022), [1_024, 6_172]);
    let mut derived = params.clone();
    derived.wage_bases.clear();
    assert_eq!(derived.wage_base(2024), 168_600);
    assert_eq!(derived.wage_base(2025), 176_100);
    assert_eq!(derived.wage_base(2026), 184_500);
    assert_eq!(derived.wage_base(2027), 192_300);
    // 72,800.33 grown twelve years at 3.6%.
    let grown = params.average_wage(2037).unwrap();
    assert!(
        (grown - 72_800.33 * 1.036_f64.powi(12)).abs() < 0.01,
        "{grown}"
    );
    assert_eq!(params.average_wage(1950), None);
    let mut faster = params.clone();
    faster.wage_growth = 0.05;
    assert!(faster.average_wage(2037) > params.average_wage(2037));
}

#[test]
fn wage_bases_are_the_published_ones_and_derived_only_past_them() {
    let params = benefit_params();
    // 1975 set by earlier law, 1990 a miss of the 1994 formula, and 2010,
    // 2011 and 2016 held without a COLA.
    assert_eq!(params.wage_base(1975), 14_100);
    assert_eq!(params.wage_base(1990), 51_300);
    assert_eq!(params.wage_base(2010), 106_800);
    assert_eq!(params.wage_base(2011), 106_800);
    assert_eq!(params.wage_base(2016), 118_500);
    assert_eq!(params.wage_base(2027), 192_300);
    // 60,600 × 75,421.14 / 22,935.42, to the nearest 300.
    assert_eq!(params.wage_base(2028), 199_200);
    let mut shrinking = params.clone();
    shrinking.wage_growth = -0.5;
    assert_eq!(shrinking.wage_base(2028), 192_300);
}

/// The embedded table restated as `year`'s, its benefit formula `benefit`.
fn restated_with_benefit(year: i16, benefit: &str) -> String {
    let embedded = include_str!("../tax/2026.toml");
    let start = embedded.find("[social-security.benefit]").unwrap();
    let end = embedded.find("[early-withdrawal]").unwrap();
    format!("{}{benefit}\n{}", &embedded[..start], &embedded[end..])
        .replace("year = 2026", &format!("year = {year}"))
}

#[test]
fn every_table_reads_the_published_years_the_others_hold() {
    let later = "[social-security.benefit]\nwage-growth = 0.05\n\n\
        [social-security.benefit.wage-index]\n2024 = 1.0\n2026 = 75000.0\n\n\
        [social-security.benefit.wage-base]\n2028 = 200000\n";
    let mut tables = TaxTables::embedded();
    tables
        .add_source(&restated_with_benefit(2027, later), "2027")
        .unwrap();
    let inflation = Inflation::constant(INFLATION);
    let benefit = |year| {
        tables
            .params_for(year, &inflation)
            .social_security
            .benefit
            .unwrap()
    };
    let (earlier, later) = (benefit(2026), benefit(2027));
    assert_eq!(
        earlier.average_wage(2026),
        Some(75_000.0),
        "a later table's year"
    );
    assert_eq!(earlier.wage_base(2028), 200_000);
    assert_eq!(
        earlier.average_wage(2024),
        Some(69_846.57),
        "its own year wins"
    );
    assert_eq!(later.average_wage(2024), Some(1.0), "and the later table's");
    assert_eq!(
        later.average_wage(2023),
        Some(66_621.80),
        "an earlier table's year"
    );
    assert_eq!(later.wage_base(1990), 51_300);
    assert!(later.cola.contains_key(&2025), "the COLAs it leaves out");
    let grown = |benefit: &retiretui_engine::params::BenefitParams| {
        benefit.average_wage(2027).unwrap() / 75_000.0
    };
    assert!(
        (grown(&earlier) - 1.036).abs() < 1e-9,
        "each its own growth"
    );
    assert!((grown(&later) - 1.05).abs() < 1e-9);
}

#[test]
fn a_table_without_the_benefit_formula_takes_another_tables() {
    let mut tables = TaxTables::embedded();
    tables
        .add_source(&restated_with_benefit(2027, ""), "2027")
        .unwrap();
    let params = tables.params_for(2027, &Inflation::constant(INFLATION));
    let benefit = params.social_security.benefit.unwrap();
    assert_eq!(benefit.average_wage(2024), Some(69_846.57));
    assert_eq!(benefit.wage_base(2026), 184_500);
}

#[test]
fn earnings_index_to_the_year_the_worker_turns_sixty() {
    // Born 1977: indexed to 2037's grown wage and bent at 2039's points, a
    // 2024 dollar counts for more than it does for someone born 1964,
    // whose age-60 year is the published 2024.
    let params = benefit_params();
    let record = (1999..=2025).map(|year| (year, 50_000)).collect();
    let born_1977 = tax::social_security_benefit(&params, born_mid(1977), 67 * 12, &record, &[]);
    let born_1964 = tax::social_security_benefit(&params, born_mid(1964), 67 * 12, &record, &[]);
    assert!(
        born_1977 > born_1964 * 13 / 10,
        "{born_1977} vs {born_1964}"
    );
}

#[test]
fn earnings_at_wage_index_back_to_the_salary() {
    let params = benefit_params();
    let record = tax::earnings_at_wage(&params, 60_000, 2024, 1940..=2030);
    // The index runs from 1951; past it the salary grows with the wage.
    assert_eq!(record.keys().next(), Some(&1951));
    assert_eq!(record.keys().next_back(), Some(&2030));
    assert_eq!(record[&2024], 60_000);
    assert_eq!(record[&2030], 74_634);
    // 60,000 x 66,621.80 / 69,846.57
    assert_eq!(record[&2023], 57_230);
    let career = tax::earnings_at_wage(&params, 60_000, 2024, 1990..=2024);
    let flat = (1990..=2024).map(|year| (year, 60_000)).collect();
    let scaled = tax::social_security_benefit(&params, born_mid(1964), 67 * 12, &career, &[]);
    let at_face = tax::social_security_benefit(&params, born_mid(1964), 67 * 12, &flat, &[]);
    assert!(
        scaled < at_face,
        "{scaled} vs {at_face}: 1990's 60,000 indexed"
    );
    assert!(scaled > 0);
}

#[test]
fn claim_year_share_follows_the_ssa_calendar() {
    let born = |month, day| retiretui_engine::plan::PlanDate(jiff::civil::date(1980, month, day));
    let paid = |birth, age: u8, months: u8| {
        let first = if age == 62 {
            tax::first_claim_month(birth)
        } else {
            tax::attained_month(birth, age)
        };
        let share = tax::claim_year_share(first, 1980 + i16::from(age));
        assert!(
            (share - f64::from(months) / 12.0).abs() < f64::EPSILON,
            "{share} for {months} months"
        );
    };
    // Attained the day before the birthday, paid from that month.
    paid(born(6, 14), 67, 7);
    paid(born(12, 20), 70, 1);
    paid(born(2, 1), 70, 12);
    // 62 must be held throughout the month.
    paid(born(6, 2), 62, 7);
    paid(born(6, 3), 62, 6);
    paid(born(12, 3), 62, 0);
}

#[test]
fn a_claim_at_62_is_early_by_the_months_to_full_retirement_age() {
    let born = |day| retiretui_engine::plan::PlanDate(jiff::civil::date(1964, 6, day));
    let early = |day| {
        let birth = born(day);
        tax::full_retirement_months(birth) - tax::age_months(birth, tax::first_claim_month(birth))
    };
    // Attaining 62 on the 1st of June, June is the first month held
    // throughout; otherwise it is the month after the one attained in.
    assert_eq!(early(2), 60);
    assert_eq!(early(1), 59);
    assert_eq!(early(15), 59);
    assert_eq!(
        tax::age_months(born(15), tax::month_index(2031, 6)),
        67 * 12
    );
    assert_eq!(tax::age_months(born(1), tax::month_index(2031, 5)), 67 * 12);
}

#[test]
fn full_retirement_age_steps_by_birth_year() {
    assert_eq!(tax::full_retirement_months(born_mid(1937)), 65 * 12);
    assert_eq!(tax::full_retirement_months(born_mid(1940)), 65 * 12 + 6);
    assert_eq!(tax::full_retirement_months(born_mid(1943)), 66 * 12);
    assert_eq!(tax::full_retirement_months(born_mid(1954)), 66 * 12);
    assert_eq!(tax::full_retirement_months(born_mid(1957)), 66 * 12 + 6);
    assert_eq!(tax::full_retirement_months(born_mid(1959)), 66 * 12 + 10);
    assert_eq!(tax::full_retirement_months(born_mid(1960)), 67 * 12);
    assert_eq!(tax::full_retirement_months(born_mid(1990)), 67 * 12);
}

#[test]
fn someone_born_on_new_years_day_is_figured_on_the_year_before() {
    let new_years = PlanDate(jiff::civil::date(1960, 1, 1));
    let next_day = PlanDate(jiff::civil::date(1960, 1, 2));
    assert_eq!(tax::benefit_birth_year(new_years), 1959);
    assert_eq!(tax::benefit_birth_year(next_day), 1960);
    assert_eq!(tax::full_retirement_months(new_years), 66 * 12 + 10);
    assert_eq!(tax::full_retirement_months(next_day), 67 * 12);
}
