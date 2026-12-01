import { readFile } from "node:fs/promises";

import { type Download, expect, type Page, test } from "@playwright/test";

const KEY = "open-tabboz:game:tabboz_1997";

function game(page: Page) {
  return page.getByRole("region", { name: "Tre mesi da tabbozzo" });
}

/** Clicks the download button of the game on screen and reads the file. */
async function download(page: Page): Promise<{ file: Download; text: string }> {
  const button = game(page).getByRole("button", {
    name: "Scarica la registrazione",
  });
  // During the game the button is in the game info, closed after a step.
  if (!(await button.isVisible())) {
    await game(page).getByText("Partita", { exact: true }).click();
  }
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    button.click(),
  ]);
  return { file, text: await readFile(await file.path(), "utf8") };
}

/** The record the engine returned for the last step, as saved by the game. */
async function savedRecord(page: Page): Promise<string | null> {
  return page.evaluate((key) => localStorage.getItem(key), KEY);
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    localStorage.clear();
  });
  await page.reload();
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
});

test("downloads the record of a finished game", async ({ page }) => {
  const study = game(page).getByRole("button", { name: "Studiare" });
  const ending = game(page).locator(".ending h3");
  let steps = 0;
  while (!(await ending.isVisible())) {
    await study.click();
    steps += 1;
    await expect(game(page)).toContainText(`turno ${String(steps)} di 89`);
    expect(steps).toBeLessThanOrEqual(89);
  }

  const { file, text } = await download(page);

  expect(file.suggestedFilename()).toBe("tabboz_1997-1997.json");
  // The file is exactly the string `record()` returned, not a rebuilt copy.
  expect(text).toBe(await savedRecord(page));
  expect(JSON.parse(text)).toMatchObject({
    format: 1,
    scenario: "tabboz_1997",
    seed: "1997",
    actions: Array.from({ length: steps }, () => "study"),
  });
});

test("downloads the record of an unfinished game", async ({ page }) => {
  await game(page).getByRole("button", { name: "Studiare" }).click();
  await game(page)
    .getByRole("button", { name: "Bigiare e andare in piazzetta" })
    .click();
  await expect(game(page)).toContainText("turno 2 di 89");

  const { file, text } = await download(page);

  expect(file.suggestedFilename()).toBe("tabboz_1997-1997.json");
  expect(text).toBe(await savedRecord(page));
  expect(JSON.parse(text)).toMatchObject({
    format: 1,
    scenario: "tabboz_1997",
    seed: "1997",
    actions: ["study", "hang_out"],
  });
  // Downloading does not change the game.
  await expect(game(page)).toContainText("turno 2 di 89");
});

test("downloads the record of a resumed game", async ({ page }) => {
  await game(page).getByRole("button", { name: "Studiare" }).click();
  await expect(game(page)).toContainText("turno 1 di 89");

  await page.reload();
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
  await expect(game(page)).toContainText("Seed 1997 · turno 1 di 89");

  const { file, text } = await download(page);

  // The seed of the file name comes from the record, not from the launcher.
  expect(file.suggestedFilename()).toBe("tabboz_1997-1997.json");
  expect(text).toBe(await savedRecord(page));
  expect(JSON.parse(text)).toMatchObject({
    format: 1,
    scenario: "tabboz_1997",
    seed: "1997",
    actions: ["study"],
  });
});
