//! `optimize` CLI behavior tests, driving the built binary.

mod common;

use std::process::Output;

use common::{CLAIMS_PLAN, OPT_PLAN, json_of, retiretui, scratch_dir};

/// `optimize conversions` on `plan` from `k` into `r`, plus `extra`.
fn conversions(plan: &str, extra: &[&str]) -> Output {
    let mut args = vec!["optimize", "conversions", plan, "--from", "k", "--to", "r"];
    args.extend_from_slice(extra);
    retiretui(&args)
}

#[test]
fn optimize_sweeps_and_writes_a_comparable_ladder() {
    let dir = scratch_dir("cli-optimize", "base.toml", &[("opt.toml", OPT_PLAN)]);
    let plan = dir.join("opt.toml");
    let plan = plan.to_str().unwrap();
    let sweep = conversions(plan, &[]);
    assert!(sweep.status.success(), "{sweep:?}");
    let stdout = String::from_utf8(sweep.stdout).unwrap();
    assert!(stdout.contains("baseline"), "{stdout}");
    assert!(stdout.contains("12%"), "{stdout}");
    assert!(stdout.contains("22%"), "{stdout}");

    let ladder = dir.join("ladder.toml");
    let single = conversions(
        plan,
        &["--bracket", "12", "--write", ladder.to_str().unwrap()],
    );
    assert!(single.status.success(), "{single:?}");
    let stdout = String::from_utf8(single.stdout).unwrap();
    assert!(stdout.contains("optimized"), "{stdout}");
    assert!(stdout.contains("2026"), "{stdout}");

    let capped = conversions(
        plan,
        &[
            "--bracket",
            "12",
            "--max-magi",
            "30000",
            "--start-year",
            "2041",
        ],
    );
    assert!(capped.status.success(), "{capped:?}");

    let written = std::fs::read_to_string(&ladder).unwrap();
    assert!(written.contains("\ndate = 2026-01-01\n"), "{written}");
    let ladder = ladder.to_str().unwrap();
    let valid = retiretui(&["validate", ladder]);
    assert!(valid.status.success(), "{valid:?}");
    let compared = retiretui(&["compare", plan, ladder]);
    assert!(compared.status.success(), "{compared:?}");
    let stdout = String::from_utf8(compared.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 3, "{stdout}");
}

#[test]
fn optimize_holds_a_ladder_to_a_gains_rate_of_0_or_15() {
    let dir = scratch_dir("cli-gains-rate", "base.toml", &[("opt.toml", OPT_PLAN)]);
    let plan = dir.join("opt.toml");
    let plan = plan.to_str().unwrap();
    let held = conversions(plan, &["--bracket", "12", "--gains-rate", "0"]);
    assert!(held.status.success(), "{held:?}");
    let refused = conversions(plan, &["--bracket", "12", "--gains-rate", "5"]);
    assert!(!refused.status.success(), "{refused:?}");
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("expected `0` or `15`"), "{stderr}");
}

#[test]
fn optimize_claims_ranks_the_grid_and_writes_the_best() {
    let dir = scratch_dir("cli-claims", "base.toml", &[("claims.toml", CLAIMS_PLAN)]);
    let plan = dir.join("claims.toml");
    let plan = plan.to_str().unwrap();
    let ranked = retiretui(&["optimize", "claims", plan]);
    assert!(ranked.status.success(), "{ranked:?}");
    let stdout = String::from_utf8(ranked.stdout).unwrap();
    let header = stdout.lines().next().unwrap();
    assert!(header.starts_with("rank "), "{stdout}");
    assert!(header.contains(" ss "), "{stdout}");
    assert!(
        stdout.lines().nth(1).unwrap().starts_with("baseline"),
        "{stdout}"
    );
    assert_eq!(
        stdout.lines().count(),
        11,
        "a header, the baseline, nine ages: {stdout}"
    );

    let overlay = dir.join("best.toml");
    let written = retiretui(&[
        "optimize",
        "claims",
        plan,
        "--write",
        overlay.to_str().unwrap(),
    ]);
    assert!(written.status.success(), "{written:?}");
    let text = std::fs::read_to_string(&overlay).unwrap();
    assert!(text.contains("[[income]]\nid = \"ss\"\n"), "{text}");
    let overlay = overlay.to_str().unwrap();
    let valid = retiretui(&["validate", overlay]);
    assert!(valid.status.success(), "{valid:?}");
    let compared = retiretui(&["compare", plan, overlay]);
    assert!(compared.status.success(), "{compared:?}");

    let refused = retiretui(&["optimize", "claims", plan, "--income", "nope"]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("unknown income"), "{stderr}");
}

#[test]
fn optimize_claims_adds_the_benefit_a_record_lacks() {
    let unclaimed = CLAIMS_PLAN.replace(
        "[[income]]\nid = \"ss\"\nkind = \"social-security\"\nowner = \"me\"\nstart = { age = 67, owner = \"me\" }\n",
        "",
    );
    assert!(!unclaimed.contains("social-security"));
    let dir = scratch_dir(
        "cli-claims-added",
        "base.toml",
        &[("claims.toml", &unclaimed)],
    );
    let plan = dir.join("claims.toml");
    let overlay = dir.join("best.toml");
    let written = retiretui(&[
        "optimize",
        "claims",
        plan.to_str().unwrap(),
        "--write",
        overlay.to_str().unwrap(),
    ]);
    assert!(written.status.success(), "{written:?}");
    let text = std::fs::read_to_string(&overlay).unwrap();
    assert!(
        text.contains("id = \"ss-me\"\nkind = \"social-security\"\nowner = \"me\""),
        "{text}"
    );
    let valid = retiretui(&["validate", overlay.to_str().unwrap()]);
    assert!(valid.status.success(), "{valid:?}");
}

#[test]
fn optimize_order_ranks_the_orders_and_writes_the_best() {
    let dir = scratch_dir(
        "cli-order",
        "base.toml",
        &[("opt.toml", OPT_PLAN), ("claims.toml", CLAIMS_PLAN)],
    );
    let plan = dir.join("opt.toml");
    let plan = plan.to_str().unwrap();
    let ranked = retiretui(&["optimize", "order", plan]);
    assert!(ranked.status.success(), "{ranked:?}");
    let stdout = String::from_utf8(ranked.stdout).unwrap();
    let mut lines = stdout.lines();
    let header = lines.next().unwrap();
    assert!(header.starts_with("rank "), "{stdout}");
    assert!(header.contains(" order "), "{stdout}");
    let baseline = lines.next().unwrap();
    assert!(
        baseline.starts_with("baseline  taxable, deferred, roth, hsa"),
        "{stdout}"
    );
    let best = lines.next().unwrap();
    assert!(best.starts_with("1 "), "{stdout}");
    assert!(lines.count() >= 1, "more than one order: {stdout}");

    let overlay = dir.join("best.toml");
    let written = retiretui(&[
        "optimize",
        "order",
        plan,
        "--write",
        overlay.to_str().unwrap(),
    ]);
    assert!(written.status.success(), "{written:?}");
    let text = std::fs::read_to_string(&overlay).unwrap();
    assert!(text.contains("base = \"opt.toml\"\n"), "{text}");
    let overlay = overlay.to_str().unwrap();
    let valid = retiretui(&["validate", overlay]);
    assert!(valid.status.success(), "{valid:?}");
    let compared = retiretui(&["compare", plan, overlay]);
    assert!(compared.status.success(), "{compared:?}");

    let cash_only = dir.join("claims.toml");
    let refused = retiretui(&["optimize", "order", cash_only.to_str().unwrap()]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("nothing to order"), "{stderr}");
}

#[test]
fn optimize_write_requires_a_bracket() {
    let dir = scratch_dir("cli-optimize-req", "base.toml", &[("opt.toml", OPT_PLAN)]);
    let plan = dir.join("opt.toml");
    let refused = conversions(
        plan.to_str().unwrap(),
        &["--write", dir.join("x.toml").to_str().unwrap()],
    );
    assert!(!refused.status.success());
}

/// The names of the fields a JSON object holds, sorted.
fn fields(value: &serde_json::Value) -> Vec<&str> {
    let mut names: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn optimize_json_replies_name_their_fields() {
    let dir = scratch_dir(
        "cli-optimize-json",
        "base.toml",
        &[("opt.toml", OPT_PLAN), ("claims.toml", CLAIMS_PLAN)],
    );
    let opt = dir.join("opt.toml");
    let opt = opt.to_str().unwrap();
    let summary = [
        "final_deferred",
        "final_net_worth",
        "first_unfunded_year",
        "lifetime_conversions",
        "lifetime_medicare",
        "lifetime_taxes",
        "lifetime_unfunded",
        "peak_net_worth",
        "peak_year",
    ];

    let sweep = json_of(&conversions(opt, &["--format", "json"]));
    assert_eq!(fields(&sweep), ["baseline", "brackets"]);
    assert_eq!(fields(&sweep["baseline"]), summary);
    let bracket = &sweep["brackets"][0];
    assert_eq!(
        fields(bracket),
        ["bracket_rate", "optimized", "total_converted"]
    );
    assert_eq!(fields(&bracket["optimized"]), summary);

    let ladder = json_of(&conversions(opt, &["--bracket", "12", "--format", "json"]));
    assert_eq!(
        fields(&ladder),
        ["baseline", "optimized", "steps", "total_converted"]
    );
    assert_eq!(fields(&ladder["steps"][0]), ["amount", "source", "year"]);
    assert_eq!(fields(&ladder["optimized"]), summary);

    let claims = dir.join("claims.toml");
    let claims = json_of(&retiretui(&[
        "optimize",
        "claims",
        claims.to_str().unwrap(),
        "--format",
        "json",
    ]));
    assert_eq!(fields(&claims), ["baseline", "candidates", "incomes"]);
    let candidate = &claims["candidates"][0];
    assert_eq!(fields(candidate), ["claims", "summary"]);
    assert_eq!(fields(&candidate["claims"][0]), ["age", "income", "owner"]);
    assert_eq!(fields(&candidate["summary"]), summary);
}

/// The fixture run through fewer markets, which a search of them is
/// quick over.
fn few_markets() -> String {
    format!("{OPT_PLAN}\n[market.monte_carlo]\ntrials = 100\n")
}

#[test]
fn optimize_spending_finds_both_ceilings_and_writes_the_one_at_the_target() {
    let dir = scratch_dir("cli-spending", "base.toml", &[("opt.toml", &few_markets())]);
    let plan = dir.join("opt.toml");
    let overlay = dir.join("ceiling.toml");
    let (plan, overlay) = (plan.to_str().unwrap(), overlay.to_str().unwrap());
    let found = retiretui(&[
        "optimize",
        "spending",
        plan,
        "--success",
        "0.8",
        "--write",
        overlay,
    ]);
    assert!(found.status.success(), "{found:?}");
    let stdout = String::from_utf8(found.stdout).unwrap();
    let mut lines = stdout.lines();
    let header = lines.next().unwrap();
    let words: Vec<&str> = header.split_whitespace().collect();
    assert!(header.starts_with("held to "), "{stdout}");
    assert_eq!(words[2..5], ["flexible", "change", "success"], "{stdout}");
    let baseline: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(baseline[..2], ["baseline", "40000"], "{stdout}");
    let planned = lines.next().unwrap();
    assert!(planned.starts_with("in its own market  "), "{stdout}");
    let at_target: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(at_target[..4], ["in", "80%", "of", "markets"], "{stdout}");
    let flexible = at_target[4];
    assert!(
        flexible.parse::<i64>().unwrap() < 40_000,
        "the plan runs short: {stdout}"
    );
    assert!(
        (stdout.lines()).any(|line| line.split_whitespace().take(2).eq(["living", "40000"])),
        "{stdout}"
    );
    assert!(
        stdout.trim_end().ends_with(&format!("wrote {overlay}")),
        "{stdout}"
    );

    let text = std::fs::read_to_string(overlay).unwrap();
    assert!(text.contains("id = \"living\"\n"), "{text}");
    assert!(text.contains(&format!("amount = {flexible}\n")), "{text}");
    let valid = retiretui(&["validate", overlay]);
    assert!(valid.status.success(), "{valid:?}");
    let runs = json_of(&retiretui(&["monte-carlo", overlay, "--format", "json"]));
    assert!(runs["success_rate"].as_f64().unwrap() >= 0.8, "{runs}");
}

#[test]
fn optimize_spending_says_at_least_when_capped_and_refuses_what_it_cannot_search() {
    let essential = few_markets().replace("amount = 40000", "amount = 40000\nessential = true");
    let little = few_markets().replace("amount = 40000", "amount = 400");
    let dir = scratch_dir(
        "cli-spending-refused",
        "base.toml",
        &[
            ("opt.toml", &few_markets()),
            ("fixed.toml", &essential),
            ("little.toml", &little),
        ],
    );
    let little = dir.join("little.toml");
    let capped = retiretui(&["optimize", "spending", little.to_str().unwrap()]);
    let stdout = String::from_utf8(capped.stdout).unwrap();
    assert_eq!(stdout.matches("  at least 3200  ").count(), 2, "{stdout}");
    let fixed = dir.join("fixed.toml");
    let refused = retiretui(&["optimize", "spending", fixed.to_str().unwrap()]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("no flexible spending"), "{stderr}");
    let plan = dir.join("opt.toml");
    let no_share = retiretui(&[
        "optimize",
        "spending",
        plan.to_str().unwrap(),
        "--success",
        "2",
    ]);
    assert!(!no_share.status.success());
    let stderr = String::from_utf8(no_share.stderr).unwrap();
    assert!(stderr.contains("success: must be a share"), "{stderr}");
}

#[test]
fn optimize_spending_json_names_its_fields() {
    let dir = scratch_dir(
        "cli-spending-json",
        "base.toml",
        &[("opt.toml", &few_markets())],
    );
    let opt = dir.join("opt.toml");
    let spending = json_of(&retiretui(&[
        "optimize",
        "spending",
        opt.to_str().unwrap(),
        "--format",
        "json",
    ]));
    assert_eq!(
        fields(&spending),
        ["at_target", "baseline", "flexible", "planned", "success"]
    );
    assert_eq!(spending["flexible"], 40_000);
    assert!(spending["success"].as_f64().unwrap() < 0.9, "{spending}");
    for ceiling in [&spending["planned"], &spending["at_target"]] {
        assert_eq!(
            fields(ceiling),
            [
                "expenses",
                "factor",
                "flexible",
                "is_capped",
                "success",
                "summary"
            ]
        );
        assert_eq!(fields(&ceiling["summary"]), fields(&spending["baseline"]));
        assert_eq!(fields(&ceiling["expenses"][0]), ["amount", "id"]);
        assert_eq!(ceiling["expenses"][0]["amount"], ceiling["flexible"]);
        assert_eq!(ceiling["is_capped"], false);
        assert_eq!(ceiling["summary"]["lifetime_unfunded"], 0, "{spending}");
    }
    assert!(
        spending["at_target"]["success"].as_f64().unwrap() >= 0.9,
        "{spending}"
    );
    assert!(
        spending["at_target"]["flexible"].as_i64() < spending["planned"]["flexible"].as_i64(),
        "{spending}"
    );
}

#[test]
fn optimize_order_json_names_its_fields() {
    let dir = scratch_dir("cli-order-json", "base.toml", &[("opt.toml", OPT_PLAN)]);
    let opt = dir.join("opt.toml");
    let order = json_of(&retiretui(&[
        "optimize",
        "order",
        opt.to_str().unwrap(),
        "--format",
        "json",
    ]));
    assert_eq!(fields(&order), ["baseline", "candidates"]);
    let candidate = &order["candidates"][0];
    assert_eq!(fields(candidate), ["order", "summary"]);
    assert_eq!(
        candidate["order"],
        serde_json::json!(["taxable", "deferred", "roth", "hsa"])
    );
    assert_eq!(fields(&candidate["summary"]), fields(&order["baseline"]));
    assert!(order["baseline"]["final_net_worth"].is_i64(), "{order}");
}

#[test]
fn optimize_without_a_source_drains_the_destination_owner_s_deferred_accounts() {
    let dir = scratch_dir("cli-blank-from", "base.toml", &[("opt.toml", OPT_PLAN)]);
    let plan = dir.join("opt.toml");
    let plan = plan.to_str().unwrap();
    let stated = conversions(plan, &["--format", "json"]);
    let blank = retiretui(&[
        "optimize",
        "conversions",
        plan,
        "--to",
        "r",
        "--format",
        "json",
    ]);
    assert!(blank.status.success(), "{blank:?}");
    assert_eq!(blank.stdout, stated.stdout, "`k` is the owner's one");
}

/// One earner whose salary, deferral and retirement travel hang on one
/// event, run through few markets.
const RETIRING: &str = include_str!("../../retiretui_engine/tests/fixtures/retirement-plan.toml");

#[test]
fn optimize_retirement_tables_every_age_and_writes_the_earliest_at_the_target() {
    let dir = scratch_dir("cli-retirement", "base.toml", &[("plan.toml", RETIRING)]);
    let plan = dir.join("plan.toml");
    let overlay = dir.join("retire.toml");
    let (plan, overlay) = (plan.to_str().unwrap(), overlay.to_str().unwrap());
    let found = retiretui(&[
        "optimize",
        "retirement",
        plan,
        "--success",
        "0.8",
        "--write",
        overlay,
    ]);
    assert!(found.status.success(), "{found:?}");
    let stdout = String::from_utf8(found.stdout).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next(),
        Some("Earliest: 67 in the plan's own market, 71 in 80% of markets"),
        "{stdout}"
    );
    let header = lines.nth(1).unwrap();
    assert!(header.starts_with("retire at "), "{stdout}");
    let words: Vec<&str> = header.split_whitespace().collect();
    assert_eq!(words[2..4], ["lasts", "success"], "{stdout}");
    assert!(lines.next().unwrap().starts_with("plan (60) "), "{stdout}");
    let ages: Vec<&str> = (stdout.lines())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|first| first.parse::<u8>().is_ok())
        .collect();
    assert_eq!(ages.first(), Some(&"50"), "{stdout}");
    assert_eq!(ages.last(), Some(&"75"), "{stdout}");
    assert!(
        stdout.trim_end().ends_with(&format!("wrote {overlay}")),
        "{stdout}"
    );

    let text = std::fs::read_to_string(overlay).unwrap();
    assert!(text.contains("id = \"retire\"\n"), "{text}");
    assert!(text.contains("age = 71\n"), "{text}");
    let valid = retiretui(&["validate", overlay]);
    assert!(valid.status.success(), "{valid:?}");
}

#[test]
fn optimize_retirement_json_names_its_fields_and_refuses_whom_it_cannot_move() {
    let dir = scratch_dir(
        "cli-retirement-json",
        "base.toml",
        &[("plan.toml", RETIRING)],
    );
    let plan = dir.join("plan.toml");
    let plan = plan.to_str().unwrap();
    let reply = json_of(&retiretui(&[
        "optimize",
        "retirement",
        plan,
        "--format",
        "json",
    ]));
    assert_eq!(
        fields(&reply),
        [
            "ages",
            "baseline",
            "current",
            "earliest_at_target",
            "earliest_lasting",
            "event",
            "lasts",
            "others",
            "owner",
            "success",
            "target"
        ]
    );
    assert_eq!(reply["owner"], "me", "the first person with a salary");
    assert_eq!(reply["current"], 60);
    let age = &reply["ages"][0];
    assert_eq!(fields(age), ["age", "lasts", "success", "summary"]);
    assert_eq!(age["age"], 50);

    let refused = retiretui(&["optimize", "retirement", plan, "--person", "nobody"]);
    assert!(!refused.status.success());
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(said.contains("no one in the plan is `nobody`"), "{said}");
}
