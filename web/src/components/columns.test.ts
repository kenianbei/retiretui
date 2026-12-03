import { describe, expect, it } from "vitest";

import { gridColumns } from "@/components/columns";

type Cell = (context: { row: { original: string[] } }) => unknown;

describe("gridColumns", () => {
  it("heads a column per header, a figure where asked, each cell its row's text", () => {
    const columns = gridColumns<string[]>(["Year", "Amount"], (at) => at > 0);
    expect(
      columns.map((each) => [each.id, each.header, each.meta?.isNumeric]),
    ).toEqual([
      ["0", "Year", false],
      ["1", "Amount", true],
    ]);
    const row = { original: ["2030", "$1,000"] };
    expect(columns.map((each) => (each.cell as Cell)({ row }))).toEqual([
      "2030",
      "$1,000",
    ]);
  });
});
