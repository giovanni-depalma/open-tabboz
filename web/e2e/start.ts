import type { Locator, Page } from "@playwright/test";

/**
 * The radio button of a scenario card on the start screen.
 *
 * @param page - The page.
 * @param scenario - The id of the scenario.
 * @returns Its locator.
 */
export function scenarioCard(page: Page, scenario: string): Locator {
  return page.locator(`input[name="scenario"][value="${scenario}"]`);
}

/**
 * Opens the advanced options if they are closed, and fills in the seed.
 *
 * @param page - The page, with the start form on screen.
 * @param seed - The seed to type.
 */
export async function fillSeed(page: Page, seed: string): Promise<void> {
  const field = page.getByLabel("Seed");
  if (!(await field.isVisible())) {
    await page.locator("form summary").click();
  }
  await field.fill(seed);
}

/**
 * Starts a new game from the start screen.
 *
 * @param page - The page, with the start form on screen.
 * @param scenario - The id of the scenario to play.
 * @param seed - Its seed; the random one on the form when omitted.
 */
export async function newGame(
  page: Page,
  scenario: string,
  seed?: string,
): Promise<void> {
  await scenarioCard(page, scenario).check();
  if (seed !== undefined) {
    await fillSeed(page, seed);
  }
  await page
    .getByRole("button", { name: /^(Nuova partita|New game)$/ })
    .click();
}

/**
 * Resumes the saved game of a scenario from the start screen.
 *
 * @param page - The page, with the start form on screen.
 * @param scenario - The id of the scenario; it must be written in Italian.
 */
export async function resumeGame(page: Page, scenario: string): Promise<void> {
  await scenarioCard(page, scenario).check();
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
}
