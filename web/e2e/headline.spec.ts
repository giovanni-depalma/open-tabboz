import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

import { resumeRecord } from "./records";

const BUBBLE = "La bolla dell'indignazione";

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
  await resumeRecord(page, "outrage_bubble", "rank_candidate");
  const game = page.getByRole("region", { name: BUBBLE });
  await expect(game).toContainText("turno 83 di");
  const headline = game.getByRole("region", { name: "A che punto sei" });
  await expect(headline.getByRole("listitem")).toHaveCount(1);
  await expect(headline).toContainText("Grado 4");
  await expect(headline).toContainText("duecentomila");
  await expectNoViolations(page);
});

for (const viewport of [
  { name: "desktop", width: 1280, height: 900 },
  { name: "phone", width: 390, height: 844 },
]) {
  test(`the rank is shown once, in the headline section, on ${viewport.name}`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    // In the recorded game, step 4 raises the unlisted rank stat to 1.
    await resumeRecord(page, "outrage_bubble", "rank_candidate", 3);
    const game = page.getByRole("region", { name: BUBBLE });
    await expect(game).toContainText("turno 3 di");
    await game
      .getByRole("button", {
        name: "Filmare gli operai in pausa: «E NOI PAGHIAMO»",
      })
      .click();
    await expect(game).toContainText("turno 4 di");

    const headline = game.getByRole("region", { name: "A che punto sei" });
    await expect(headline).toContainText("Grado 1");
    // The rank stat is in neither the stat list, its phone strip, nor the
    // changes of the step. The strip exists only on a phone, where this
    // step's change to the rank would show in it.
    const rank = { hasText: "Grado nella bolla" };
    await expect(game.locator(".stats .stat").filter(rank)).toHaveCount(0);
    await expect(
      game.getByRole("meter", { name: "Grado nella bolla" }),
    ).toHaveCount(0);
    await expect(
      game
        .getByRole("list", { name: "Cambiate nell'ultimo turno" })
        .getByRole("listitem")
        .filter(rank),
    ).toHaveCount(0);
    await expect(game.locator(".latest .changes li").filter(rank)).toHaveCount(
      0,
    );
    // A blocker still names it, with the label of the value it needs.
    const unavailable = game.locator(".choices details");
    await unavailable.locator("summary").click();
    await expect(
      unavailable
        .locator(".blocked li")
        .filter({ hasText: "Telefonare in diretta a Radio Ringhiera" }),
    ).toContainText("Grado nella bolla ≥ Voce del territorio");
    await expectNoViolations(page);
  });
}

test("on a phone the rank stays under the bar, its description in the panel", async ({
  page,
}) => {
  await page.setViewportSize({ width: 412, height: 915 });
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: BUBBLE });
  await game.locator(".choices .card button").first().click();
  await expect(game).toContainText("turno 1 di");

  const headline = game.getByRole("region", { name: "A che punto sei" });
  const description = game.locator(".headline-details .description");
  const toggle = game.getByRole("button", { name: "Tutte" });
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(headline).toBeVisible();
  await expect(headline).toContainText("Grado 0");
  await expect(description).toBeHidden();
  await expectNoViolations(page);

  await toggle.click();
  await expect(description).toBeVisible();
  await expect(headline.locator(".description")).toBeHidden();
  await expectNoViolations(page);
});

test("on a phone the outcome of a step stays below the tallest bar", async ({
  page,
}) => {
  // The last rank has the longest label: the bar is at its tallest.
  await page.setViewportSize({ width: 360, height: 740 });
  await resumeRecord(page, "outrage_bubble", "rank_candidate");
  const game = page.getByRole("region", { name: BUBBLE });
  await expect(game).toContainText("turno 83 di");
  const actions = game.locator(".actions .card");
  await actions.last().scrollIntoViewIfNeeded();
  await actions.last().getByRole("button").click();
  await expect(game).toContainText("turno 84 di");

  const dashboard = game.getByRole("region", { name: "Come ti va la vita" });
  await expect(
    dashboard.getByRole("region", { name: "A che punto sei" }),
  ).toBeVisible();
  const latest = await game.locator(".latest").boundingBox();
  const bar = await dashboard.boundingBox();
  expect(latest).not.toBeNull();
  expect(bar).not.toBeNull();
  if (latest !== null && bar !== null) {
    expect(latest.y).toBeGreaterThanOrEqual(bar.y + bar.height);
  }
});

// A scenario with statuses but no headline one keeps every status in "Al
// momento:": covered by the headlineStatuses unit tests.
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
