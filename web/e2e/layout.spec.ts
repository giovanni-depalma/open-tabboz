import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

async function startGame(page: Page, scenario: string, seed: string) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption(scenario);
  await page.getByLabel("Seed").fill(seed);
  await page.getByRole("button", { name: "Nuova partita" }).click();
}

test.describe("on a desktop screen", () => {
  test.use({ viewport: { width: 1280, height: 800 }, reducedMotion: "reduce" });

  test("keeps the stats, the latest step, and the actions in view", async ({
    page,
  }) => {
    await startGame(page, "outrage_bubble", "1997");
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    const dashboard = game.getByRole("region", { name: "Come ti va la vita" });
    const actions = game.locator(".actions .card");

    // Before the first step the game info is open, and the screen scrolled
    // to the game: the stats and the first actions need no scrolling.
    await expect(game.locator(".game-info")).toHaveAttribute("open", "");
    await expect(dashboard).toBeInViewport();
    await expect(actions.first()).toBeInViewport({ ratio: 1 });

    // Play a few steps, each time with the last available action, which
    // needs scrolling down to reach.
    for (let step = 1; step <= 6; step += 1) {
      await actions.last().scrollIntoViewIfNeeded();
      await actions.last().getByRole("button").click();
      await expect(game).toContainText(`turno ${String(step)} di`);
      // The outcome and the bars are on screen without scrolling back up.
      await expect(game.locator(".latest")).toBeInViewport();
      await expect(dashboard).toBeInViewport();
      await expect(dashboard.getByRole("meter").first()).toBeInViewport();
    }

    // The two-column screen passes the WCAG AA checks too.
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
      .analyze();
    expect(violations.map(({ id }) => id)).toEqual([]);

    // The game info closes after the first step.
    await expect(game.locator(".game-info")).not.toHaveAttribute("open");
    // Without scrolling, the latest step and the first actions fit too.
    await page.evaluate(() => {
      document
        .querySelector(".game")
        ?.scrollIntoView({ block: "start", behavior: "instant" });
    });
    await expect(game.locator(".latest")).toBeInViewport({ ratio: 1 });
    await expect(actions.first()).toBeInViewport();
  });

  test("puts the stats beside the play area", async ({ page }) => {
    await startGame(page, "tabboz_1997", "1997");
    const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
    await game.getByRole("button", { name: "Studiare" }).click();
    const dashboard = await game.locator(".dashboard").boundingBox();
    const play = await game.locator(".play").boundingBox();
    expect(dashboard).not.toBeNull();
    expect(play).not.toBeNull();
    if (dashboard !== null && play !== null) {
      expect(dashboard.x + dashboard.width).toBeLessThanOrEqual(play.x);
    }
    // One line per stat: the label and the value; the bounds are the
    // meter's description.
    const zarria = game.getByRole("meter", { name: "Zarria" });
    await expect(zarria).toHaveAccessibleDescription("0–100");
  });

  test("shows the whole end screen, focused", async ({ page }) => {
    await startGame(page, "tabboz_1997", "0");
    const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
    const study = game.getByRole("button", { name: "Studiare" });
    const ending = game.locator(".ending");
    while (!(await ending.isVisible())) {
      await study.click();
    }
    await expect(ending.getByRole("heading", { level: 3 })).toBeFocused();
    await expect(ending).toBeInViewport({ ratio: 1 });
  });
});

test.describe("on one column", () => {
  for (const viewport of [
    { width: 360, height: 740 },
    { width: 900, height: 800 },
  ]) {
    test(`shows the whole end screen, focused, at ${String(viewport.width)}px`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      // With many stats, the dashboard comes first and pushes the ending down.
      await startGame(page, "outrage_bubble", "1997");
      const game = page.getByRole("region", {
        name: "La bolla dell'indignazione",
      });
      const ending = game.locator(".ending");
      while (!(await ending.isVisible())) {
        await game.locator(".actions .card button").first().click();
      }
      await expect(ending.getByRole("heading", { level: 3 })).toBeFocused();
      await expect(ending).toBeInViewport({ ratio: 1 });
    });
  }
});
