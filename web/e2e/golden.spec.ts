import { readFileSync } from "node:fs";
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { expect, type Locator, type Page, test } from "@playwright/test";

import { scenarioCard } from "./start";

/** The golden trajectory the web game must reproduce (AGENTS.md §6). */
const CASE = "tabboz_1997_study_failure";

interface GoldenStep {
  readonly state: {
    readonly stats: readonly number[];
    readonly status: string;
    readonly step: number;
  };
}

interface Golden {
  readonly scenario_path: string;
  readonly seed: string;
  readonly actions: readonly number[];
  readonly expected: readonly GoldenStep[];
}

interface Scenario {
  readonly id: string;
  readonly name: string;
  readonly stats: readonly {
    readonly label: string;
    readonly observable?: boolean;
    readonly listed?: boolean;
  }[];
  readonly actions: readonly { readonly id: string; readonly label: string }[];
}

function readJson(path: string): unknown {
  return JSON.parse(readFileSync(path, "utf8"));
}

const goldenPath = fileURLToPath(
  new URL(`../../tests/golden/${CASE}.json`, import.meta.url),
);
const golden = readJson(goldenPath) as Golden;
const scenario = readJson(
  join(dirname(goldenPath), golden.scenario_path),
) as Scenario;

/** The ending headings of the `it` interface table, by game status. */
const ENDINGS: Readonly<Record<string, string>> = {
  victory: "Hai vinto!",
  failure: "Hai perso.",
  truncated: "Tempo scaduto.",
};

/**
 * Moves the focus to `target` with the Tab key alone, as a keyboard user
 * would, and fails if it can't be reached.
 */
async function tabTo(page: Page, target: Locator): Promise<void> {
  for (let presses = 0; presses < 100; presses += 1) {
    if (await target.evaluate((node) => node === document.activeElement)) {
      return;
    }
    await page.keyboard.press("Tab");
  }
  throw new Error("the Tab key never reached the target");
}

/**
 * The listed stats on screen, as the meters report them. On a phone the
 * stats are a bar that each step closes: open the whole panel first, from
 * the keyboard.
 */
async function expectStats(
  page: Page,
  game: Locator,
  stats: readonly number[],
) {
  const toggle = game.getByRole("button", { name: "Tutte" });
  if (await toggle.isVisible()) {
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await tabTo(page, toggle);
    await page.keyboard.press("Enter");
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
  }
  for (const [index, stat] of scenario.stats.entries()) {
    if (stat.observable === false || stat.listed === false) {
      continue;
    }
    await expect(
      game.getByRole("meter", { name: stat.label, exact: true }),
    ).toHaveAttribute("value", String(stats[index]));
  }
}

test("replays the golden trajectory with the keyboard only", async ({
  page,
}, testInfo) => {
  await page.goto("/");
  await page.evaluate(() => {
    localStorage.clear();
  });
  await page.reload();

  // The new-game form, filled and submitted from the keyboard.
  await tabTo(page, page.locator('input[name="scenario"]:checked'));
  // The arrow keys go round the cards until the scenario is chosen; the
  // list is short, so 20 presses cover it.
  const card = scenarioCard(page, scenario.id);
  for (let presses = 0; presses < 20; presses += 1) {
    if (await card.isChecked()) {
      break;
    }
    await page.keyboard.press("ArrowDown");
  }
  await expect(card).toBeChecked();
  await tabTo(page, page.locator("form summary"));
  await page.keyboard.press("Enter");
  await tabTo(page, page.getByLabel("Seed"));
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.type(golden.seed);
  await page.keyboard.press("Enter");

  const game = page.getByRole("region", { name: scenario.name });
  await expect(game).toBeVisible();

  for (const [index, action] of golden.actions.entries()) {
    const expected = golden.expected[index];
    const label = scenario.actions[action]?.label;
    if (expected === undefined || label === undefined) {
      throw new Error(`golden step ${String(index)} has no expectation`);
    }
    await tabTo(page, game.getByRole("button", { name: label, exact: true }));
    await page.keyboard.press("Enter");
    await expect(game).toContainText(`turno ${String(expected.state.step)} di`);
    await expectStats(page, game, expected.state.stats);
  }

  const last = golden.expected.at(-1)?.state;
  if (last === undefined) {
    throw new Error("the golden file has no steps");
  }
  // Not checked for focus: on a phone the test has just opened the stats
  // panel, which moved it (play.spec.ts checks the focus on the ending).
  await expect(
    game.getByRole("heading", { name: ENDINGS[last.status] ?? last.status }),
  ).toBeVisible();

  // Download the record from the end screen, still by keyboard, and keep
  // it: CI replays it with `tabboz replay` (issue #169).
  const download = page.waitForEvent("download");
  await tabTo(
    page,
    game.getByRole("button", { name: "Scarica la registrazione" }),
  );
  await page.keyboard.press("Enter");
  const file = await download;
  const record = readFileSync(await file.path(), "utf8");
  expect(JSON.parse(record)).toMatchObject({
    format: 1,
    scenario: scenario.id,
    seed: golden.seed,
    actions: golden.actions.map((action) => scenario.actions[action]?.id),
    final_state: { stats: last.stats, status: last.status, step: last.step },
  });

  const saved = join(
    testInfo.project.outputDir,
    "records",
    `${CASE}-${testInfo.project.name}.json`,
  );
  await mkdir(dirname(saved), { recursive: true });
  await writeFile(saved, record);
  await testInfo.attach("record", { path: saved });
});
