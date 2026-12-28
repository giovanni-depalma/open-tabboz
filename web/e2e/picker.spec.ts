import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";

import { fillSeed, newGame, resumeGame, scenarioCard } from "./start";

/** The scenarios the e2e build bundles (`src/scenarios.ts`), in order. */
const SCENARIOS = [
  { id: "outrage_bubble", name: "La bolla dell'indignazione", cover: true },
  { id: "picture_day", name: "Picture day", cover: true },
  {
    id: "private_street",
    name: "Vengo dalla strada (privata)",
    cover: false,
  },
  { id: "small_town_1997", name: "La leggenda del muretto", cover: true },
  { id: "tabboz_1997", name: "Tre mesi da tabbozzo", cover: false },
] as const;

const SAVED = "Partita salvata";

function card(page: Page, name: string): Locator {
  return page.locator(".scenario-card", { hasText: name });
}

/** Whether the description of a card is cut short. */
function shortened(page: Page, name: string): Promise<boolean> {
  return card(page, name)
    .locator(".scenario-description")
    .evaluate((node) => node.scrollHeight > node.clientHeight + 1);
}

async function expectAccessible(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map(({ id }) => id)).toEqual([]);
}

async function box(target: Locator) {
  const found = await target.boundingBox();
  if (found === null) {
    throw new Error("the element is not on screen");
  }
  return found;
}

test.use({ reducedMotion: "reduce" });

test.beforeEach(async ({ page }) => {
  await page.goto("/");
});

test("shows every scenario without interaction", async ({ page }) => {
  await expect(page.getByRole("radio")).toHaveCount(SCENARIOS.length);
  for (const { id, name, cover } of SCENARIOS) {
    // The name of the radio is the scenario's: the rest describes it.
    const radio = page.getByRole("radio", { name, exact: true });
    await expect(radio).toHaveValue(id);
    await expect(radio).toHaveAccessibleDescription(/\S/);
    const shown = card(page, name);
    await expect(shown.locator(".scenario-name")).toBeVisible();
    await expect(shown.locator(".scenario-description")).toBeVisible();
    await expect(shown.getByRole("img")).toHaveCount(cover ? 1 : 0);
  }
  await expect(scenarioCard(page, "outrage_bubble")).toBeChecked();
});

test("the arrow keys choose a scenario and its language", async ({ page }) => {
  await scenarioCard(page, "outrage_bubble").focus();
  await expect(page.locator("html")).toHaveAttribute("lang", "it");
  await page.keyboard.press("ArrowDown");
  await expect(scenarioCard(page, "picture_day")).toBeChecked();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await page.keyboard.press("ArrowDown");
  await expect(scenarioCard(page, "private_street")).toBeChecked();
  await expect(page.locator("html")).toHaveAttribute("lang", "it");
  await page.keyboard.press("ArrowDown");
  await expect(scenarioCard(page, "small_town_1997")).toBeChecked();
  await expect(page.locator("html")).toHaveAttribute("lang", "it");
});

test("only the selected card has its whole description", async ({ page }) => {
  const [bubble, , , town] = SCENARIOS;
  expect(await shortened(page, bubble.name)).toBe(false);
  expect(await shortened(page, town.name)).toBe(true);

  // The whole card is the click target.
  await card(page, town.name).locator(".scenario-description").click();
  await expect(scenarioCard(page, town.id)).toBeChecked();
  expect(await shortened(page, bubble.name)).toBe(true);
  expect(await shortened(page, town.name)).toBe(false);
});

test("a card tells that its scenario has a saved game", async ({ page }) => {
  await expect(page.getByText(SAVED, { exact: true })).toHaveCount(0);
  await newGame(page, "small_town_1997", "1997");
  await page.locator(".game .actions .card button").first().click();
  await expect(page.locator(".game")).toContainText("turno 1 di");
  await page.reload();

  // Its scenario is not the selected one: the card says so anyway.
  await expect(scenarioCard(page, "outrage_bubble")).toBeChecked();
  await expect(page.getByText(SAVED, { exact: true })).toHaveCount(1);
  await expect(card(page, "La leggenda del muretto")).toContainText(SAVED);
  await expect(
    scenarioCard(page, "small_town_1997"),
  ).toHaveAccessibleDescription(new RegExp(`^${SAVED}`));
  await expectAccessible(page);
});

test("the seed is in a closed disclosure", async ({ page }) => {
  await expect(page.getByLabel("Seed")).toBeHidden();
  await page.getByText("Opzioni avanzate").click();
  await expect(page.getByLabel("Seed")).toBeVisible();
  await expect(page.getByLabel("Seed")).toHaveValue(/^\d+$/);
});

test("starting over draws a new seed", async ({ page }) => {
  const seed = async () =>
    /Seed (\d+)/.exec(await page.locator(".game").innerText())?.[1];
  await newGame(page, "outrage_bubble");
  const first = await seed();
  expect(first).toBeDefined();
  await page.getByText("Ricomincia o cambia scenario").click();
  await newGame(page, "outrage_bubble");
  await expect.poll(seed).not.toBe(first);
});

test("a bad seed opens its field again", async ({ page }) => {
  await fillSeed(page, "abc");
  await page.getByText("Opzioni avanzate").click();
  await expect(page.getByLabel("Seed")).toBeHidden();
  await page.getByRole("button", { name: "Nuova partita" }).click();
  await expect(page.getByRole("alert")).toContainText("Il seed deve essere");
  await expect(page.getByLabel("Seed")).toBeVisible();
});

test("a dropped saved game loses its mark, even twice in a row", async ({
  page,
}) => {
  await page.evaluate(() => {
    for (const id of ["small_town_1997", "tabboz_1997"]) {
      localStorage.setItem(`open-tabboz:game:${id}`, "{bad");
    }
  });
  await page.reload();
  const marks = page.getByText(SAVED, { exact: true });
  await expect(marks).toHaveCount(2);
  await resumeGame(page, "small_town_1997");
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(marks).toHaveCount(1);
  // The same error text again.
  await resumeGame(page, "tabboz_1997");
  await expect(marks).toHaveCount(0);
});

test("the picker folds to one line while a game is on screen", async ({
  page,
}) => {
  const form = page.locator("form");
  const fold = page.getByText("Ricomincia o cambia scenario");
  await expect(fold).toHaveCount(0);

  await newGame(page, "outrage_bubble", "1997");
  await expect(form).toBeHidden();
  await expect(fold).toBeVisible();
  expect((await box(page.locator("main > .picker"))).height).toBeLessThan(60);
  // The keyboard is on the game, not on the button that went away.
  await expect(page.locator(".game .actions button").first()).toBeFocused();

  await fold.click();
  await expect(form).toBeVisible();
  await expectAccessible(page);
  await newGame(page, "tabboz_1997", "1997");
  await expect(form).toBeHidden();
  await expect(
    page.getByRole("region", { name: "Tre mesi da tabbozzo" }),
  ).toBeVisible();
});

test("on a phone the next card is in view before a choice", async ({
  page,
}) => {
  const [bubble, second] = SCENARIOS;
  const viewport = { width: 375, height: 667 };
  await page.setViewportSize(viewport);
  // The description of the preselected card would hide that others exist.
  expect(await shortened(page, bubble.name)).toBe(true);
  const name = await box(card(page, second.name).locator(".scenario-name"));
  expect(name.y + name.height).toBeLessThanOrEqual(viewport.height);

  // Picking the card opens it, even though it is selected already.
  await card(page, bubble.name).locator(".scenario-description").click();
  expect(await shortened(page, bubble.name)).toBe(false);
});

test("the cards are side by side on a wide screen", async ({ page }) => {
  const first = await box(card(page, SCENARIOS[0].name));
  const second = await box(card(page, SCENARIOS[1].name));
  expect(second.y).toBe(first.y);
  expect(second.x).toBeGreaterThanOrEqual(first.x + first.width);
});

for (const viewport of [
  { width: 320, height: 568 },
  { width: 412, height: 839 },
]) {
  test(`the cards are stacked above the button at ${String(viewport.width)} px`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    let bottom = 0;
    for (const { name } of SCENARIOS) {
      const { x, y, width, height } = await box(card(page, name));
      expect(y).toBeGreaterThanOrEqual(bottom);
      expect(x + width).toBeLessThanOrEqual(viewport.width);
      bottom = y + height;
    }
    const start = page.getByRole("button", { name: "Nuova partita" });
    expect((await box(start)).y).toBeGreaterThanOrEqual(bottom);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth),
    ).toBeLessThanOrEqual(viewport.width);
    await expectAccessible(page);
  });
}
