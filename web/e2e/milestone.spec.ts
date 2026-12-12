import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

import { resumeRecord } from "./records";

const BUBBLE = "La bolla dell'indignazione";

async function expectNoViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map(({ id }) => id)).toEqual([]);
}

test.use({ reducedMotion: "reduce" });

for (const viewport of [
  { name: "desktop", width: 1280, height: 900 },
  { name: "phone", width: 390, height: 844 },
]) {
  test(`a promotion is a milestone of the step on ${viewport.name}`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    // In the recorded game, step 5 promotes the player to grade 1.
    await resumeRecord(page, "outrage_bubble", "rank_candidate", 4);
    const game = page.getByRole("region", { name: BUBBLE });
    await expect(game).toContainText("turno 4 di");
    const latest = game.locator("[aria-live]");
    const milestone = latest.locator(".milestone");

    // A step without a promotion is no milestone.
    await expect(milestone).toHaveCount(0);

    await game
      .getByRole("button", {
        name: "Monopattino: commentare «AI MIEI TEMPI SI ANDAVA A PIEDI, IN MACCHINA»",
      })
      .click();
    await expect(game).toContainText("turno 5 di");
    // In the live "this turn" panel, first, and on screen.
    await expect(milestone).toHaveCount(1);
    await expect(milestone).toContainText("Traguardo raggiunto");
    await expect(milestone).toContainText("Grado 1");
    await expect(milestone).toBeInViewport();
    // Below the sticky phone bar, with the step heading, not under it.
    const bar = await game
      .getByRole("region", { name: "Come ti va la vita" })
      .boundingBox();
    const heading = await latest.locator("h3").boundingBox();
    expect(bar).not.toBeNull();
    expect(heading).not.toBeNull();
    if (bar !== null && heading !== null) {
      expect(heading.y).toBeGreaterThanOrEqual(
        viewport.name === "phone" ? bar.y + bar.height : 0,
      );
    }
    await expect(latest.locator("h3 + .milestone")).toHaveCount(1);
    // The rank is named once: no "Ora:" line for it.
    await expect(latest.getByText("Ora: Grado 1")).toHaveCount(0);
    await expectNoViolations(page);

    // The next step is no milestone; the earlier one keeps its mark.
    await game.locator(".choices .card button").first().click();
    await expect(game).toContainText("turno 6 di");
    await expect(milestone).toHaveCount(0);
    const history = game.locator(".history");
    await history.locator("summary").click();
    await expect(history.locator(".milestone")).toContainText("Grado 1");
    await expectNoViolations(page);
  });
}

test("the first rank, given at step 1, is a milestone too", async ({
  page,
}) => {
  // It states the first goal of the game.
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("outrage_bubble");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
  const game = page.getByRole("region", { name: BUBBLE });
  await game.locator(".choices .card button").first().click();
  await expect(game).toContainText("turno 1 di");
  await expect(game.locator("[aria-live] .milestone")).toContainText("Grado 0");
});

test("a scenario without headline statuses logs no milestone", async ({
  page,
}) => {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  for (let step = 1; step <= 3; step += 1) {
    await game.getByRole("button", { name: "Studiare" }).click();
    await expect(game).toContainText(`turno ${String(step)} di`);
  }
  await expect(game.locator(".milestone")).toHaveCount(0);
});
