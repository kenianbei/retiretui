// Checks the JavaScript edge of a `wasm-pack build --target nodejs` in pkg/.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import wasm from "./pkg/retiretui_wasm.js";

const {
  Document,
  NewPlan,
  bandWords,
  baseOf,
  claimWords,
  claims,
  compactMoney,
  compareHeaders,
  compareWords,
  examples,
  historical,
  ladders,
  marketWords,
  monteCarlo,
  orderWords,
  orders,
  rebased,
  retirement,
  retirementWords,
  setupSteps,
  statementPage,
  sortPressed,
  spending,
  spendingWords,
  validate,
  version,
  viewWords,
  yearAmong,
} = wasm;

const [starter] = examples();
const files = new Map([["/plans/starter.toml", starter.text]]);
const read = (path) => {
  if (!files.has(path)) throw new Error(`no file at ${path}`);
  return files.get(path);
};

const document = Document.open("/plans/starter.toml", read);
assert.deepEqual(document.issues(), []);
assert.equal(document.isReadOnly, false);
const [first] = document.projection().years;
assert.equal(typeof first.year, "number");
assert.equal(document.actions(first.year).year, first.year);
assert.equal(document.yearAt(null, first.year - 1), first.year);
assert.equal(document.yearAt(first.year + 2, first.year), first.year + 2);

const ledger = document.ledger(false);
assert.deepEqual(ledger.text_headers, ["Year", "Age"]);
assert.equal(ledger.rows[0].figures.length, ledger.figure_headers.length);
assert.equal(
  document.ledger(false, undefined, "tax").figure_headers[ledger.leading],
  "MAGI",
);
const detail = document.ledgerYear(first.year, true);
assert.ok(detail.flows.length > 0);
assert.equal(detail.money_in.total.amount, detail.money_out.total.amount);
assert.ok(detail.worked_from[0].label.startsWith("To top of "));
assert.ok(ledger.rows.some(({ marks }) => marks.is_milestone));
assert.throws(() => document.ledgerYear(first.year - 99, true));
const chart = document.chart("balances", true);
assert.equal(chart.stacked[0].label, "taxable");
assert.equal(chart.stacked[0].points.length, ledger.rows.length);
assert.deepEqual(
  document.chart("income-taxes", true).lines.map(({ label }) => label),
  ["Income", "Taxes"],
);
assert.throws(() => document.chart("pie", true));
assert.equal(bandWords().outer.label, "10th to 90th");
assert.equal(compactMoney(1234567), "$1.23M");
assert.equal(detail.title, `To do in ${first.year}`);
assert.equal(detail.ages, "Sam turns 30");
assert.equal(detail.so_far_title, "So far · future dollars");
assert.equal(detail.so_far[0].label, "Taxes");

const accounts = document.table("accounts", sortPressed(sortPressed(null, 0), 0));
assert.ok(accounts.rows.length > 0);
assert.equal(accounts.columns.length, accounts.rows[0].cells.length);
assert.ok(document.readOut("settings", 0).length > 0);
assert.throws(() => document.table("settings", null), /not a table/);
const counts = document.itemCounts();
assert.equal(counts.length, wasm.domains().length);
assert.equal(counts[0], accounts.rows.length);
assert.ok(counts.includes(null));

const editor = document.edit("accounts", 0);
const name = editor.view(document).find((field) => field.key === "name");
assert.equal(name.control, "text");
editor.set("name", undefined, "Renamed");
assert.equal(editor.isDirty, true);
assert.equal(document.apply(editor), 0);
assert.equal(document.canUndo, true);
let saved = "";
document.save((text) => {
  saved = text;
});
assert.match(saved, /Renamed/);
assert.equal(document.isDirty, false);
assert.equal(document.undo(), true);
assert.throws(() => editor.set("nothing", undefined, "1"), /no field/);
assert.throws(() => document.edit("accounts", 99), /no item/);
assert.deepEqual(sortPressed(null, 1), { column: 1, is_descending: false });

const plan = document.planText();
assert.deepEqual(validate(plan), []);
const starts = historical(plan);
assert.ok(starts.runs.length > 1);
assert.equal(starts.by_year, null);
const markets = monteCarlo(plan);
assert.deepEqual(
  markets.runs.map(({ key }) => key),
  ["planned", "p90", "p75", "p50", "p25", "p10", "worst"],
);
assert.ok(marketWords().nothing_searched.length > 0);
const worst = markets.runs.at(-1).market;
const replayed = document.ledger(false, worst);
assert.equal(replayed.rows.length, ledger.rows.length);
assert.notDeepEqual(replayed.rows, ledger.rows);
const replayedYear = document.ledgerYear(first.year, false, starts.runs[1].market);
assert.equal(replayedYear.worked_from[0].label, "MAGI");
assert.match(replayedYear.title, /^To do in \d{4} · retiring in \d{4}$/);
assert.match(document.marketSaid(worst), /^random market \d+$/);
assert.throws(() => document.ledger(false, "p10"), /no market is called p10/);

assert.throws(() => Document.open("/plans/gone.toml", read), {
  headline: "gone.toml could not be read",
  written: null,
});

const steps = setupSteps();
assert.deepEqual(
  steps.map((step) => step.slug),
  ["household", "you", "partner"],
);
const answering = new NewPlan(null, first.year);
answering.set("filing", undefined, "single");
answering.set("name", undefined, "Jordan");
const shown = answering.view().map((field) => field.key);
assert.ok(shown.includes("name") && !shown.includes("partner_name"));
const resumed = new NewPlan(answering.answers, first.year);
assert.equal(resumed.answers, answering.answers);
const made = resumed.create();
assert.equal(made.name, "Jordan");
assert.deepEqual(validate(made.text), []);

const statement = readFileSync(
  new URL("../retiretui_engine/tests/fixtures/statement.xml", import.meta.url),
  "utf8",
);
const [sam] = document.table("people", null).rows;
assert.throws(() => document.importEarnings(0, sam.known, statement), /was born/);
files.set("/plans/born.toml", made.text.replace(/birth = \S+/, "birth = 1975-06-14"));
const born = Document.open("/plans/born.toml", read);
const [jordan] = born.table("people", null).rows;
assert.match(born.importEarnings(0, jordan.known, statement), /recorded 3 years of earnings/);
assert.equal(born.canUndo, true);
assert.equal(statementPage(), "people");

const early = examples().find((each) => each.file === "early-retiree.toml");
files.set("/plans/early.toml", early.text);
const converting = Document.open("/plans/early.toml", read);
const constraints = converting.constraints();
constraints.set("bracket", undefined, "12");
converting.applyConstraints(constraints);
assert.equal(converting.canUndo, false);
const found = ladders(
  converting.planText(),
  converting.constraintsText,
  converting.destination,
);
assert.deepEqual(
  found.brackets.map((bracket) => bracket.label),
  ["12%"],
);
const [ladder] = found.brackets;
assert.match(converting.takeLadder(found.destination, ladder.steps), /took \d+ conversion/);
assert.equal(converting.canUndo, true);
assert.throws(
  () =>
    converting.ladderScenario(
      "/plans/early-ladder.toml",
      found.destination,
      ladder.steps,
    ),
  /save first/,
);
converting.save(() => {});
assert.match(
  converting.ladderScenario(
    "/plans/early-ladder.toml",
    found.destination,
    ladder.steps,
  ),
  /base = "early.toml"/,
);
assert.ok(converting.constraintsRead().some(({ label }) => label === "Fill bracket"));

const unladdered = Document.open("/plans/early.toml", read);
files.set(
  "/plans/early-ladder.toml",
  unladdered.ladderScenario("/plans/early-ladder.toml", found.destination, ladder.steps),
);
const laddered = Document.open("/plans/early-ladder.toml", read);
const words = compareWords();
assert.equal(words.metrics[0].key, "net-worth");
const [from, to] = unladdered.years();
const view = { nominal: false, metric: "taxes", year: yearAmong(null, from, [from, to], [from, to]) };
const headers = compareHeaders("taxes", view.year);
assert.equal(headers[4], `Taxes ${view.year}`);
const rate = { kind: "rate", rate: 0.9 };
assert.equal(laddered.planFigures(view, rate).length, headers.length - 1);
assert.equal(laddered.planFiguresAgainst(view, rate, unladdered, rate)[2], "same");
assert.ok(laddered.byYearAgainst(view, unladdered).some(({ amount }) => amount !== 0));
assert.equal(unladdered.byYear(view)[0].year, from);
assert.ok(laddered.changesFrom(unladdered).some((line) => line.startsWith("Conversions")));
assert.deepEqual(unladdered.changesFrom(unladdered), []);
assert.ok(!converting.constraintsText.includes(found.destination));
assert.equal(converting.rothOwners()[0].destination, found.destination);

files.set("/plans/claiming.toml", starter.text);
const claiming = Document.open("/plans/claiming.toml", read);
const [person] = claiming.people([]);
assert.equal(person.cells.length, claimWords().people_columns.length);
assert.ok(person.actions.some(({ action }) => action === "import"));
const options = claims(claiming.planText(), []);
const [best] = options.options;
assert.equal(best.key, best.claims.map(({ age }) => age).join("-"));
assert.match(claiming.takeClaims(best.claims, options.added), /^claimed /);
assert.throws(
  () => claiming.claimsScenario("/plans/claimed.toml", best.claims, options.added),
  /save first/,
);
claiming.save(() => {});
assert.match(
  claiming.claimsScenario("/plans/claimed.toml", best.claims, options.added),
  /base = "claiming.toml"/,
);
const removal = person.actions.find(({ action }) => action === "remove-benefit");
assert.match(removal.question, /^Remove /);
assert.match(claiming.act("remove-benefit", 0, person.id), /^removed /);
assert.throws(() => claims(claiming.planText(), [person.id]));

files.set("/plans/ordering.toml", starter.text);
const ordering = Document.open("/plans/ordering.toml", read);
const ranked = orders(ordering.planText());
assert.equal(ranked.columns[1], orderWords().against_plan);
assert.equal(ranked.better.today, "Withdrawal order as planned is best");
const [planned, another] = ranked.options;
assert.equal(another.key, another.order.join("-"));
assert.match(another.question, /^Withdraw in this order\? /);
assert.match(ordering.takeOrder(another.order), /^now withdrawing in the order /);
assert.throws(() => ordering.orderScenario("/plans/ordered.toml", another.order), /save first/);
ordering.save(() => {});
assert.equal(
  ordering.orderScenario("/plans/ordered.toml", another.order),
  'base = "ordering.toml"\nschema = 1\n',
);
assert.match(
  ordering.orderScenario("/plans/ordered.toml", planned.order),
  /^base = "ordering.toml"\n[^]*\[plan\]\nwithdrawal_order = \[/,
);
assert.throws(() => ordering.takeOrder(["cash"]));

files.set("/plans/spending.toml", `${starter.text}\n[market.monte_carlo]\ntrials = 20\n`);
const spent = Document.open("/plans/spending.toml", read);
assert.equal(spent.targetShare, 0.9);
const target = spent.target();
target.set("success", undefined, "80%");
spent.applyTarget(target);
assert.equal(spent.targetShare, 0.8);
assert.equal(spent.targetRead()[0].text, "80%");
const ceilings = spending(spent.planText(), spent.targetShare);
assert.deepEqual(
  ceilings.options.map(({ key, held_to }) => [key, held_to]),
  [
    ["planned", "In its own market"],
    ["target", "In 80% of markets"],
  ],
);
assert.equal(spendingWords().item_columns.length, 3);
const [, atTarget] = ceilings.options;
assert.ok(atTarget.factor > 0 && atTarget.items.length > 0);
assert.match(atTarget.question, /^Set flexible spending to \$/);
assert.match(spent.takeSpending(atTarget.factor), /^flexible spending is now \$/);
assert.throws(() => spent.spendingScenario("/plans/ceiling.toml", atTarget.factor), /save first/);
spent.save(() => {});
assert.match(
  spent.spendingScenario("/plans/ceiling.toml", atTarget.factor),
  /^base = "spending.toml"\n[^]*\[\[expenses\]\]\namount = /,
);
assert.throws(() => spent.takeSpending(Number.NaN), /factor/);
assert.throws(() => spending(spent.planText(), 2), /share/);

files.set("/plans/retiring.toml", `${starter.text}\n[market.monte_carlo]\ntrials = 20\n`);
const retiring = Document.open("/plans/retiring.toml", read);
assert.equal(retiring.retirementPerson, "sam");
assert.equal(retiring.retirementShare, 0.9);
const asked = retiring.retirementForm();
asked.set("success", undefined, "80%");
retiring.applyRetirementForm(asked);
assert.equal(retiring.retirementShare, 0.8);
assert.equal(retiring.retirementRead()[0].label, "Who retires");
const ages = retirement(retiring.planText(), retiring.retirementPerson, retiring.retirementShare);
assert.equal(ages.options[0].age, 30);
assert.equal(ages.options.at(-1).age, 75);
assert.equal(ages.event, "retire");
assert.ok(ages.options.some(({ age }) => age === ages.leading));
assert.match(retirementWords().about, /^Each age you could retire at/);
const [youngest] = ages.options;
assert.match(youngest.question, /^Retire Sam at 30\?/);
assert.equal(retiring.takeRetirement(ages.event, ages.owner, 60), "Sam now retires at 60");
assert.throws(() => retiring.takeRetirement("no-such", ages.owner, 60), /no event/);
assert.throws(
  () => retiring.retirementScenario("/plans/retire.toml", ages.event, ages.owner, 58),
  /save first/,
);
retiring.save(() => {});
assert.match(
  retiring.retirementScenario("/plans/retire.toml", ages.event, ages.owner, 58),
  /^base = "retiring.toml"\n[^]*\[\[events\]\]\nid = "retire"/,
);

const scenario = files.get("/plans/claimed.toml") ?? 'schema = 1\nbase = "claiming.toml"\n';
assert.equal(baseOf("/plans/claimed.toml", scenario), "/plans/claiming.toml");
assert.equal(baseOf("/plans/starter.toml", starter.text), undefined);
assert.equal(
  baseOf("/plans/claimed.toml", rebased(scenario, "renamed.toml")),
  "/plans/renamed.toml",
);
assert.throws(() => rebased(starter.text, "renamed.toml"), /no base/);
claiming.relocate("/plans/claiming.toml", "/plans/renamed.toml");
assert.deepEqual(claiming.files(), ["/plans/renamed.toml"]);
const taxed = claiming.taxTables({ year: first.year });
assert.equal(taxed.year, first.year);
assert.ok(taxed.sections.some(({ title }) => title === "Income tax brackets"));
assert.equal(claiming.taxTables({ year: first.year, status: "single" }).status, "single");
const said = viewWords();
assert.equal(said.basis.nominal, "future dollars");
assert.deepEqual(said.flow_columns[2], ["Moves", false]);
assert.deepEqual(said.column_sets[2], ["tax", "Tax figures"]);
assert.match(version(), /^\d+\.\d+\.\d+$/);
console.log("smoke: ok");
