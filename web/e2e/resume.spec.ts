import { expect, type Page, test } from "@playwright/test";

const KEY = "open-tabboz:game:tabboz_1997";

async function startGame(page: Page) {
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
}

function game(page: Page) {
  return page.getByRole("region", { name: "Tre mesi da tabbozzo" });
}

/** The value of every stat meter on screen, by name. */
async function meters(page: Page): Promise<Record<string, string | null>> {
  const values: Record<string, string | null> = {};
  for (const meter of await game(page).getByRole("meter").all()) {
    const name = await meter.getAttribute("aria-labelledby");
    values[name ?? ""] = await meter.getAttribute("value");
  }
  return values;
}

async function playTurns(page: Page) {
  await game(page).getByRole("button", { name: "Studiare" }).click();
  await game(page)
    .getByRole("button", { name: "Bigiare e andare in piazzetta" })
    .click();
  await game(page).getByRole("button", { name: "Studiare" }).click();
  await expect(game(page)).toContainText("Seed 1997 · turno 3 di 89");
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    localStorage.clear();
  });
  await page.reload();
});

test("resumes a game after a reload", async ({ page }) => {
  await startGame(page);
  await playTurns(page);
  const before = await meters(page);
  expect(Object.keys(before).length).toBeGreaterThan(0);

  await page.reload();
  await expect(game(page)).toHaveCount(0);
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();

  await expect(game(page)).toContainText("Seed 1997 · turno 3 di 89");
  expect(await meters(page)).toEqual(before);
  // The offer is gone while the resumed game is on screen.
  await expect(
    page.getByRole("button", { name: "Riprendi la partita salvata" }),
  ).toHaveCount(0);

  // The resumed game keeps its history: the next step is saved on top of it.
  await game(page).getByRole("button", { name: "Studiare" }).click();
  await expect(game(page)).toContainText("turno 4 di 89");
  const record = await page.evaluate((key) => localStorage.getItem(key), KEY);
  expect(JSON.parse(record ?? "null")).toMatchObject({
    scenario: "tabboz_1997",
    seed: "1997",
    actions: ["study", "hang_out", "study", "study"],
  });
});

test("a new game deletes the saved one", async ({ page }) => {
  await startGame(page);
  await playTurns(page);
  await page.getByRole("button", { name: "Nuova partita" }).click();
  await expect(game(page)).toContainText("turno 0 di 89");
  expect(await page.evaluate((key) => localStorage.getItem(key), KEY)).toBe(
    null,
  );
});

test("drops a tampered saved game and says why", async ({ page }) => {
  await startGame(page);
  await playTurns(page);
  await page.evaluate((key) => {
    const record = JSON.parse(localStorage.getItem(key) ?? "{}") as {
      actions: string[];
    };
    record.actions[0] = "fly_to_the_moon";
    localStorage.setItem(key, JSON.stringify(record));
  }, KEY);

  await page.reload();
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();

  await expect(page.getByRole("alert")).toContainText(
    "Non è stato possibile riprendere la partita salvata, che è stata " +
      'eliminata: actions[0]: unknown action "fly_to_the_moon"',
  );
  await expect(game(page)).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Riprendi la partita salvata" }),
  ).toHaveCount(0);
  expect(await page.evaluate((key) => localStorage.getItem(key), KEY)).toBe(
    null,
  );
});

test("plays without saving when storage is blocked", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "localStorage", {
      get() {
        throw new DOMException("blocked", "SecurityError");
      },
    });
  });
  await page.reload();
  await startGame(page);
  await playTurns(page);
  await expect(page.getByRole("alert")).toHaveCount(0);
});
