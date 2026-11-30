import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "New game" }).click();
});

test("plays tabboz_1997 to the end with the keyboard", async ({ page }) => {
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  const study = game.getByRole("button", { name: "Studiare" });
  const ending = game.locator(".ending h3");
  await study.focus();

  // Study until the engine ends the game, whichever ending it reports.
  let steps = 0;
  while (!(await ending.isVisible())) {
    await expect(study).toBeFocused();
    await page.keyboard.press("Enter");
    steps += 1;
    await expect(game).toContainText(`step ${String(steps)} of 89`);
    expect(steps).toBeLessThanOrEqual(89);
  }

  await expect(ending).toBeFocused();
  await expect(ending).toHaveText(/^(You won!|Game over\.|Time is up\.)$/);
  await expect(game.getByRole("button")).toHaveCount(0);
  await expect(
    game.getByRole("heading", { name: `Step ${String(steps)}` }),
  ).toBeVisible();
  await expect(game.locator(".log > li")).toHaveCount(steps - 1);
});

test("explains an action that is not available", async ({ page }) => {
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  const hangOut = game.getByRole("button", {
    name: "Bigiare e andare in piazzetta",
  });

  // Soldi starts at 50 and each outing costs 10.
  for (let outing = 0; outing < 5; outing += 1) {
    await hangOut.click();
  }

  await expect(hangOut).toHaveCount(0);
  await expect(game.getByRole("button", { name: "Studiare" })).toBeFocused();
  await game.getByText("Unavailable actions (1)").click();
  await expect(game).toContainText(
    "Bigiare e andare in piazzetta: Needs Soldi ≥ 10",
  );
  const cash = game.getByRole("meter", { name: "Soldi" });
  await expect(cash).toHaveAttribute("min", "0");
  await expect(cash).toHaveAttribute("max", "1000");
  await expect(cash).toHaveAttribute("value", "0");
  await expect(game.locator(".latest")).toContainText(
    "Soldi 10 → 0 (−10) · action",
  );
});
