import AxeBuilder from "@axe-core/playwright";
import { devices, expect, type Page, test } from "@playwright/test";

import { fillSeed, newGame, scenarioCard } from "./start";

/** Drags a finger by `distance` pixels: up if positive, down if negative. */
async function swipe(page: Page, distance: number) {
  const size = page.viewportSize();
  if (size === null) {
    throw new Error("the page has no viewport");
  }
  const session = await page.context().newCDPSession(page);
  const x = size.width / 2;
  const start = size.height * (distance > 0 ? 0.8 : 0.4);
  const touch = (type: string, y?: number) =>
    session.send("Input.dispatchTouchEvent", {
      type: type as "touchStart",
      touchPoints: y === undefined ? [] : [{ x, y }],
    });
  await touch("touchStart", start);
  for (let moved = 0; moved <= 1; moved += 0.05) {
    await touch("touchMove", start - distance * moved);
  }
  await touch("touchEnd");
  await session.detach();
}

const scrollY = (page: Page) => page.evaluate(() => Math.round(window.scrollY));

for (const name of ["iPhone SE", "Pixel 7"] as const) {
  const { viewport, userAgent, deviceScaleFactor } = devices[name];

  test.describe(`the open stats panel on a ${name}`, () => {
    test.use({
      viewport,
      userAgent,
      deviceScaleFactor,
      isMobile: true,
      hasTouch: true,
      reducedMotion: "reduce",
    });

    for (const place of ["start", "middle", "end"] as const) {
      test(`scrolls alone, from the ${place} of the game`, async ({ page }) => {
        await page.goto("/");
        // The scenario with the most to show in the panel.
        await scenarioCard(page, "small_town_1997").tap();
        await fillSeed(page, "1997");
        await page.getByRole("button", { name: "Nuova partita" }).tap();
        const game = page.locator(".game");
        await game.locator(".actions .card button").first().tap();
        await expect(game).toContainText("turno 1 di");
        await page.evaluate((where) => {
          const height = document.documentElement.scrollHeight;
          const game = document.querySelector(".game");
          const top = game?.getBoundingClientRect().top ?? 0;
          window.scrollTo(
            0,
            where === "start"
              ? window.scrollY + top
              : where === "middle"
                ? height / 2
                : height,
          );
        }, place);

        const toggle = game.getByRole("button", { name: "Tutte" });
        const panel = page.locator("#stats-panel");
        // The page moves only to bring the bar to the top, if it is lower.
        const bar = await game.locator(".dashboard").boundingBox();
        expect(bar).not.toBeNull();
        const before = Math.round((await scrollY(page)) + (bar?.y ?? 0));
        await toggle.tap();
        await expect(panel).toBeVisible();
        expect(await scrollY(page)).toBe(before);
        const box = await panel.boundingBox();
        expect(box).not.toBeNull();
        if (box !== null) {
          expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
        }

        // Swipes reach the end of the stats...
        const left = () =>
          panel.evaluate((element) =>
            Math.round(
              element.scrollHeight - element.clientHeight - element.scrollTop,
            ),
          );
        expect(await left()).toBeGreaterThan(0);
        await expect(async () => {
          await swipe(page, viewport.height / 2);
          expect(await left()).toBeLessThanOrEqual(1);
        }).toPass();
        // ...and further ones do not move the page behind them.
        await swipe(page, viewport.height / 2);
        await swipe(page, viewport.height / 2);
        await expect(toggle).toBeInViewport({ ratio: 1 });
        expect(await scrollY(page)).toBe(before);
        // The same the other way, past the first stat.
        await expect(async () => {
          await swipe(page, -viewport.height / 2);
          expect(await panel.evaluate((element) => element.scrollTop)).toBe(0);
        }).toPass();
        await swipe(page, -viewport.height / 2);
        await swipe(page, -viewport.height / 2);
        expect(await scrollY(page)).toBe(before);

        // One tap closes it, with the page where it was.
        await toggle.tap();
        await expect(panel).toBeHidden();
        expect(await scrollY(page)).toBe(before);
      });
    }

    test("scrolls with the keyboard", async ({ page }) => {
      await page.goto("/");
      await scenarioCard(page, "small_town_1997").tap();
      await page.getByRole("button", { name: "Nuova partita" }).tap();
      await page.locator(".stat-toggle").focus();
      await page.keyboard.press("Enter");
      const panel = page.locator("#stats-panel");
      const before = await scrollY(page);
      // The panel comes right after the button that opens it.
      await page.keyboard.press("Tab");
      await expect(panel).toBeFocused();
      await page.keyboard.press("End");
      await expect
        .poll(() => panel.evaluate((element) => element.scrollTop))
        .toBeGreaterThan(0);
      expect(await scrollY(page)).toBe(before);
      const { violations } = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
        .analyze();
      expect(violations.map(({ id }) => id)).toEqual([]);

      // Escape closes it, back on the button.
      const toggle = page.locator(".stat-toggle");
      await page.keyboard.press("Escape");
      await expect(panel).toBeHidden();
      await expect(toggle).toBeFocused();
      // Leaving it closes it too: it would cover what has the focus.
      await page.keyboard.press("Enter");
      await expect(panel).toBeVisible();
      await page.locator(".actions .card button").first().focus();
      await expect(panel).toBeHidden();
    });

    test("stays put if it opens as soon as the game starts", async ({
      page,
    }) => {
      // The observer has not reported the height of the bar yet.
      await page.addInitScript(() => {
        ResizeObserver.prototype.observe = () => undefined;
      });
      await page.goto("/");
      await scenarioCard(page, "small_town_1997").tap();
      await page.getByRole("button", { name: "Nuova partita" }).tap();
      await page.locator(".stat-toggle").focus();
      await page.keyboard.press("Enter");
      const panel = page.locator("#stats-panel");
      await expect(panel).toBeVisible();
      const before = await scrollY(page);
      await page.keyboard.press("Tab");
      await expect(panel).toBeFocused();
      expect(await scrollY(page)).toBe(before);
    });

    test("closes if the focus leaves as soon as it opens", async ({ page }) => {
      await page.goto("/");
      await scenarioCard(page, "small_town_1997").tap();
      await page.getByRole("button", { name: "Nuova partita" }).tap();
      const toggle = page.locator(".stat-toggle");
      await toggle.focus();
      // Moves the focus right after the render that opens the panel, before
      // the browser paints it.
      await toggle.evaluate((button) => {
        new MutationObserver((_, observer) => {
          observer.disconnect();
          document.querySelector<HTMLElement>(".actions .card button")?.focus();
        }).observe(button, { attributeFilter: ["aria-expanded"] });
      });
      await page.keyboard.press("Enter");
      await expect(page.locator(".actions .card button").first()).toBeFocused();
      await expect(toggle).toHaveAttribute("aria-expanded", "false");
      await expect(page.locator("#stats-panel")).toBeHidden();
    });
  });
}

for (const screen of [
  { name: "a phone on its side", width: 667, height: 331, text: 16 },
  {
    name: "a phone on its side, large text",
    width: 667,
    height: 375,
    text: 32,
  },
  { name: "a desktop at 400% zoom", width: 320, height: 256, text: 16 },
]) {
  test(`the open stats panel has room for the stats on ${screen.name}`, async ({
    page,
  }) => {
    // The text size of the browser settings, which media queries follow too.
    const session = await page.context().newCDPSession(page);
    await session.send("Page.enable");
    await session.send("Page.setFontSizes", {
      fontSizes: { standard: screen.text },
    });
    await page.setViewportSize(screen);
    await page.goto("/");
    await newGame(page, "outrage_bubble", "1997");
    await page.locator(".actions .card button").first().click();
    await expect(page.locator(".game")).toContainText("turno 1 di");
    await page
      .locator(".actions")
      .first()
      .evaluate((element) => {
        element.scrollIntoView();
      });

    const before = await scrollY(page);
    await page.locator(".stat-toggle").click();
    const panel = page.locator("#stats-panel");
    await expect(panel).toBeVisible();
    expect(await scrollY(page)).toBe(before);
    const box = await panel.boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(screen.height / 2);
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(
      screen.height,
    );
    // The rank, which the panel covers on so short a screen, is in it.
    await expect(panel).toContainText("Grado 0");
    await expect(panel.getByText("Grado 0")).toBeVisible();
  });
}
