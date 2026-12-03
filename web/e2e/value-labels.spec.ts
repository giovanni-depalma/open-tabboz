import { expect, type Locator, test } from "@playwright/test";

/** The value the dashboard shows for the stat labelled `label`. */
function shown(game: Locator, label: string): Locator {
  return game
    .locator(".stats .stat")
    .filter({ has: game.page().getByText(label, { exact: true }) })
    .locator(".value");
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("outrage_bubble");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
});

test("shows the names the scenario gives to stat values", async ({ page }) => {
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });

  await expect(shown(game, "Giorno")).toHaveText("martedì");
  await expect(shown(game, "Fascia oraria")).toHaveText("mattina");
  await expect(shown(game, "Grado nella bolla")).toHaveText(
    "Pensionato qualunque",
  );
  // The meter keeps the number and reads the name out.
  const weekday = game.getByRole("meter", { name: "Giorno", exact: true });
  await expect(weekday).toHaveAttribute("value", "1");
  await expect(weekday).toHaveAttribute("aria-valuetext", "martedì");

  // A stat without value labels shows its number, as before.
  await expect(shown(game, "Legami familiari")).toHaveText("10");
  const ties = game.getByRole("meter", { name: "Legami familiari" });
  await expect(ties).not.toHaveAttribute("aria-valuetext");

  // The next turn names the values in the dashboard and in the log.
  await game.locator(".post").getByRole("button").first().click();
  await expect(game).toContainText("turno 1 di");
  await expect(shown(game, "Fascia oraria")).toHaveText("pomeriggio");
  await expect(
    game.locator(".latest .cause-per_step .changes li"),
  ).toContainText(["Fascia oraria mattina → pomeriggio"]);
  // The bar still pulses, but no badge shows a number between two names.
  const slot = game
    .locator(".stats .stat")
    .filter({ has: page.getByText("Fascia oraria", { exact: true }) });
  await expect(slot.locator(".bar")).toHaveClass(/\bchanged\b/);
  await expect(slot.locator(".pop")).toHaveCount(0);
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, reducedMotion: "reduce" });

  test("names the values in the bar of changed stats", async ({ page }) => {
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    await game.locator(".post").getByRole("button").first().click();
    await expect(game).toContainText("turno 1 di");
    const changed = game.getByRole("list", {
      name: "Cambiate nell'ultimo turno",
    });
    await expect(
      changed.getByRole("listitem").filter({ hasText: "Fascia oraria" }),
    ).toHaveText("Fascia oraria pomeriggio");
  });
});
