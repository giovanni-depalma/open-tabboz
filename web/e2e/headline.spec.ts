import { readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

const BUBBLE = "La bolla dell'indignazione";

async function startGame(page: Page, scenario: string, seed: string) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption(scenario);
  await page.getByLabel("Seed").fill(seed);
  await page.getByRole("button", { name: "Nuova partita" }).click();
}

/**
 * Resumes a recorded outrage_bubble game, through the saved-game flow.
 * `rank_candidate.json` is a seed 1 game that reaches the last rank at step
 * 132; after a balance change, check it from the repository root with
 * `cargo run -p tabboz-cli -- replay scenarios/outrage_bubble.json
 * web/e2e/records/rank_candidate.json`.
 */
async function resumeRecord(page: Page, name: string) {
  const record = readFileSync(
    new URL(`./records/${name}.json`, import.meta.url),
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
}

async function expectNoViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map(({ id }) => id)).toEqual([]);
}

test.use({ reducedMotion: "reduce" });

test("the active rank appears in the headline section with its description", async ({
  page,
}) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: BUBBLE });
  // The welcome event of the first step gives the player the first rank.
  await game.locator(".choices .card button").first().click();
  await expect(game).toContainText("turno 1 di");

  const headline = game.getByRole("region", { name: "A che punto sei" });
  await expect(headline).toBeVisible();
  await expect(headline.getByRole("listitem")).toHaveCount(1);
  await expect(headline).toContainText("Grado 0");
  await expect(headline.locator(".description")).toContainText(
    "ottomila follower",
  );
  // The rank left the line of the other statuses (here the only one, so
  // the line is gone).
  await expect(
    game.locator(".statuses li").filter({ hasText: "Grado" }),
  ).toHaveCount(0);
  // The log is the only live region: the section is not announced.
  await expect(headline.locator("[aria-live]")).toHaveCount(0);
  await expect(headline).not.toHaveAttribute("aria-live", /.*/);
  await expectNoViolations(page);
});

test("the headline section follows the latest rank", async ({ page }) => {
  await resumeRecord(page, "rank_candidate");
  const game = page.getByRole("region", { name: BUBBLE });
  await expect(game).toContainText("turno 132 di");
  const headline = game.getByRole("region", { name: "A che punto sei" });
  await expect(headline.getByRole("listitem")).toHaveCount(1);
  await expect(headline).toContainText("Grado 4");
  await expect(headline).toContainText("duecentomila");
  await expectNoViolations(page);
});

test("on a phone the rank stays under the bar, its description in the panel", async ({
  page,
}) => {
  await page.setViewportSize({ width: 412, height: 915 });
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: BUBBLE });
  await game.locator(".choices .card button").first().click();
  await expect(game).toContainText("turno 1 di");

  const headline = game.getByRole("region", { name: "A che punto sei" });
  const description = headline.locator(".description");
  const toggle = game.getByRole("button", { name: "Tutte" });
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(headline).toBeVisible();
  await expect(headline).toContainText("Grado 0");
  await expect(description).toBeHidden();
  await expectNoViolations(page);

  await toggle.click();
  await expect(description).toBeVisible();
  await expectNoViolations(page);
});

test("a scenario without headline statuses has no headline section", async ({
  page,
}) => {
  await startGame(page, "tabboz_1997", "1997");
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  await game.getByRole("button", { name: "Studiare" }).click();
  await expect(game).toContainText("turno 1 di");
  await expect(game.locator(".headline")).toHaveCount(0);
  await expect(
    game.getByRole("region", { name: "A che punto sei" }),
  ).toHaveCount(0);
});
