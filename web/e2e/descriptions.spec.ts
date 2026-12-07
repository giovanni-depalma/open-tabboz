import { readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

async function startGame(page: Page, scenario: string, seed: string) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption(scenario);
  await page.getByLabel("Seed").fill(seed);
  await page.getByRole("button", { name: "Nuova partita" }).click();
}

async function expectNoViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map(({ id }) => id)).toEqual([]);
}

test.use({ reducedMotion: "reduce" });

test("the toggle shows and hides the descriptions and is remembered", async ({
  page,
}) => {
  await startGame(page, "tabboz_1997", "1997");
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  const toggle = game.getByRole("checkbox", { name: "Mostra le descrizioni" });
  const study = game.getByRole("button", { name: "Studiare" });
  const card = game.locator(".card").filter({
    has: page.getByRole("button", { name: "Studiare" }),
  });
  const description = card.locator(".description");

  // Compact by default: the label only, but the description is still the
  // button's accessible description and its tooltip.
  await expect(toggle).not.toBeChecked();
  await expect(description).toBeHidden();
  const text = await description.textContent();
  expect(text).not.toBe("");
  await expect(study).toHaveAccessibleDescription(String(text));
  await expect(study).toHaveAttribute("title", String(text));
  const box = await card.boundingBox();
  expect(box?.height).toBeGreaterThanOrEqual(44);
  await expectNoViolations(page);

  await toggle.check();
  await expect(description).toBeVisible();
  await expect(study).toHaveAccessibleDescription(String(text));
  await expectNoViolations(page);

  // The choice survives a step and a reload, for the resumed game and a
  // new one.
  await study.click();
  await expect(game).toContainText("turno 1 di");
  await expect(description).toBeVisible();
  await page.reload();
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
  await expect(toggle).toBeChecked();
  await expect(description).toBeVisible();

  await toggle.uncheck();
  await expect(description).toBeHidden();
  await startGame(page, "tabboz_1997", "7");
  await expect(toggle).not.toBeChecked();
  await expect(description).toBeHidden();
});

test("reactions in posts are compact cards with their tags", async ({
  page,
}) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  // Posts and the menu share one card style.
  await expect(game.locator(".post .actions .card").first()).toBeVisible();
  // With seed 1997, a post in the first feed has a described reaction.
  const reaction = game.locator(".post .card:has(.description)").first();
  await expect(reaction.locator(".description")).toBeHidden();
  await expect(reaction.getByRole("button")).toHaveAccessibleDescription(/.+/);

  // Some action carries tags, shown as chips beside its label.
  const chips = game.locator(".card .tags li");
  await expect(chips.first()).toBeVisible();
  expect(await chips.first().textContent()).toMatch(/^[a-z0-9_]+$/);
  await expectNoViolations(page);

  await game.getByRole("checkbox", { name: "Mostra le descrizioni" }).check();
  await expect(reaction.locator(".description")).toBeVisible();
  await expectNoViolations(page);
});

test("active statuses expose their descriptions", async ({ page }) => {
  // A recorded game with two described perks active: the rank, the first
  // described status of a new game, now has its own section (see
  // headline.spec.ts). Check the record after a balance change with
  // `cargo run -p tabboz-cli -- replay scenarios/outrage_bubble.json
  // web/e2e/records/rank_candidate.json`.
  const record = readFileSync(
    new URL("./records/rank_candidate.json", import.meta.url),
    "utf8",
  );
  await page.goto("/");
  await page.evaluate(
    ([key, value]) => {
      localStorage.clear();
      localStorage.setItem(key, value);
    },
    ["open-tabboz:game:outrage_bubble", record] as const,
  );
  await page.reload();
  await page.getByLabel("Scenario").selectOption("outrage_bubble");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  await expect(game).toContainText("turno 132 di");

  const statuses = game.getByRole("list", { name: "Al momento:" });
  const perk = statuses
    .locator("details")
    .filter({ hasText: "laurea all'Università della Vita" });
  const summary = perk.locator("summary");
  const description = perk.locator(".description");
  const toggle = game.getByRole("checkbox", { name: "Mostra le descrizioni" });

  // Closed by default, one keypress away.
  await expect(summary).toBeVisible();
  await expect(description).toBeHidden();
  await expectNoViolations(page);
  await summary.focus();
  await page.keyboard.press("Enter");
  await expect(description).toBeVisible();
  await expect(description).toContainText("Venti commenti in maiuscolo");
  await page.keyboard.press("Enter");
  await expect(description).toBeHidden();

  // The same switch as the actions shows every status description.
  await toggle.check();
  await expect(description).toBeVisible();
  await expect(statuses.locator("details:not([open])")).toHaveCount(0);
  await expectNoViolations(page);
  await game.locator(".choices .card button").first().click();
  await expect(game).toContainText("turno 133 di");
  await expect(description).toBeVisible();

  await toggle.uncheck();
  await expect(description).toBeHidden();
});
