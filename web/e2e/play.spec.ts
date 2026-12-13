import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Scenario").selectOption("tabboz_1997");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
});

test("plays tabboz_1997 to the end with the keyboard", async ({ page }) => {
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  const study = game.getByRole("button", { name: "Studiare" });
  const ending = game.locator(".ending h3");
  await study.focus();

  // Study until the engine ends the game, whichever ending it reports.
  let steps = 0;
  while (!(await ending.isVisible())) {
    await expect(study).toBeFocused();
    await page.keyboard.press("Enter");
    steps += 1;
    await expect(game).toContainText(`turno ${String(steps)} di 89`);
    expect(steps).toBeLessThanOrEqual(89);
  }

  await expect(ending).toBeFocused();
  await expect(ending).toHaveText(/^(Hai vinto!|Hai perso\.|Tempo scaduto\.)$/);
  // No action is left: the only button saves the record of the game.
  await expect(game.getByRole("button")).toHaveText([
    "Scarica la registrazione",
  ]);
  await expect(game.locator(".ending")).toContainText(
    `La partita è finita dopo ${String(steps)} turni.`,
  );
  await expect(
    game.getByRole("heading", { name: `Turno ${String(steps)}` }),
  ).toBeVisible();
  await expect(game.locator(".log > li")).toHaveCount(steps - 1);
});

test("explains an action that is not available", async ({ page }) => {
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  const hangOut = game.getByRole("button", {
    name: "Bigiare e andare in piazzetta",
  });

  // Soldi starts at 50 and each outing costs 10.
  for (let outing = 0; outing < 5; outing += 1) {
    await hangOut.click();
  }

  await expect(hangOut).toHaveCount(0);
  await expect(game.getByRole("button", { name: "Studiare" })).toBeFocused();
  await game.getByText("Azioni non disponibili (1)").click();
  await expect(game).toContainText(
    "Bigiare e andare in piazzetta: Serve Soldi ≥ 10",
  );
  const cash = game.getByRole("meter", { name: "Soldi" });
  await expect(cash).toHaveAttribute("min", "0");
  await expect(cash).toHaveAttribute("max", "1000");
  await expect(cash).toHaveAttribute("value", "0");
  await expect(
    game.locator(".latest .cause-action .changes .down"),
  ).toContainText(["Soldi 10 → 0 (−10)"]);
});

test("groups a turn's changes by cause", async ({ page }) => {
  const game = page.getByRole("region", { name: "Tre mesi da tabbozzo" });
  await game.getByRole("button", { name: "Studiare" }).click();

  const latest = game.locator(".latest");
  const action = latest.locator(".cause-action");
  const turn = latest.locator(".cause-per_step");
  await expect(
    action.getByRole("heading", { name: "La tua azione: Studiare" }),
  ).toBeVisible();
  await expect(action.locator(".changes li")).toHaveText([
    /^Zarria \d+ → \d+ \(−4\)$/,
    /^Rendimento scolastico \d+ → \d+ \(\+6\)$/,
  ]);
  await expect(
    turn.getByRole("heading", { name: "Il turno passa" }),
  ).toBeVisible();
  await expect(turn).toContainText("a ogni turno, qualunque cosa tu faccia");
  await expect(turn.locator(".changes li")).toHaveText([
    /^Zarria \d+ → \d+ \(−1\)$/,
    /^Rendimento scolastico \d+ → \d+ \(−1\)$/,
    /^Giorno \d+ → \d+ \(\+1\)$/,
  ]);
  await expect(turn.locator(".changes .up")).toHaveCount(1);
  // The turn passes on every turn: its group is compact and muted.
  await expect(turn).toHaveClass(/\bcause-routine\b/);
  await expect(action).not.toHaveClass(/\bcause-routine\b/);
  await expect(latest.locator(".cause")).toHaveClass([
    /\bcause-action\b/,
    /\bcause-per_step\b/,
  ]);

  // The history shows the same groups.
  await game.getByRole("button", { name: "Studiare" }).click();
  await game.getByText("Turni precedenti (1)").click();
  const earlier = game.locator(".log > li").first();
  await expect(
    earlier.getByRole("heading", { name: "La tua azione: Studiare" }),
  ).toBeVisible();
  await expect(
    earlier.getByRole("heading", { name: "Il turno passa" }),
  ).toBeVisible();
});

test("an event of the turn stands out from the action and the turn", async ({
  page,
}) => {
  await page.getByLabel("Scenario").selectOption("outrage_bubble");
  await page.getByLabel("Seed").fill("1997");
  await page.getByRole("button", { name: "Nuova partita" }).click();
  const game = page.getByRole("region", { name: "La bolla dell'indignazione" });
  const latest = game.locator(".latest");
  const event = latest.locator(".cause-event").first();

  // Play the first action until an event fires.
  for (let step = 0; step < 40 && (await event.count()) === 0; step += 1) {
    await expect(game).toContainText(`turno ${String(step)} di`);
    await game.locator(".post, .actions").getByRole("button").first().click();
    await expect(game).toContainText(`turno ${String(step + 1)} di`);
  }
  await expect(event).toBeVisible();
  await expect(event.getByRole("heading", { level: 4 })).toHaveText(
    /^Evento: /,
  );

  // A card of its own: an outline and a plain background, unlike the
  // action and the routine groups.
  const look = (group: typeof event) =>
    group.evaluate((element) => {
      const style = getComputedStyle(element);
      return {
        border: style.borderTopStyle,
        background: style.backgroundColor,
      };
    });
  const action = latest.locator(".cause-action");
  expect(await look(event)).toEqual({
    border: "solid",
    background: "rgb(255, 255, 255)",
  });
  expect((await look(action)).border).toBe("none");
  for (const routine of await latest.locator(".cause-routine").all()) {
    expect((await look(routine)).border).toBe("none");
  }

  // The engine's order is kept: the events come after the action.
  const kinds = await latest
    .locator(".cause")
    .evaluateAll((groups) =>
      groups.map((group) =>
        [...group.classList].find(
          (name) => name.startsWith("cause-") && name !== "cause-routine",
        ),
      ),
    );
  expect(kinds.indexOf("cause-action")).toBeLessThan(
    kinds.indexOf("cause-event"),
  );
});
