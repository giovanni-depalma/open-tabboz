import { expect, test } from "@playwright/test";

test("starts tabboz_1997 with seed 1997 and links to the source", async ({
  page,
}) => {
  await page.goto("/");

  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "New game" }).click();

  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  await expect(game).toBeVisible();
  await expect(game).toContainText("Seed 1997 · step 0 of 89");

  const source = page.getByRole("link", { name: "Source code" });
  await expect(source).toHaveAttribute(
    "href",
    "https://github.com/giovanni-depalma/open-tabboz",
  );
});

test("rejects a seed outside the u64 range", async ({ page }) => {
  await page.goto("/");

  await page.getByLabel("Seed").fill("18446744073709551616");
  await page.getByRole("button", { name: "New game" }).click();

  await expect(page.getByRole("alert")).toContainText(
    "The seed must be a whole number",
  );
  await expect(page.getByRole("region")).toHaveCount(0);
});
