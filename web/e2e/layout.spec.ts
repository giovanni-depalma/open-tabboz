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
    // Beside the play area the whole panel is shown: no phone bar.
    await expect(game.getByRole("button", { name: "Tutte" })).toBeHidden();
    await expect(game.getByRole("meter").first()).toBeVisible();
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
    test(`shows the start of the end screen, focused, at ${String(viewport.width)}px`, async ({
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
      const heading = ending.getByRole("heading", { level: 3 });
      await expect(heading).toBeFocused();
      // The events that ended the game can make the end screen taller than
      // a phone (this one ends on two long ones): its start, mark and
      // heading included, is in view, and the story reads on by scrolling.
      // The failure heading is a rotated stamp: its box can stick out of
      // the viewport by a fraction of a pixel.
      await expect(heading).toBeInViewport({ ratio: 0.99 });
      await expect(ending.locator(".emblem")).toBeInViewport({ ratio: 1 });
      await expect(ending.locator(".ending-event").first()).toBeInViewport();
    });
  }
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, reducedMotion: "reduce" });

  test("keeps a bar with the latest changes on top", async ({ page }) => {
    await startGame(page, "outrage_bubble", "1997");
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    const dashboard = game.getByRole("region", { name: "Come ti va la vita" });
    const toggle = dashboard.getByRole("button", { name: "Tutte" });
    const changed = dashboard.getByRole("list", {
      name: "Cambiate nell'ultimo turno",
    });
    const actions = game.locator(".actions .card");

    // Before the first step the bar shows the turn and nothing more.
    await expect(dashboard.locator(".turn")).toContainText("T0/270");
    await expect(changed).toHaveCount(0);
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(dashboard.getByRole("meter").first()).toBeHidden();
    const box = await toggle.boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(44);
    expect(box?.width).toBeGreaterThanOrEqual(44);

    let shown = 0;
    for (let step = 1; step <= 3; step += 1) {
      await actions.last().scrollIntoViewIfNeeded();
      await actions.last().getByRole("button").click();
      await expect(game).toContainText(`turno ${String(step)} di`);
      // While the actions are scrolled, the bar sticks to the top.
      await actions.last().scrollIntoViewIfNeeded();
      await expect(dashboard).toBeInViewport();
      const top = await dashboard.boundingBox();
      expect(top?.y).toBeLessThanOrEqual(1);
      await expect(dashboard.locator(".turn")).toContainText(
        `T${String(step)}/270`,
      );
      // The strip lists the stats the last step changed, and only those:
      // the same ones the full panel marks as changed.
      const marked = await dashboard
        .locator(".stat:has(.bar.changed) dt")
        .allTextContents();
      const listed = await changed.locator(".name").allTextContents();
      expect(listed).toEqual(marked);
      shown += listed.length;
      if (listed.length > 0) {
        await expect(changed.getByRole("listitem").first()).toContainText(
          /[+−]\d/,
        );
      }
    }
    expect(shown).toBeGreaterThan(0);

    // A bar without horizontal page scroll passes the WCAG AA checks.
    const wcag = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];
    let { violations } = await new AxeBuilder({ page })
      .withTags(wcag)
      .analyze();
    expect(violations.map(({ id }) => id)).toEqual([]);

    // "All" opens the full panel below the bar, inside the screen.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    const panelId = await toggle.getAttribute("aria-controls");
    expect(panelId).not.toBeNull();
    const panel = page.locator(`[id="${String(panelId)}"]`);
    await expect(panel).toBeVisible();
    await expect(dashboard.getByRole("meter").first()).toBeVisible();
    const fits = await panel.evaluate(
      (element) => element.getBoundingClientRect().bottom <= window.innerHeight,
    );
    expect(fits).toBe(true);
    ({ violations } = await new AxeBuilder({ page }).withTags(wcag).analyze());
    expect(violations.map(({ id }) => id)).toEqual([]);

    // And closes it again.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(dashboard.getByRole("meter").first()).toBeHidden();

    // A step closes it too, so that it does not hide the outcome.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await actions.first().getByRole("button").focus();
    await page.keyboard.press("Enter");
    await expect(game).toContainText("turno 4 di");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    const latest = await game.locator(".latest").boundingBox();
    const bar = await dashboard.boundingBox();
    expect(latest).not.toBeNull();
    expect(bar).not.toBeNull();
    if (latest !== null && bar !== null) {
      expect(latest.y).toBeGreaterThanOrEqual(bar.y + bar.height);
    }
  });

  test("has no horizontal page scroll at 360px", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await startGame(page, "outrage_bubble", "1997");
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    for (let step = 1; step <= 3; step += 1) {
      await game.locator(".actions .card button").first().click();
      await expect(game).toContainText(`turno ${String(step)} di`);
    }
    for (const expanded of [false, true]) {
      if (expanded) {
        await game.getByRole("button", { name: "Tutte" }).click();
      }
      const overflow = await page.evaluate(
        () =>
          document.documentElement.scrollWidth -
          document.documentElement.clientWidth,
      );
      expect(overflow).toBe(0);
    }
  });
});
