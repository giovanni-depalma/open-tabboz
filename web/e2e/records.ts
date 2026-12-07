import { readFileSync } from "node:fs";

import type { Page } from "@playwright/test";

/**
 * Resumes a recorded game, through the saved-game flow.
 *
 * The records in `records/` hold no final state: the engine replays their
 * actions on resume. `rank_candidate.json` is an outrage_bubble game on seed
 * 1 that reaches grade 1 at step 5 and the last rank at step 132, with two
 * described perks active. After a balance change, check it from the repository root with
 * `cargo run -p tabboz-cli -- replay scenarios/outrage_bubble.json
 * web/e2e/records/rank_candidate.json`.
 *
 * @param page - The page, on any URL of the web game.
 * @param scenario - The id of the scenario the record was played on.
 * @param name - The record file in `records/`, without `.json`.
 * @param steps - How many of its actions to replay; all when omitted.
 */
export async function resumeRecord(
  page: Page,
  scenario: string,
  name: string,
  steps?: number,
): Promise<void> {
  const parsed = JSON.parse(
    readFileSync(new URL(`./records/${name}.json`, import.meta.url), "utf8"),
  ) as { actions: string[] };
  const record = JSON.stringify({
    ...parsed,
    actions: parsed.actions.slice(0, steps),
  });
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
