import { readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

/** The WCAG 2.1 A and AA rules, contrast included. */
const WCAG_AA = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"];

async function expectAccessible(page: Page) {
  const { violations, incomplete } = await new AxeBuilder({ page })
    .withTags(WCAG_AA)
    .analyze();
  expect(
    violations.map(({ id, nodes }) => ({ id, nodes: nodes.length })),
  ).toEqual([]);
  // axe cannot judge contrast over an image or a gradient and calls it
  // incomplete: text must sit on plain colors, so that it can be checked.
  expect(
    incomplete
      .filter(({ id }) => id === "color-contrast")
      .flatMap(({ nodes }) => nodes.map(({ target }) => target.join(" "))),
  ).toEqual([]);
}

/**
 * The ending fixtures: records without a final state, so the engine replays
 * their actions on resume and reaches the ending again. They depend on the
 * balance of the bundled scenarios: `victory` plays tabboz_1997 on seed 0
 * with the cycle hang_out, study, work_bar; `failure` studies on seed 0
 * until Zarria runs out; `truncated` is a random outrage_bubble game (seed
 * 0) that reached its last step; `isolation` is a random outrage_bubble
 * game (seed 4) lost at step 63 to a suspension and then the isolation
 * ending. After a scenario change, check them from the repository root
 * with `cargo run -p tabboz-cli -- replay scenarios/<scenario>.json
 * web/e2e/endings/<file>.json`, and record a new one with
 * `tabboz play --record` (dropping `final_state`) if the ending moved.
 */
const ENDINGS = [
  {
    status: "victory",
    scenario: "tabboz_1997",
    heading: "Hai vinto!",
    quip: "Contro ogni pronostico",
    // tabboz_1997 ends on its stats, without an ending event.
    events: [],
    bare: [],
  },
  {
    status: "failure",
    scenario: "tabboz_1997",
    heading: "Hai perso.",
    quip: "Rialzati, che il pavimento è freddo.",
    events: [],
    bare: [],
  },
  {
    status: "truncated",
    scenario: "outrage_bubble",
    heading: "Tempo scaduto.",
    quip: "Il calendario è finito",
    events: [
      "Un nuovo giorno",
      "Il pubblico dimentica",
      "Una nuova settimana",
      "Fine del trimestre",
    ],
    bare: ["Un nuovo giorno", "Una nuova settimana"],
  },
] as const;

/** Resumes the game a fixture record holds, through the saved-game flow. */
async function resumeEnding(page: Page, file: string, scenario: string) {
  const record = readFileSync(
    new URL(`./endings/${file}.json`, import.meta.url),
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

async function startGame(page: Page) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
  return page.getByRole("region", { name: "Tre mesi da tabbozzo" });
}

test.describe("with reduced motion", () => {
  test.use({ colorScheme: "light", reducedMotion: "reduce" });

  test("the picker passes the WCAG AA checks", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByLabel("Scenario")).toBeVisible();
    await expectAccessible(page);
  });

  test("the game screen passes the WCAG AA checks", async ({ page }) => {
    const game = await startGame(page);
    await game.getByRole("button", { name: "Studiare" }).click();
    await game.getByRole("button", { name: "Studiare" }).click();
    await game.getByText("Turni precedenti (1)").click();
    await expect(game.locator(".pop").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("a turn with an event and blocked reactions passes the WCAG AA checks", async ({
    page,
  }) => {
    await page.goto("/");
    await page.getByLabel("Scenario").selectOption("outrage_bubble");
    await page.getByLabel("Seed").fill("1997");
    await page.getByRole("button", { name: "Nuova partita" }).click();
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    const event = game.locator(".latest .cause-event");
    const note = game.locator(".post-blocked");
    // Play the first action until a turn shows both.
    for (
      let step = 0;
      step < 60 && ((await event.count()) === 0 || (await note.count()) === 0);
      step += 1
    ) {
      await expect(game).toContainText(`turno ${String(step)} di`);
      await game.locator(".post, .actions").getByRole("button").first().click();
      await expect(game).toContainText(`turno ${String(step + 1)} di`);
    }
    await expect(event.first()).toBeVisible();
    await expect(note.first()).toBeVisible();
    await expectAccessible(page);
  });

  test("a turn with an open encounter passes the WCAG AA checks", async ({
    page,
  }) => {
    await page.goto("/");
    await page.getByLabel("Scenario").selectOption("outrage_bubble");
    await page.getByLabel("Seed").fill("376");
    await page.getByRole("button", { name: "Nuova partita" }).click();
    const game = page.getByRole("region", {
      name: "La bolla dell'indignazione",
    });
    // Seed 376 opens an encounter on step 2.
    for (let step = 0; step < 2; step += 1) {
      await expect(game).toContainText(`turno ${String(step)} di`);
      await game.locator(".post").getByRole("button").first().click();
    }
    await expect(game).toContainText("turno 2 di");
    await expect(game.locator(".encounter")).toBeVisible();
    await expectAccessible(page);
  });

  for (const ending of ENDINGS) {
    test(`the ${ending.status} screen is its own and passes the WCAG AA checks`, async ({
      page,
    }) => {
      await resumeEnding(page, ending.status, ending.scenario);
      const screen = page.locator(`.ending-${ending.status}`);
      await expect(
        screen,
        `e2e/endings/${ending.status}.json no longer ends in ${ending.status}: ` +
          "see the comment on ENDINGS",
      ).toBeVisible();
      await expect(screen.getByRole("heading", { level: 3 })).toHaveText(
        ending.heading,
      );
      await expect(screen.locator(".quip")).toContainText(ending.quip);
      // The final step's events tell why the game ended.
      await expect(screen.locator(".ending-event h4")).toHaveText(
        ending.events,
      );
      // Events without a text are a bare line, not a box like the story.
      await expect(screen.locator(".ending-event.bare h4")).toHaveText(
        ending.bare,
      );
      // Only this ending's screen is on the page.
      await expect(page.locator(".ending")).toHaveCount(1);
      await expectAccessible(page);
    });
  }

  test("the end screen tells the events that ended the game", async ({
    page,
  }) => {
    await resumeEnding(page, "isolation", "outrage_bubble");
    const screen = page.locator(".ending-failure");
    await expect(screen).toBeVisible();
    // The suspension on the final step, then the ending it led to.
    await expect(screen.locator(".ending-event h4")).toHaveText([
      "Un nuovo giorno",
      "Sospeso da Urlami",
      "L'isolamento",
    ]);
    const isolation =
      "Bloccato da tutta la famiglia e sospeso da Urlami, tieni comizi da " +
      "solo alla fermata del tram.";
    await expect(screen.locator(".ending-event").last()).toContainText(
      isolation,
    );
    // The ending names the stat that triggered it, by its visible label.
    await expect(screen.locator(".ending-event").last()).toContainText(
      "I Legami familiari sono arrivati a zero",
    );
    // The routine new day has no text: a bare heading, not a box.
    await expect(screen.locator(".ending-event.bare h4")).toHaveText([
      "Un nuovo giorno",
    ]);
    // The turn panel keeps the event headings and their changes, but the
    // texts are only in the end screen.
    const latest = page.locator(".latest");
    await expect(latest).toContainText("L'isolamento");
    await expect(latest).not.toContainText(isolation);
    await expectAccessible(page);
  });

  test("the deltas stay on screen without animation", async ({ page }) => {
    const game = await startGame(page);
    await game.getByRole("button", { name: "Studiare" }).click();
    const zarria = game.locator(".stats div", { hasText: "Zarria" });
    await expect(zarria.locator(".pop span")).toHaveText(["−4", "−1"]);
    await expect(zarria.locator(".pop")).toHaveCSS("animation-name", "none");
    await expect(zarria.locator(".bar .ring")).toHaveCSS(
      "animation-name",
      "none",
    );
  });
});

test("a changed stat pulses and pops its deltas", async ({ page }) => {
  const game = await startGame(page);
  await game.getByRole("button", { name: "Studiare" }).click();

  const zarria = game.locator(".stats div", { hasText: "Zarria" });
  await expect(zarria.locator(".bar")).toHaveClass(/\bchanged\b/);
  await expect(zarria.locator(".bar .ring")).toHaveCSS(
    "animation-name",
    "pulse",
  );
  await expect(zarria.locator(".pop")).toHaveCSS("animation-name", "pop");
  // Soldi did not change: no pulse, no deltas.
  const cash = game.locator(".stats div", { hasText: "Soldi" });
  await expect(cash.locator(".bar")).not.toHaveClass(/\bchanged\b/);
  await expect(cash.locator(".pop")).toHaveCount(0);
});

test("colors each stat bar by its level", async ({ page }) => {
  const game = await startGame(page);
  // tabboz_1997 starts at Zarria 40/100, Soldi 50/1000, Rendimento 60/100.
  await expect(game.getByRole("meter", { name: "Zarria" })).toHaveClass(
    "level-mid",
  );
  await expect(game.getByRole("meter", { name: "Soldi" })).toHaveClass(
    "level-low",
  );
  await expect(
    game.getByRole("meter", { name: "Rendimento scolastico" }),
  ).toHaveClass("level-mid");
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 360, height: 740 }, reducedMotion: "reduce" });

  test("fits the screen and passes the WCAG AA checks", async ({ page }) => {
    const game = await startGame(page);
    await game.getByRole("button", { name: "Studiare" }).click();
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
    await expectAccessible(page);
  });
});
