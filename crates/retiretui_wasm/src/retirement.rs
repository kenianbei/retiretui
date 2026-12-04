//! The Retirement Date tool for a page: each age one person could retire
//! at, in both dollar bases, beside who retires and the target the draft
//! holds, and the chosen age taken into the draft or written as a scenario.

use retiretui_client::forms::Form;
use retiretui_client::forms::details::{self, ReadRow};
use retiretui_client::forms::edit::Entry;
use retiretui_client::present::MoneyForm;
use retiretui_client::searches::page_refusal;
use retiretui_client::searches::retirement::{
    ABOUT, Answers, FIELDS, Found, NOTHING_SEARCHED, answers_in, option_columns, search, taken,
};
use retiretui_engine::market::{History, Progress};
use retiretui_engine::optimize::{RetirementAge, apply_retirement};
use retiretui_engine::plan::{Plan, overlay_of};
use serde::Serialize;
use wasm_bindgen::prelude::{JsError, JsValue, wasm_bindgen};

use crate::document::Document;
use crate::edits::JsEditor;
use crate::searches::gated;
use crate::{Bases, JsDocument, refused, reply, tables, to_js};

static FORM: Form = Form::tool::<Answers>("Search", FIELDS);

/// Retiring at one age.
#[derive(Serialize, Debug)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RetirementOption {
    /// The whole age, which the address holds it by.
    pub age: u8,
    /// Its row: the age, whether it lasts, its success, what it ends with
    /// against the plan, and the plan's figures at it.
    pub figures: Bases<Vec<String>>,
    /// What is asked before it is taken into the plan searched.
    pub question: String,
}

/// Every age tried, beside the plan as it stands.
#[derive(Serialize, Debug)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RetirementOptions {
    /// The age, whether it lasts, its success, against the plan, then each
    /// figure.
    pub columns: Vec<&'static str>,
    /// The plan's own row as it stands.
    pub baseline: Bases<Vec<String>>,
    /// Every age tried, youngest first.
    pub options: Vec<RetirementOption>,
    /// The age highlighted where the address names none: the earliest at
    /// the target, else the earliest lasting, else the first.
    pub leading: u8,
    /// The earliest ages, in a line.
    pub headline: String,
    /// Who retires with the person searched, where anyone does.
    pub note: Option<String>,
    /// The event moved, as a take or a scenario names it.
    pub event: String,
    /// The person whose age it is set to.
    pub owner: String,
}

impl RetirementOptions {
    fn new(plan: &Plan, found: &Found) -> Self {
        let ages = &found.search.ages;
        let option = |tried: &RetirementAge| RetirementOption {
            age: tried.age,
            figures: Bases::of(|nominal| found.cells(tried, !nominal, MoneyForm::Full)),
            question: found.take_question(tried, plan),
        };
        Self {
            columns: option_columns(),
            baseline: Bases::of(|nominal| found.plan_cells(!nominal, MoneyForm::Full)),
            options: ages.iter().map(option).collect(),
            leading: ages.get(found.leading()).map_or(0, |it| it.age),
            headline: found.headline(),
            note: found.note(plan),
            event: found.search.event.clone(),
            owner: found.search.owner.clone(),
        }
    }
}

/// Each age `person` could retire at in `text`, a plan, held to `success`
/// of its random markets.
///
/// # Errors
///
/// Where the plan does not pass the gate, or the search refuses it.
pub fn retirement(text: &str, person: &str, success: f64) -> Result<RetirementOptions, String> {
    let plan = gated(text)?;
    let history = History::embedded();
    let asked = (person, success);
    let found =
        search(&plan, tables(), history, asked, &Progress::default()).map_err(page_refusal)?;
    Ok(RetirementOptions::new(&plan, &found))
}

/// What the Retirement Date tool says of itself.
#[derive(Serialize, Debug)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RetirementWords {
    /// What the tool is for, in a line.
    pub about: &'static str,
    /// Before anything is searched.
    pub nothing_searched: &'static str,
}

impl Document {
    /// Who retires and the target share open in their form.
    #[must_use]
    pub fn retirement_form(&self) -> Entry {
        Entry::open(FORM, self.draft(), Some(0))
    }

    /// Holds what `editor` was given as who retires and the target, beside
    /// the plan and outside its history.
    ///
    /// # Errors
    ///
    /// Why they were not held, in the form's words.
    pub fn apply_retirement_form(&mut self, editor: &mut Entry) -> Result<(), String> {
        self.hold(editor)
    }

    /// Who a search retires and the target share it is handed.
    #[must_use]
    pub fn retirement_answers(&self) -> (String, f64) {
        let draft = self.draft();
        answers_in(&draft.plan, draft.answers::<Answers>())
    }

    /// Who retires and the target read out, each label beside what it
    /// holds.
    #[must_use]
    pub fn retirement_read(&self) -> Vec<ReadRow> {
        let answers = self.draft().answers::<Answers>();
        details::rows(&FORM, &answers, &self.draft().plan)
    }

    /// Takes retiring `owner` at `age`, moving `event`, into the draft as
    /// one step of history, answering what was taken.
    ///
    /// # Errors
    ///
    /// Where the plan holds no such event or person, or the draft is
    /// read-only.
    pub fn take_retirement(&mut self, event: &str, owner: &str, age: u8) -> Result<String, String> {
        held(&self.draft().plan, event, owner)?;
        self.step(|plan| {
            apply_retirement(plan, event, owner, age);
            Ok(taken(plan.person_name(owner), age))
        })
    }

    /// Retiring `owner` at `age`, moving `event`, as a scenario to be
    /// written at `out`, its `base` the document's file.
    ///
    /// # Errors
    ///
    /// Where the plan holds no such event or person, the draft has unsaved
    /// edits, `out` is a file the document was resolved from, or the
    /// scenario does not serialize.
    pub fn retirement_scenario(
        &self,
        out: &str,
        (event, owner, age): (&str, &str, u8),
    ) -> Result<String, String> {
        held(&self.draft().plan, event, owner)?;
        let base = self.scenario_base(out)?;
        overlay_of(&base, &self.draft().plan, |plan| {
            apply_retirement(plan, event, owner, age);
        })
        .map_err(|error| error.to_string())
    }
}

/// Refuses an event or person `plan` does not hold: what a page hands
/// across is any text at all.
fn held(plan: &Plan, event: &str, owner: &str) -> Result<(), String> {
    if !plan.events.iter().any(|it| it.id == event) {
        return Err(format!("the plan has no event `{event}`"));
    }
    if plan.person(owner).is_none() {
        return Err(format!("no one in the plan is `{owner}`"));
    }
    Ok(())
}

#[wasm_bindgen(js_class = Document)]
impl JsDocument {
    /// Who retires and the Retirement Date target open in their form.
    #[wasm_bindgen(js_name = retirementForm)]
    #[must_use]
    pub fn retirement_form(&self) -> JsEditor {
        JsEditor(self.0.retirement_form())
    }

    /// Holds what `editor` was given as who retires and the target,
    /// outside the draft's history.
    ///
    /// # Errors
    ///
    /// Why they were not held, in the form's words.
    #[wasm_bindgen(js_name = applyRetirementForm)]
    pub fn apply_retirement_form(&mut self, editor: &mut JsEditor) -> Result<(), JsError> {
        self.0.apply_retirement_form(&mut editor.0).map_err(refused)
    }

    /// The person a retirement search is handed.
    #[wasm_bindgen(getter, js_name = retirementPerson)]
    #[must_use]
    pub fn retirement_person(&self) -> String {
        self.0.retirement_answers().0
    }

    /// The target share a retirement search is handed.
    #[wasm_bindgen(getter, js_name = retirementShare)]
    #[must_use]
    pub fn retirement_share(&self) -> f64 {
        self.0.retirement_answers().1
    }

    /// Who retires and the target read out: each label beside what it
    /// holds.
    ///
    /// # Errors
    ///
    /// Where the rows do not convert.
    #[wasm_bindgen(js_name = retirementRead, unchecked_return_type = "ReadRow[]")]
    pub fn retirement_read(&self) -> Result<JsValue, JsError> {
        to_js(&self.0.retirement_read())
    }

    /// Takes retiring `owner` at `age`, moving `event`, into the draft as
    /// one step of history, answering what was taken.
    ///
    /// # Errors
    ///
    /// Where the plan holds no such event or person, or the draft is
    /// read-only.
    #[wasm_bindgen(js_name = takeRetirement)]
    pub fn take_retirement(
        &mut self,
        event: &str,
        owner: &str,
        age: u8,
    ) -> Result<String, JsError> {
        self.0.take_retirement(event, owner, age).map_err(refused)
    }

    /// Retiring `owner` at `age`, moving `event`, as a scenario to be
    /// written at `out`, its `base` the document's file.
    ///
    /// # Errors
    ///
    /// Where the plan holds no such event or person, the draft has unsaved
    /// edits, `out` is a file the document was made from, or the scenario
    /// does not serialize.
    #[wasm_bindgen(js_name = retirementScenario)]
    pub fn retirement_scenario(
        &self,
        out: &str,
        event: &str,
        owner: &str,
        age: u8,
    ) -> Result<String, JsError> {
        self.0
            .retirement_scenario(out, (event, owner, age))
            .map_err(refused)
    }
}

/// What the Retirement Date tool says of itself.
///
/// # Errors
///
/// Where the words do not convert.
#[wasm_bindgen(js_name = retirementWords, unchecked_return_type = "RetirementWords")]
pub fn retirement_words() -> Result<JsValue, JsError> {
    to_js(&RetirementWords {
        about: ABOUT,
        nothing_searched: NOTHING_SEARCHED,
    })
}

/// Each age `person` could retire at in `plan`, held to `success` of its
/// random markets.
///
/// # Errors
///
/// Where the plan does not pass the gate, or the search refuses it.
#[wasm_bindgen(js_name = retirement, unchecked_return_type = "RetirementOptions")]
pub fn js_retirement(plan: &str, person: &str, success: f64) -> Result<JsValue, JsError> {
    reply(retirement(plan, person, success))
}

#[cfg(test)]
mod tests {
    use retiretui_client::files::OVERLAY_SAVE_FIRST;
    use retiretui_client::setup::examples::named;

    use super::*;

    /// The couple run through fewer markets, which a search of them is
    /// quick over.
    fn example() -> String {
        let text = named("mid-career-couple.toml").expect("the example").2;
        format!("{text}\n[market.monte_carlo]\ntrials = 40\n")
    }

    fn opened() -> Document {
        let mut read = |_: &std::path::Path| Ok(example());
        Document::open("/plan.toml", &mut read).expect("opens")
    }

    #[test]
    fn each_age_is_keyed_and_tabled_and_asked_about_in_words() {
        let reply = retirement(&example(), "priya", 0.9).expect("searches");
        assert_eq!(reply.columns.len(), reply.baseline.today.len());
        assert_eq!(
            (reply.event.as_str(), reply.owner.as_str()),
            ("retire-priya", "priya")
        );
        let first = &reply.options[0];
        assert_eq!(first.figures.today.len(), reply.columns.len());
        assert_eq!(first.figures.today[0], first.age.to_string());
        assert!(
            first
                .question
                .starts_with(&format!("Retire Priya at {}?", first.age))
        );
        assert!(
            reply.headline.starts_with("Earliest: "),
            "{}",
            reply.headline
        );
        assert!(reply.options.iter().any(|it| it.age == reply.leading));
        assert!(retirement(&example(), "nobody", 0.9).is_err());
    }

    #[test]
    fn who_retires_and_the_target_are_held_beside_the_draft_and_read_out() {
        let mut document = opened();
        assert_eq!(document.retirement_answers(), ("priya".to_owned(), 0.9));
        let mut editor = document.retirement_form();
        editor.set("person", None, "marcus").expect("a field");
        editor.set("success", None, "75%").expect("a field");
        document.apply_retirement_form(&mut editor).expect("held");
        assert_eq!(document.retirement_answers(), ("marcus".to_owned(), 0.75));
        assert!(!document.draft().is_dirty() && !document.draft().can_undo());
        let read = document.retirement_read();
        assert_eq!(read[0].label, "Who retires");
    }

    #[test]
    fn an_age_is_taken_as_one_step_and_written_only_over_the_saved_file() {
        let mut document = opened();
        let said = document
            .take_retirement("retire-priya", "priya", 58)
            .expect("taken");
        assert_eq!(said, "Priya now retires at 58");
        let event = &document.draft().plan.events[0];
        assert_eq!(
            (event.trigger.age, event.trigger.owner.as_deref()),
            (Some(58), Some("priya"))
        );
        assert!(document.draft().can_undo());
        assert!(document.take_retirement("no-such", "priya", 58).is_err());
        assert!(
            document
                .take_retirement("retire-priya", "nobody", 58)
                .is_err()
        );
        let asked = ("retire-priya", "priya", 58);
        assert_eq!(
            document.retirement_scenario("/retire.toml", asked),
            Err(OVERLAY_SAVE_FIRST.to_owned())
        );
        document.save(&mut |_| Ok(())).expect("saved");
        let scenario = document
            .retirement_scenario("/retire.toml", ("retire-priya", "priya", 57))
            .expect("written");
        assert!(scenario.contains("base = \"plan.toml\""), "{scenario}");
        assert!(scenario.contains("id = \"retire-priya\""), "{scenario}");
        assert!(document.undo());
    }
}
