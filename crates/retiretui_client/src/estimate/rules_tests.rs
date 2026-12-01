//! The edits the page makes to the user's patterns file.

use retiretui_engine::estimate::{Category, Patterns};
use toml::Table;

use super::{Change, Record, To};

#[test]
fn a_change_is_made_to_the_users_patterns_as_they_wrote_them() {
    let named = Change::Name {
        payee: "AL'S \"PLACE\"".to_owned(),
        to: To::Category(Category::Dining),
    };
    let file = "# mine\n[[patterns]]\nmatch = \"SAFEWAY\"\ncategory = \"groceries\"\n";
    let text = named.applied(file).unwrap();
    assert!(text.starts_with(file), "{text}");
    let written: Table = text.parse().unwrap();
    assert_eq!(
        written["patterns"][1]["is"].as_str(),
        Some("AL'S \"PLACE\""),
        "{text}"
    );

    let merge = |payee: &str| Change::Merge {
        payee: payee.to_owned(),
        name: "Acme".to_owned(),
    };
    let text = merge("ACME HELP").applied("").unwrap();
    let text = merge("ACME SHOP").applied(&text).unwrap();
    assert_eq!(text.matches("name = ").count(), 1, "{text}");
    let mut patterns = Patterns::default();
    patterns.add("test.toml", &text).unwrap();
    assert_eq!(patterns.name_of("ACME SHOP"), "Acme");

    let inline = "patterns = [{ match = \"X\", category = \"pets\" }]\n";
    let text = named.applied(inline).unwrap();
    assert!(text.contains("{ is = "), "kept inline: {text}");
    assert!(named.applied("patterns = 3").is_err());
}

#[test]
fn an_ignore_the_page_wrote_is_taken_back_and_a_hand_written_one_is_not() {
    let record = Record {
        payee: "SOMEONE".to_owned(),
        on: retiretui_engine::plan::PlanDate(jiff::civil::date(2026, 10, 3)),
        spent: retiretui_engine::estimate::Cents(3010),
    };
    let ignored = Change::IgnoreRecord(record.clone()).applied("").unwrap();
    assert!(ignored.contains("spent = [30.1, 30.1]"), "{ignored}");
    let counted = Change::Unignore(record.clone()).applied(&ignored).unwrap();
    assert!(!counted.contains("ignore"), "{counted}");
    let payee = Change::IgnorePayee {
        payee: "someone".to_owned(),
    };
    let counted = Change::Unignore(record.clone())
        .applied(&payee.applied("").unwrap())
        .unwrap();
    assert!(!counted.contains("ignore"), "the payee's, else: {counted}");
    let by_hand = "[[patterns]]\nmatch = \"SOME\"\nignore = true\n";
    assert!(Change::Unignore(record).applied(by_hand).is_err());
}

#[test]
fn the_pages_ignore_is_taken_back_however_its_values_are_written() {
    let record = Record {
        payee: "SOMEONE".to_owned(),
        on: retiretui_engine::plan::PlanDate(jiff::civil::date(2026, 10, 3)),
        spent: retiretui_engine::estimate::Cents(3010),
    };
    let rule = |payee: &str, spent: &str, more: &str| {
        format!(
            "[[patterns]]\nis = {payee}\non = 2026-10-03\nspent = {spent}\n{more}ignore = true\n"
        )
    };
    for rewritten in [
        rule("\"SOMEONE\"", "[30.10, 30.10]", ""),
        rule("'someone'", "[ 30.1,30.1 ]", ""),
    ] {
        let counted = Change::Unignore(record.clone()).applied(&rewritten);
        assert!(
            counted.is_ok_and(|text| !text.contains("ignore")),
            "{rewritten}"
        );
    }
    let whole = Record {
        spent: retiretui_engine::estimate::Cents(3000),
        ..record.clone()
    };
    let rewritten = rule("\"SOMEONE\"", "[30, 30]", "");
    assert!(
        Change::Unignore(whole).applied(&rewritten).is_ok(),
        "{rewritten}"
    );
    for by_hand in [
        rule("\"SOMEONE\"", "[30.1, 30.1]", "export = \"chase\"\n"),
        rule("\"SOMEONE\"", "[25, 35]", ""),
    ] {
        assert!(
            Change::Unignore(record.clone()).applied(&by_hand).is_err(),
            "{by_hand}"
        );
    }
}

/// Two payees merged under one name.
const ZED: &str = "[[payees]]\nname = \"Zed\"\none_of = [\"ZZQ HELP\", \"ZZQ SHOP\"]\n";

/// A category for all of `payee`, and one of its records ignored.
fn rules_of(payee: &str) -> String {
    format!(
        "[[patterns]]\nis = \"{payee}\"\ncategory = \"travel\"\n\n[[patterns]]\nis = \"{payee}\"\non = 2026-10-03\nspent = [30.1, 30.1]\nignore = true\n"
    )
}

fn merge(payee: &str, name: &str) -> Change {
    Change::Merge {
        payee: payee.to_owned(),
        name: name.to_owned(),
    }
}

fn read(text: &str) -> Patterns {
    let mut patterns = Patterns::default();
    patterns.add("test.toml", text).unwrap();
    patterns
}

/// The `is` of each of the file's patterns.
fn keyed(text: &str) -> Vec<String> {
    let written: Table = text.parse().unwrap();
    let rules = written.get("patterns").and_then(toml::Value::as_array);
    (rules.into_iter().flatten())
        .map(|rule| rule["is"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_merges_name_is_renamed_in_place() {
    let text = merge("Zed", "Zed Co").applied(ZED).unwrap();
    assert_eq!(read(&text).name_of("ZZQ HELP"), "Zed Co", "{text}");
    assert_eq!(text.matches("name = ").count(), 1, "{text}");
    let by_words = "[[payees]]\nname = \"Zed\"\nmatch = \"ZZQ\"\n";
    let text = merge("Zed", "Zed Co").applied(by_words).unwrap();
    assert_eq!(read(&text).name_of("ZZQ SHOP"), "Zed Co", "{text}");
}

#[test]
fn the_rules_written_by_a_payees_name_follow_it() {
    let text = (merge("Zed", "Zed Co").applied(&format!("{ZED}\n{}", rules_of("Zed")))).unwrap();
    assert_eq!(keyed(&text), ["Zed Co", "Zed Co"], "{text}");
    let text = merge("ZZQ SOL", "Sol")
        .applied(&rules_of("ZZQ SOL"))
        .unwrap();
    assert_eq!(keyed(&text), ["Sol", "Sol"], "{text}");
    let spaced = "patterns = [{ is = \"ZZQ SOL\", category = \"pets\" }]\n";
    let text = merge("ZZQ SOL", "Sol").applied(spaced).unwrap();
    assert!(
        text.starts_with("patterns = [{ is = \"Sol\", category"),
        "{text}"
    );
    let text = merge("ACME", "Acme").applied(&rules_of("ACME")).unwrap();
    assert_eq!(keyed(&text), ["ACME", "ACME"], "another case: {text}");
}

#[test]
fn a_payee_joining_a_name_that_lists_others_is_sorted_as_they_are() {
    let text =
        (merge("ZZQ PET", "Zed").applied(&format!("{ZED}\n{}", rules_of("ZZQ PET")))).unwrap();
    assert_eq!(keyed(&text), ["Zed"], "{text}");
    assert!(
        text.contains("on = 2026-10-03"),
        "its record stays ignored: {text}"
    );
    let theirs = "[[patterns]]\nis = \"SAFEWAY\"\ncategory = \"groceries\"\n";
    let text = (merge("ZZQ PET", "Safeway").applied(&format!("{theirs}\n{}", rules_of("ZZQ PET"))))
        .unwrap();
    assert_eq!(keyed(&text), ["SAFEWAY", "Safeway"], "{text}");
}
