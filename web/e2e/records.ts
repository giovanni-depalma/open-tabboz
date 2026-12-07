import { readFileSync } from "node:fs";

import type { Page } from "@playwright/test";

/**
 * Resumes a recorded game, through the saved-game flow.
 *
 * The records in `records/` hold no final state: the engine replays their
 * actions on resume. `rank_candidate.json` is an outrage_bubble game on seed
 * 1 that reaches the last rank at step 132, with two described perks
 * active. After a balance change, check it from the repository root with
 * `cargo run -p tabboz-cli -- replay scenarios/outrage_bubble.json
 * web/e2e/records/rank_candidate.json`.
 *
 * @param page - The page, on any URL of the web game.
 * @param scenario - The id of the scenario the record was played on.
 * @param name - The record file in `records/`, without `.json`.
 */
export async function resumeRecord(
  page: Page,
  scenario: string,
  name: string,
): Promise<void> {
  const record = readFileSync(
    new URL(`./records/${name}.json`, import.meta.url),
    "utf8",
  );
  await page.goto("/");
  await page.evaluate(
    ([key, value]) => {
      localStorage.clear();
      localStorage.setItem(key, value);
    },
    [`open-tabboz:game:${scenario}`, record] as const,
  );
  await page.reload();
  await page.getByLabel("Scenario").selectOption(scenario);
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
}
