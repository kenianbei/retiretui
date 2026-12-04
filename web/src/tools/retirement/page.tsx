import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import {
  type RetirementOption,
  type RetirementOptions,
  retirementWords,
} from "@wasm/retiretui_wasm.js";
import { useMemo } from "react";

import { MarginNote } from "@/components/margin-note";
import type { Basis } from "@/overview/words";
import { useRetirement } from "@/searches";
import { useSession } from "@/session";
import { ToolAbout } from "@/tools/about";
import { type Chosen, SearchActions } from "@/tools/act";
import { type OptionRow, Options } from "@/tools/options";
import type { ToolSearch } from "@/tools/search";
import { type Settings, SettingsForm, SettingsRead } from "@/tools/settings";
import { offeredName } from "@/workspace";
import { basisOf, IN_PLACE } from "@/year/search";
import { BasisSwitch } from "@/year/year";

const WORDS = retirementWords();

/** The column a phone's row shows beside the age: its success. */
const SUCCESS = 2;
/** The columns that are words, before the figures: the age and whether it lasts. */
const WORD_COLUMNS = 2;

/** Who retires, and the share of random markets an age is held to. */
const SEARCH_SETTINGS: Settings = {
  id: "search",
  heading: "Search",
  read: (document) => document.retirementRead(),
  open: (document) => document.retirementForm(),
  apply: (document, editor) => {
    document.applyRetirementForm(editor);
  },
};

/** The plan as it stands, then each age. */
function rowsOf(
  found: RetirementOptions,
  basis: Basis,
): OptionRow<RetirementOption>[] {
  const [current = ""] = found.baseline[basis];
  return [
    {
      key: "current",
      cells: found.baseline[basis],
      narrow: current,
      option: null,
    },
    ...found.options.map((option) => ({
      key: String(option.age),
      cells: option.figures[basis],
      narrow: String(option.age),
      option,
    })),
  ];
}

/** Retiring at the highlighted age, as it is taken or written. */
function chosenAge(
  path: string | null,
  found: RetirementOptions,
  option: RetirementOption,
): Chosen {
  return {
    noun: "this age",
    question: option.question,
    described:
      "Retiring at this age is written as a scenario over this plan, to a file of this name in your workspace.",
    offered: offeredName(path, `retire-at-${String(option.age)}`),
    take: (document) =>
      document.takeRetirement(found.event, found.owner, option.age),
    scenario: (document, out) =>
      document.retirementScenario(out, found.event, found.owner, option.age),
  };
}

/**
 * The Retirement Date tool: each age one person could retire at, with
 * everything the plan hangs on their retirement moved with it, in the
 * plan's own market and in random ones, and the highlighted age taken or
 * written as a scenario.
 */
export function RetirementPage({ title }: { title: string }) {
  const search: ToolSearch = useSearch({ from: "/tools/$page" });
  const navigate = useNavigate({ from: "/tools/$page" });
  const basis = basisOf(search);
  const { reading, issues, path } = useSession();
  const isValid = issues.length === 0;
  const plan = useMemo(() => reading.document?.planText() ?? "", [reading]);
  const person = reading.document?.retirementPerson ?? "";
  const success = reading.document?.retirementShare ?? 0;
  const found = useRetirement(plan, person, success, isValid);
  const reply = found.data;
  const aged = (age: number | undefined) =>
    reply?.options.find((each) => each.age === age);
  const highlighted = aged(search.age) ?? aged(reply?.leading);
  const isCurrent = !found.isFetching && !found.isPlaceholderData;
  const rows = useMemo(() => reply && rowsOf(reply, basis), [reply, basis]);
  const isShown = reply && highlighted && isValid && !found.error;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
          <ToolAbout about={WORDS.about} />
        </div>
        <BasisSwitch />
      </div>
      <section aria-labelledby="ages" className="min-w-0 space-y-3">
        <div className="flex items-baseline gap-3">
          <h2 id="ages" className="text-lg font-semibold">
            Ages
          </h2>
          {found.isFetching && (
            <span className="text-muted-foreground text-sm">Searching…</span>
          )}
        </div>
        {!isValid ? (
          <p className="text-muted-foreground">
            The ages are searched once the plan&apos;s issues are fixed; the{" "}
            <Link to="/overview" className="underline underline-offset-4">
              Overview
            </Link>{" "}
            lists them.
          </p>
        ) : found.error && !found.isFetching ? (
          <MarginNote zone="caution" role="alert">
            <p className="text-sm">{found.error.message}</p>
          </MarginNote>
        ) : !reply ? (
          <p className="text-muted-foreground">{WORDS.nothing_searched}</p>
        ) : (
          <>
            <p className="font-medium">{reply.headline}</p>
            {reply.note && (
              <p className="text-muted-foreground text-sm">{reply.note}</p>
            )}
            <Options
              label="Ages"
              columns={reply.columns}
              rows={rows ?? []}
              narrowFigure={SUCCESS}
              words={WORD_COLUMNS}
              highlighted={highlighted}
              highlight={(option) => {
                void navigate({
                  search: (kept) => ({ ...kept, age: option.age }),
                  ...IN_PLACE,
                });
              }}
            />
          </>
        )}
      </section>
      <div className="grid grid-cols-1 items-start gap-6 @wide/page:grid-cols-2">
        {isShown && (
          <section aria-labelledby="chosen" className="min-w-0 space-y-3">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <h2 id="chosen" className="text-lg font-semibold">
                Retiring at {highlighted.age}
              </h2>
              <SearchActions
                key={highlighted.age}
                chosen={chosenAge(path, reply, highlighted)}
                isCurrent={isCurrent}
              />
            </div>
            <p className="text-muted-foreground text-sm">
              {highlighted.question}
            </p>
          </section>
        )}
        <SettingsRead settings={SEARCH_SETTINGS} />
      </div>
      {search.edit === SEARCH_SETTINGS.id && (
        <SettingsForm settings={SEARCH_SETTINGS} />
      )}
    </div>
  );
}
