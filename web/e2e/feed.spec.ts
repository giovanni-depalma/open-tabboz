import { readFileSync } from "node:fs";

import { expect, type Page, test } from "@playwright/test";

interface Scenario {
  readonly cards: readonly { readonly id: string; readonly label: string }[];
  readonly actions: readonly {
    readonly label: string;
    readonly card?: string;
    readonly answers?: string;
  }[];
  readonly events: readonly { readonly id: string; readonly label: string }[];
}

// The scenario as the game bundles it, to tell which post a reaction is for.
const outrage = JSON.parse(
  readFileSync(
    new URL("../../scenarios/outrage_bubble.json", import.meta.url),
    "utf8",
  ),
) as Scenario;

/** The card id of each reaction, by action label. */
const cardOf = new Map(
  outrage.actions.flatMap((action) =>
    action.card === undefined ? [] : [[action.label, action.card] as const],
  ),
);

async function startGame(page: Page, scenario: string, seed: string) {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption(scenario);
  await page.getByLabel("Seed").fill(seed);
  await page.getByRole("button", { name: "Nuova partita" }).click();
}

test("each post carries its own reactions", async ({ page }) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  const posts = game.locator(".post");

  for (let step = 0; step < 3; step += 1) {
    await expect(posts.first()).toBeVisible();
    const feed: string[] = [];
    for (const post of await posts.all()) {
      const label = await post.getByRole("heading", { level: 4 }).innerText();
      const card = outrage.cards.find((candidate) => candidate.label === label);
      expect(card, label).toBeDefined();
      feed.push(card?.id ?? "");
      // Every button of a post is a reaction to that post.
      for (const button of await post.getByRole("button").all()) {
        expect(cardOf.get(await button.innerText())).toBe(card?.id);
      }
    }
    // The static menu holds no reaction to a post in the feed.
    const menu = game
      .getByRole("heading", { name: "E adesso che si fa?" })
      .locator("xpath=following-sibling::ul[1]");
    for (const button of await menu.getByRole("button").all()) {
      const card = cardOf.get(await button.innerText());
      expect(card === undefined || !feed.includes(card)).toBe(true);
    }
    // Reactions to posts that are not in the feed are not listed. With seed
    // 1997 most cards are out of the feed at every one of these steps.
    await expect(game.locator(".choices > .note")).toHaveText(
      "Le reazioni ai post che non sono nel feed sono nascoste.",
    );
    for (const line of await game.locator(".blocked li").allTextContents()) {
      const blockers = line.slice(line.indexOf(": ") + 2).split("; ");
      expect(
        blockers.every((blocker) => blocker.endsWith(" non è nel feed")),
        line,
      ).toBe(false);
    }

    // Taking a reaction plays the step.
    const reaction = posts.getByRole("button").first();
    const label = await reaction.innerText();
    await reaction.click();
    await expect(game).toContainText(`turno ${String(step + 1)} di`);
    await expect(
      game
        .locator(".latest")
        .getByRole("heading", { name: `La tua azione: ${label}` }),
    ).toBeVisible();
  }
});

test("a scenario without a feed has no posts", async ({ page }) => {
  await startGame(page, "tabboz_1997", "1997");
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  await expect(
    game.getByRole("heading", { name: "E adesso che si fa?" }),
  ).toBeVisible();
  await expect(game.getByRole("button", { name: "Studiare" })).toBeVisible();
  await expect(game.locator(".feed")).toHaveCount(0);
  await expect(game.locator(".choices > .note")).toHaveCount(0);
});

/** The labels of the posts on screen, top to bottom. */
async function postLabels(page: Page): Promise<string[]> {
  return page
    .locator(".post")
    .getByRole("heading", { level: 4 })
    .allInnerTexts();
}

test("the least recently seen posts come first", async ({ page }) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  const posts = game.locator(".post");

  let previous: string[] = [];
  let mixed = 0;
  for (let step = 0; step < 8; step += 1) {
    await expect(game).toContainText(`turno ${String(step)} di`);
    await expect(posts.first()).toBeVisible();
    const shown = await postLabels(page);
    // A post that was not in the previous feed was seen less recently than
    // one that was, so it is shown above it.
    const repeated = shown.map((label) => previous.includes(label));
    const firstRepeated = repeated.indexOf(true);
    if (firstRepeated !== -1) {
      expect(repeated.slice(firstRepeated), shown.join(" | ")).not.toContain(
        false,
      );
      if (firstRepeated > 0) {
        mixed += 1;
      }
    }
    previous = shown;
    const first = posts.first().getByRole("button").first();
    await expect(first).toBeVisible();
    await first.click();
  }
  // With seed 1997 some feeds mix new and repeated posts.
  expect(mixed).toBeGreaterThan(0);

  // A resumed game rebuilds the history, so it shows the same order.
  await expect(game).toContainText("turno 8 di");
  const before = await postLabels(page);
  await page.reload();
  await page.getByLabel("Scenario").selectOption("outrage_bubble");
  await page
    .getByRole("button", { name: "Riprendi la partita salvata" })
    .click();
  await expect(game).toContainText("turno 8 di");
  expect(await postLabels(page)).toEqual(before);
});

test("a post explains its blocked reactions", async ({ page }) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  const notes = game.locator(".post .post-blocked");

  // Play the first reaction until an encounter is open: its reactions are
  // then blocked while the encounter waits for an answer.
  for (let step = 0; step < 40 && (await notes.count()) === 0; step += 1) {
    await expect(game).toContainText(`turno ${String(step)} di`);
    const first = game.locator(".post, .actions").getByRole("button").first();
    await first.click();
    await expect(game).toContainText(`turno ${String(step + 1)} di`);
  }
  await expect(notes.first()).toBeVisible();

  const status = "In sospeso: qualcuno aspetta una risposta";
  for (const note of await notes.all()) {
    // The count, then each reason once.
    const text = await note.innerText();
    expect(text).toMatch(/^\d+ reazion[ei] non disponibil[ei]: /);
    const reasons = text.slice(text.indexOf(": ") + 2).split("; ");
    expect(reasons).toContain(`Non mentre: ${status}`);
    expect(new Set(reasons).size).toBe(reasons.length);
  }
  // The blocked reactions to a post in the feed are not listed again.
  const feed = (
    await game
      .locator(".post")
      .getByRole("heading", { level: 4 })
      .allInnerTexts()
  ).map((label) => outrage.cards.find((card) => card.label === label)?.id);
  for (const line of await game.locator(".blocked li").allTextContents()) {
    const card = cardOf.get(line.slice(0, line.indexOf(": ")));
    expect(card === undefined || !feed.includes(card), line).toBe(true);
  }
});

test("an open encounter shows its answers above the feed", async ({ page }) => {
  await startGame(page, "outrage_bubble", "1997");
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  const encounter = game.locator(".encounter");
  const label =
    outrage.events.find((event) => event.id === "bike_lane_overnight")?.label ??
    "";
  const answers = outrage.actions
    .filter((action) => action.answers === "bike_lane_overnight")
    .map((action) => action.label);
  expect(answers).toHaveLength(3);

  // Seed 1997 opens bike_lane_overnight on step 2, whatever the first
  // reaction taken on each turn.
  for (let step = 0; step < 2; step += 1) {
    await expect(game).toContainText(`turno ${String(step)} di`);
    await expect(encounter).toHaveCount(0);
    await game.locator(".post").getByRole("button").first().click();
  }
  await expect(game).toContainText("turno 2 di");

  // One block, named after the encounter, with the event's text from the
  // log, holding exactly its answers.
  await expect(encounter).toHaveCount(1);
  await expect(encounter.getByText("Tocca a te")).toBeVisible();
  await expect(encounter.getByRole("heading", { level: 3 })).toHaveText(label);
  const fired = game
    .locator(".latest .cause-event")
    .filter({ hasText: label })
    .locator("p");
  const text = await fired.first().innerText();
  await expect(encounter.getByText(text)).toBeVisible();
  // Its legal answers are buttons, in scenario order; the others are
  // explained under them (on this seed one needs a condition).
  const buttons = await encounter.getByRole("button").allInnerTexts();
  expect(buttons.length).toBeGreaterThan(0);
  expect(buttons).toEqual(answers.filter((answer) => buttons.includes(answer)));
  const held = answers.length - buttons.length;
  if (held > 0) {
    await expect(encounter.locator(".encounter-blocked")).toContainText(
      held === 1
        ? "1 risposta non disponibile: "
        : `${String(held)} risposte non disponibili: `,
    );
  }

  // First on screen: above the feed and the static menu, which do not
  // repeat the answers; the keyboard is on the first answer.
  const choices = game.locator(".choices");
  await expect(choices.locator(":scope > *").first()).toHaveClass("encounter");
  const encounterBox = await encounter.boundingBox();
  const feedBox = await game.locator(".feed").boundingBox();
  expect(encounterBox).not.toBeNull();
  expect(feedBox).not.toBeNull();
  expect(encounterBox?.y ?? 0).toBeLessThan(feedBox?.y ?? 0);
  for (const answer of buttons) {
    await expect(choices.getByRole("button", { name: answer })).toHaveCount(1);
  }
  await expect(encounter.getByRole("button").first()).toBeFocused();

  // Taking an answer resolves the encounter: the block is gone.
  await encounter.getByRole("button").first().click();
  await expect(game).toContainText("turno 3 di");
  await expect(encounter).toHaveCount(0);
});
