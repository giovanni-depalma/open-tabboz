import AxeBuilder from "@axe-core/playwright";
import { devices, expect, type Page, test } from "@playwright/test";

/** Drags a finger up by `distance` pixels, from near the bottom edge. */
async function swipeUp(page: Page, distance: number) {
  const size = page.viewportSize();
  if (size === null) {
    throw new Error("the page has no viewport");
  }
  const session = await page.context().newCDPSession(page);
  const x = size.width / 2;
  const start = size.height * 0.8;
  const touch = (type: string, y?: number) =>
    session.send("Input.dispatchTouchEvent", {
      type: type as "touchStart",
      touchPoints: y === undefined ? [] : [{ x, y }],
    });
  await touch("touchStart", start);
  for (let moved = 0; moved <= distance; moved += 20) {
    await touch("touchMove", start - moved);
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
        await page.getByLabel("Scenario").selectOption("small_town_1997");
        await page.getByLabel("Seed").fill("1997");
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
          await swipeUp(page, viewport.height / 2);
          expect(await left()).toBeLessThanOrEqual(1);
        }).toPass();
        // ...and further ones do not move the page behind them.
        await swipeUp(page, viewport.height / 2);
        await swipeUp(page, viewport.height / 2);
        await expect(toggle).toBeInViewport({ ratio: 1 });
        expect(await scrollY(page)).toBe(before);

        // One tap closes it, with the page where it was.
        await toggle.tap();
        await expect(panel).toBeHidden();
        expect(await scrollY(page)).toBe(before);
      });
    }

    test("scrolls with the keyboard", async ({ page }) => {
      await page.goto("/");
      await page.getByLabel("Scenario").selectOption("small_town_1997");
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
    });
  });
}
