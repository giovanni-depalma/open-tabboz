import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";

import { fillSeed, scenarioCard } from "./start";

/**
 * Plays the fixture scenario `scenarios/picture_day.json`. On seed 1 the
 * first pose has a picture of its own outcome, and the event it causes does
 * not, so both the outcome picture and the fallback are on screen.
 */
const SEED = "1";

async function choose(page: Page) {
  await page.goto("/");
  await scenarioCard(page, "picture_day").check();
}

async function startGame(page: Page): Promise<Locator> {
  await choose(page);
  return start(page);
}

async function start(page: Page): Promise<Locator> {
  await fillSeed(page, SEED);
  await page.getByRole("button", { name: "New game" }).click();
  return page.getByRole("region", { name: "Picture day" });
}

/** Takes actions by label, waiting for each step to be over. */
async function take(game: Locator, from: number, labels: readonly string[]) {
  for (const [index, label] of labels.entries()) {
    await game.getByRole("button", { name: label, exact: true }).click();
    await expect(game).toContainText(`step ${String(from + index + 1)} of`);
  }
}

/** The `alt` texts of the images in a part of the page, in DOM order. */
function alts(part: Locator): Promise<string[]> {
  return part
    .getByRole("img")
    .evaluateAll((images) =>
      images.map((image) => image.getAttribute("alt") ?? ""),
    );
}

/** Checks that every image in a part of the page is loaded and shown as it is. */
async function expectPlainImages(part: Locator) {
  const images = part.locator("img");
  expect(await images.count()).toBeGreaterThan(0);
  for (const image of await images.all()) {
    await expect(image).toHaveCSS("filter", "none");
    await expect(image).toHaveCSS("image-rendering", "auto");
    await expect(image).toHaveCSS("object-fit", "contain");
    await expect(image).toHaveAttribute("lang", "en");
    await expect(image).not.toHaveJSProperty("naturalWidth", 0);
  }
}

async function expectNoViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(violations.map(({ id }) => id)).toEqual([]);
}

test.use({ reducedMotion: "reduce" });

test("the picker shows the cover next to the description", async ({ page }) => {
  await choose(page);
  const card = page.locator(".scenario-card", { hasText: "Picture day" });
  await expect(
    card.getByRole("img", { name: "A big camera on a pale wall." }),
  ).toBeVisible();
  await expect(card).toContainText("Dress up and pose");
  await expectPlainImages(card);
  await expectNoViolations(page);

  // A scenario without a cover shows its name and description only.
  const bare = page.locator(".scenario-card", {
    hasText: "Tre mesi da tabbozzo",
  });
  await expect(bare.getByRole("img")).toHaveCount(0);
  await expect(bare.locator(".scenario-description")).toBeVisible();
});

test("a new picture never shows the old one while it loads", async ({
  page,
}) => {
  const game = await startGame(page);
  await take(game, 0, ["Pose"]);
  const latest = game.locator(".latest");
  await expect(latest.getByRole("img")).toHaveCount(2);
  // A browser keeps painting the old file of an <img> whose `src` changes
  // until the new one arrives, so a new picture needs a new element.
  await latest.getByRole("img").evaluateAll((images) => {
    for (const image of images) {
      image.setAttribute("data-old", "");
    }
  });
  await take(game, 1, ["Pose"]);
  await expect(latest.getByRole("img")).toHaveCount(2);
  await expect(latest.locator("[data-old]")).toHaveCount(0);
});

test("the portrait stacks its layers in draw order", async ({ page }) => {
  const game = await startGame(page);
  const portrait = game.locator(".portrait");
  const base = "You, in a plain blue shirt.";
  await expect(portrait.getByRole("img")).toHaveCount(1);
  expect(await alts(portrait)).toEqual([base]);

  // Bought in the opposite order, and one of them twice.
  await take(game, 0, ["Buy the hat", "Buy the scarf", "Buy the scarf"]);
  await take(game, 3, ["Pose"]);
  await expect(portrait.getByRole("img")).toHaveCount(4);
  expect(await alts(portrait)).toEqual([
    base,
    "A red scarf.",
    "A green hat.",
    "Your eyes, full of light.",
  ]);
  // One on top of the other: the DOM order is then the paint order.
  const boxes = await Promise.all(
    (await portrait.getByRole("img").all()).map((image) => image.boundingBox()),
  );
  expect(boxes[0]).not.toBeNull();
  for (const box of boxes) {
    expect(box).toEqual(boxes[0]);
  }
});

test("a game shows the pictures of what happens", async ({ page }) => {
  const game = await startGame(page);
  // The post that shows the poster (a `has` locator is relative to it).
  const posterRole = { name: "A yellow poster." };
  const post = game.locator(".post", {
    has: page.getByRole("img", posterRole),
  });
  const poster = post.getByRole("img", posterRole);
  await expect(poster).toBeVisible();
  // A post's picture is a thumbnail beside its text, not a scene above it,
  // so that pictured posts don't push the actions off the screen.
  const thumbnail = await poster.boundingBox();
  // The text's box spans the post under the float: measure its first line.
  const firstLine = await post
    .locator("p:not(.post-blocked)")
    .first()
    .evaluate((paragraph) => {
      const range = document.createRange();
      range.selectNodeContents(paragraph);
      const line = range.getClientRects()[0];
      return line === undefined ? null : { x: line.left, y: line.top };
    });
  expect(thumbnail).not.toBeNull();
  expect(firstLine).not.toBeNull();
  if (thumbnail !== null && firstLine !== null) {
    expect(thumbnail.width).toBeLessThan(100);
    expect(thumbnail.y).toBeLessThanOrEqual(firstLine.y + 1);
    expect(thumbnail.x + thumbnail.width).toBeLessThanOrEqual(firstLine.x);
    // The reactions start below the thumbnail, with a gap.
    const reactions = await post.locator(".actions").boundingBox();
    expect(reactions).not.toBeNull();
    if (reactions !== null) {
      expect(reactions.y).toBeGreaterThanOrEqual(
        thumbnail.y + thumbnail.height + 8,
      );
    }
  }

  await take(game, 0, ["Pose"]);
  const latest = game.locator(".latest");
  // The outcome's picture replaces the action's; the event has its own.
  expect(await alts(latest)).toEqual([
    "A wide smile.",
    "A yellow lightning bolt.",
  ]);
  await expect(
    game.locator(".headline").getByRole("img", { name: "A pink star." }),
  ).toBeVisible();
  await expectPlainImages(page.locator(".game"));
  await expectNoViolations(page);

  await take(game, 1, ["Pose"]);
  // This outcome has no picture: the action's is shown.
  expect(await alts(latest)).toEqual([
    "You, arms wide open.",
    "An empty speech bubble.",
  ]);
  await expect(
    game
      .locator(".encounter")
      .getByRole("img", { name: "An empty speech bubble." }),
  ).toBeVisible();
  // Only the latest step has pictures, not the earlier ones.
  await game.getByText("Earlier steps (1)").click();
  await expect(game.locator(".history li").first()).toBeVisible();
  await expect(game.locator(".history").getByRole("img")).toHaveCount(0);
  await expectNoViolations(page);

  await take(game, 2, ["Say cheese", "Pose", "Pose", "Pose"]);
  const ending = game.locator(".ending-victory");
  await expect(
    ending.getByRole("img", { name: "Two hands clapping." }),
  ).toBeVisible();
  // The end screen tells the event: its picture is not shown twice.
  await expect(latest.locator(".cause-event").getByRole("img")).toHaveCount(0);
  await expectPlainImages(page.locator(".game"));
  await expectNoViolations(page);
});

test("owned items show their pictures, unless on the portrait", async ({
  page,
}) => {
  const game = await startGame(page);
  const owned = game.locator(".owned");
  await expect(owned).toHaveCount(0);

  await take(game, 0, ["Buy the balloon"]);
  const entry = owned.getByRole("listitem");
  await expect(entry).toHaveCount(1);
  await expect(entry).toHaveText("Balloon");
  await expect(
    entry.getByRole("img", { name: "A purple balloon." }),
  ).toBeVisible();
  await expect(owned.locator("p")).toHaveText("In your pockets:");
  // The step that bought it shows it too: small and beside the title, so
  // that a purchase does not push the actions off the screen.
  const latest = game.locator(".latest");
  expect(await alts(latest)).toEqual(["A purple balloon."]);
  await expectPlainImages(page.locator(".game"));
  await expectNoViolations(page);
  const picture = await latest.getByRole("img").boundingBox();
  const title = await latest.locator(".cause-action h4").boundingBox();
  expect(picture).not.toBeNull();
  expect(title).not.toBeNull();
  if (picture !== null && title !== null) {
    expect(picture.width).toBeLessThan(100);
    expect(picture.y).toBeLessThan(title.y + title.height);
    expect(title.y).toBeLessThan(picture.y + picture.height);
  }

  // The hat is drawn on the portrait: here it is only named.
  await take(game, 1, ["Buy the hat"]);
  await expect(owned.locator("p")).toHaveText("In your pockets: Hat");
  await expect(entry).toHaveCount(1);
  await expect(owned.getByRole("img")).toHaveCount(1);
  await expect(latest.getByRole("img")).toHaveCount(0);
  await expect(game.locator(".portrait").getByRole("img")).toHaveCount(2);
  await expectPlainImages(page.locator(".game"));
  await expectNoViolations(page);
});

test("a missing file leaves the game playable", async ({ page }) => {
  const missing: string[] = [];
  await page.route(
    /\/(flash|base|cover|balloon)-[^/]*\.svg$/,
    async (route) => {
      missing.push(route.request().url());
      await route.fulfill({ status: 404, body: "" });
    },
  );
  await choose(page);
  const card = page.locator(".scenario-card", { hasText: "Picture day" });
  await expect(card).toContainText("Dress up and pose");
  await expect(card.getByRole("img")).toHaveCount(0);
  const game = await start(page);
  await expect(game.locator(".portrait").getByRole("img")).toHaveCount(0);

  await take(game, 0, ["Pose"]);
  const latest = game.locator(".latest");
  await expect(latest.getByRole("img")).toHaveCount(1);
  expect(await alts(latest)).toEqual(["A wide smile."]);
  await expect(latest).toContainText("The flash goes off.");
  // The other layers are still drawn, and the game goes on.
  await take(game, 1, ["Buy the hat"]);
  await expect(game.locator(".portrait").getByRole("img")).toHaveCount(2);
  // An owned item without its picture is still named.
  await take(game, 2, ["Buy the balloon"]);
  const owned = game.locator(".owned");
  await expect(owned.getByRole("listitem")).toHaveText("Balloon");
  await expect(owned.getByRole("img")).toHaveCount(0);
  // The default scenario's cover, shown before picture_day is chosen, has the
  // same file name: check that each missing file was asked for, not how many
  // requests matched.
  const kinds = missing.map(
    (url) => /\/(flash|base|cover|balloon)-/.exec(url)?.[1],
  );
  expect(new Set(kinds)).toEqual(
    new Set(["flash", "base", "cover", "balloon"]),
  );
});

test("on a phone the pictures fit the screen", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  const game = await startGame(page);
  await take(game, 0, ["Buy the hat", "Buy the balloon", "Pose"]);
  // The portrait is in the panel, one tap away from the bar.
  const portrait = game.locator(".portrait");
  await expect(portrait).toBeHidden();
  await game.getByRole("button", { name: "All", exact: true }).click();
  await expect(portrait).toBeVisible();
  await expect(game.locator(".owned").getByRole("img")).toBeVisible();
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
  await expectNoViolations(page);
});
