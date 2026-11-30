import { expect, test } from "@playwright/test";

test("starts tabboz_1997 with seed 1997 and links to the source", async ({
  page,
}) => {
  await page.goto("/");

  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();

  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  await expect(game).toBeVisible();
  await expect(game).toContainText("Seed 1997 · turno 0 di 89");
  // tabboz_1997 is written in Italian, so the interface speaks Italian too.
  await expect(page.locator("html")).toHaveAttribute("lang", "it");
  await expect(game).toHaveAttribute("lang", "it");

  const source = page.getByRole("link", { name: "Codice sorgente" });
  await expect(source).toHaveAttribute(
    "href",
    "https://github.com/giovanni-depalma/open-tabboz",
  );
});

test("rejects a seed outside the u64 range", async ({ page }) => {
  await page.goto("/");

  await page.getByLabel("Seed").fill("18446744073709551616");
  await page.getByRole("button", { name: "Nuova partita" }).click();

  await expect(page.getByRole("alert")).toContainText(
    "Il seed deve essere un numero intero",
  );
  await expect(page.getByRole("region")).toHaveCount(0);
});
