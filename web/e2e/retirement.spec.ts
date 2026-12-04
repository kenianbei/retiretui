import {
  example,
  expect,
  expectAccessible,
  isPhone,
  rowNamed,
  SEARCH,
  searchesDone,
  seed,
  test,
} from "./support";

/** The couple spending so much that retiring Priya early runs short. */
const STRETCHED = example("mid-career-couple.toml").replace(
  'name = "Living expenses"\namount = 50000',
  'name = "Living expenses"\namount = 95000',
);

test("every age is tabled, one taken, the search held to another share, and one written", async ({
  page,
}, testInfo) => {
  const phone = isPhone(testInfo);
  expect(STRETCHED).toContain("amount = 95000");
  await seed(
    page,
    { "/couple.toml": STRETCHED },
    "/couple.toml",
    "#/tools/retirement-date",
  );
  await expect(
    page.getByRole("heading", { name: "Retirement Date" }),
  ).toBeVisible();
  const headline = /^Earliest: \d+ in its own market, \d+ in 90% of markets$/;
  await expect(page.getByText(headline)).toBeVisible(SEARCH);
  await searchesDone(page);
  await expectAccessible(page);

  const ages = page.getByRole("region", { name: "Ages" });
  if (!phone) {
    const rows = ages.getByRole("table").locator("tbody tr");
    await expect(rows.nth(0)).toContainText("Current (62)");
    await expect(rows.nth(1)).toContainText("45");
    await expect(rows.nth(1)).toContainText("Short from");
    await expect(rows.last()).toContainText("75");
  }

  await rowNamed(page, testInfo, "57").dispatchEvent("click");
  await page.waitForURL(/age=57/);
  const chosen = page.getByRole("region", { name: "Retiring at 57" });
  await expect(chosen).toBeVisible();
  await page.reload();
  await expect(chosen).toBeVisible(SEARCH);
  await searchesDone(page);
  await chosen.getByRole("button", { name: "Take this age" }).click();
  const asked = page.getByRole("alertdialog");
  await expect(asked.getByText(/^Retire Priya at 57\?/)).toBeVisible();
  await asked.getByRole("button", { name: "Take", exact: true }).click();
  await expect(page.getByText("Priya now retires at 57")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Undo" }).first(),
  ).toBeEnabled();
  await searchesDone(page);

  const settings = page.getByRole("region", { name: "Search" });
  await expect(settings).toContainText("First with a salary");
  await expect(settings).toContainText("90%, the default");
  await settings.getByRole("link", { name: "Edit" }).click();
  await page.waitForURL(/edit=search/);
  const sheet = page.getByRole("dialog");
  await sheet.getByRole("textbox", { name: "Target success" }).fill("75%");
  await sheet.getByRole("button", { name: "Apply" }).click();
  await expect(settings).toContainText("75%");
  await expect(page.getByText(/in 75% of markets/)).toBeVisible(SEARCH);
  await searchesDone(page);

  await rowNamed(page, testInfo, "63").dispatchEvent("click");
  await page.waitForURL(/age=63/);
  const later = page.getByRole("region", { name: "Retiring at 63" });
  await later.getByRole("button", { name: "Write as a scenario" }).click();
  await asked.getByRole("button", { name: "Write" }).click();
  await expect(asked.getByText(/save first/)).toBeVisible();
  await asked.getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("button", { name: /^Save/ }).first().click();
  await searchesDone(page);
  await later.getByRole("button", { name: "Write as a scenario" }).click();
  await asked.getByRole("button", { name: "Write" }).click();
  await expect(
    page.getByText(/^Wrote couple-retire-at-63\.toml, compared\./),
  ).toBeVisible();
});

test("salaries that end on no event are said in place of the ages", async ({
  page,
}) => {
  const byAge = example("mid-career-couple.toml")
    .replace(
      'end = { event = "retire-priya", offset = -1 }',
      'end = { age = 62, owner = "priya" }',
    )
    .replace(
      'end = { event = "retire-marcus", offset = -1 }',
      'end = { age = 62, owner = "marcus" }',
    );
  expect(byAge).toContain('end = { age = 62, owner = "marcus" }');
  await seed(
    page,
    { "/couple.toml": byAge },
    "/couple.toml",
    "#/tools/retirement-date",
  );
  await expect(
    page.getByText(
      "Priya's salary ends on no event; end it on one for the search to move.",
    ),
  ).toBeVisible(SEARCH);
});
