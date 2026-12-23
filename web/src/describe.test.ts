import { describe, expect, it } from "vitest";

import {
  activeStatuses,
  blockedReasons,
  describeBlocker,
  describeChange,
  describeEnding,
  describeStep,
  deltasByStat,
  endingQuip,
  direction,
  endingEvents,
  headlineStatuses,
  isListed,
  latestFiring,
  type LogEntry,
  signed,
  statLevel,
  valueLabel,
  valueText,
} from "./describe";
import type { ItemView, ScenarioView, StepResult } from "./engine";
import { messages } from "./i18n";

const en = messages("en");
const it_ = messages("it");

// A hand-written view, shaped like the one `scenarioView()` returns.
const view: ScenarioView = {
  id: "fixture",
  name: "Fixture",
  description: undefined,
  locale: "en",
  max_steps: 10,
  stats: [
    {
      id: "a",
      label: "Alpha",
      min: 0,
      max: 100,
      initial: 50,
      observable: true,
      listed: true,
    },
    {
      id: "h",
      label: "Hidden",
      min: 0,
      max: 9,
      initial: 0,
      observable: false,
      listed: true,
    },
  ],
  actions: [
    {
      id: "go",
      label: "Go",
      description: undefined,
      acquires: undefined,
      outcomes: [{ text: "It went well." }, {}],
    },
  ],
  items: [
    {
      id: "car",
      label: "Car",
      description: undefined,
      max_owned: 1,
      observable: true,
    },
  ],
  statuses: [
    {
      id: "tired",
      label: "Tired",
      description: undefined,
      duration: 2,
      observable: true,
      headline: false,
    },
  ],
  cards: [{ id: "news", label: "Big news", text: undefined }],
  events: [
    {
      id: "rain",
      label: "Rain",
      text: "It rains.",
      outcomes: [{ text: "You get wet." }],
    },
  ],
};

// The same view, with names for some values of Alpha.
const labelled: ScenarioView = {
  ...view,
  stats: view.stats.map((stat) =>
    stat.id === "a"
      ? {
          ...stat,
          value_labels: [
            { value: 50, label: "half" },
            { value: 100, label: "full" },
          ],
        }
      : stat,
  ),
};

// The same view, with a third stat that is observable but unlisted.
const unlisted: ScenarioView = {
  ...view,
  stats: [
    ...view.stats,
    {
      id: "r",
      label: "Rank",
      min: 0,
      max: 3,
      initial: 0,
      observable: true,
      listed: false,
      value_labels: [
        { value: 0, label: "Rookie" },
        { value: 2, label: "Captain" },
      ],
    },
  ],
};

describe("isListed", () => {
  it("lists an observable stat unless the scenario unlists it", () => {
    expect(unlisted.stats.map(isListed)).toEqual([true, false, false]);
  });
});

describe("describeBlocker with an unlisted stat", () => {
  it("still names the stat, with its value labels", () => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 2 }, op: ">=", value: 2 },
        unlisted,
        en,
      ),
    ).toBe("Needs Rank ≥ Captain");
    expect(
      describeBlocker(
        { kind: "price", item: 0, stat: 2, price: 3 },
        unlisted,
        en,
      ),
    ).toBe("Car costs 3 Rank: not enough");
  });
});

describe("valueText and valueLabel", () => {
  const [alpha, hidden] = labelled.stats;

  it("shows the name of a value the scenario names", () => {
    expect(alpha && valueText(alpha, 50)).toBe("half");
    expect(alpha && valueText(alpha, 100)).toBe("full");
  });

  it("shows the number of a value without a name", () => {
    expect(alpha && valueText(alpha, 7)).toBe("7");
    expect(hidden && valueText(hidden, 0)).toBe("0");
    expect(view.stats[0] && valueText(view.stats[0], 50)).toBe("50");
  });

  it("looks up a name without inventing one", () => {
    expect(alpha && valueLabel(alpha, 100)).toBe("full");
    expect(alpha && valueLabel(alpha, 99)).toBeUndefined();
    expect(view.stats[0] && valueLabel(view.stats[0], 50)).toBeUndefined();
  });
});

describe("signed", () => {
  it.each([
    ["5", "+5"],
    ["0", "0"],
    ["-3", "−3"],
    ["18446744073709551615", "+18446744073709551615"],
  ])("formats %s as %s", (delta, expected) => {
    expect(signed(delta)).toBe(expected);
  });
});

describe("describeBlocker", () => {
  it("names the subject and the comparison of a requirement", () => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 0 }, op: ">=", value: 10 },
        view,
        en,
      ),
    ).toBe("Needs Alpha ≥ 10");
    expect(
      describeBlocker(
        { kind: "requirement", subject: { item: 0 }, op: "==", value: 0 },
        view,
        en,
      ),
    ).toBe("Needs Car owned = 0");
  });

  it.each([
    ["==", 0, "Not while: Tired"],
    ["<", 1, "Not while: Tired"],
    ["<=", 0, "Not while: Tired"],
    [">=", 1, "Only while: Tired"],
    [">", 0, "Only while: Tired"],
    ["!=", 0, "Only while: Tired"],
    // Other thresholds on a timed status keep the comparison.
    [">=", 2, "Needs Tired ≥ 2"],
    ["<", 2, "Needs Tired < 2"],
  ] as const)("words a status requirement %s %d as %s", (op, value, text) => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { status: 0 }, op, value },
        view,
        en,
      ),
    ).toBe(text);
  });

  it("does not reveal a hidden stat or its threshold", () => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 1 }, op: ">=", value: 5 },
        view,
        en,
      ),
    ).toBe("A hidden condition is not met");
    expect(
      describeBlocker({ kind: "price", item: 0, stat: 1, price: 3 }, view, en),
    ).toBe("Car costs more than you have");
  });

  it("explains the other blockers", () => {
    expect(describeBlocker({ kind: "max_owned", item: 0 }, view, en)).toBe(
      "Car already owned the maximum number of times",
    );
    expect(
      describeBlocker({ kind: "price", item: 0, stat: 0, price: 30 }, view, en),
    ).toBe("Car costs 30 Alpha: not enough");
    expect(describeBlocker({ kind: "not_in_feed", card: 0 }, view, en)).toBe(
      "Big news is not in the feed",
    );
  });
});

describe("describeBlocker with value labels", () => {
  it("names a threshold the scenario names, and keeps the number otherwise", () => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 0 }, op: "==", value: 100 },
        labelled,
        en,
      ),
    ).toBe("Needs Alpha = full");
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 0 }, op: ">=", value: 10 },
        labelled,
        en,
      ),
    ).toBe("Needs Alpha ≥ 10");
    expect(
      describeBlocker(
        { kind: "requirement", subject: { status: 0 }, op: "<", value: 50 },
        labelled,
        en,
      ),
    ).toBe("Needs Tired < 50");
  });
});

describe("describeBlocker in Italian", () => {
  it.each([
    [
      { kind: "requirement", subject: { stat: 0 }, op: ">=", value: 10 },
      "Serve Alpha ≥ 10",
    ],
    [
      { kind: "requirement", subject: { item: 0 }, op: "==", value: 0 },
      "Serve Car in possesso = 0",
    ],
    [
      { kind: "requirement", subject: { stat: 1 }, op: ">=", value: 5 },
      "Una condizione nascosta non è soddisfatta",
    ],
    [{ kind: "max_owned", item: 0 }, "Car: ne possiedi già il numero massimo"],
    [
      { kind: "price", item: 0, stat: 1, price: 3 },
      "Car costa più di quanto hai",
    ],
    [
      { kind: "price", item: 0, stat: 0, price: 30 },
      "Car costa 30 Alpha: non basta",
    ],
    [{ kind: "not_in_feed", card: 0 }, "Big news non è nel feed"],
    [
      { kind: "requirement", subject: { status: 0 }, op: "==", value: 0 },
      "Non mentre: Tired",
    ],
    [
      { kind: "requirement", subject: { status: 0 }, op: ">=", value: 1 },
      "Solo con: Tired",
    ],
  ] as const)("explains %o", (blocker, text) => {
    expect(describeBlocker(blocker, view, it_)).toBe(text);
  });
});

describe("blockedReasons", () => {
  it("explains the blocked reactions of a post once each, in first-seen order", () => {
    const tired = {
      kind: "requirement",
      subject: { status: 0 },
      op: "==",
      value: 0,
    } as const;
    const hidden = {
      kind: "requirement",
      subject: { stat: 1 },
      op: ">=",
      value: 5,
    } as const;
    const hiddenToo = { ...hidden, value: 7 } as const;
    expect(
      blockedReasons(
        [
          { action: 0, blockers: [tired, hidden] },
          { action: 1, blockers: [hiddenToo] },
          { action: 2, blockers: [tired] },
        ],
        view,
        en,
      ),
    ).toEqual(["Not while: Tired", "A hidden condition is not met"]);
    expect(blockedReasons([], view, en)).toEqual([]);
  });
});

describe("describeChange", () => {
  it("shows the stat, the values, the delta, and its direction", () => {
    expect(
      describeChange(
        {
          source: { kind: "action" },
          stat: 0,
          delta: "8",
          before: 50,
          after: 58,
        },
        view,
      ),
    ).toEqual({ text: "Alpha 50 → 58 (+8)", direction: "up" });
    expect(
      describeChange(
        {
          source: { kind: "event_outcome", event: 0, outcome: 0 },
          stat: 0,
          delta: "-5",
          before: 58,
          after: 53,
        },
        view,
      ),
    ).toEqual({ text: "Alpha 58 → 53 (−5)", direction: "down" });
  });

  it("leaves out the delta between two named values", () => {
    expect(
      describeChange(
        {
          source: { kind: "action" },
          stat: 0,
          delta: "50",
          before: 50,
          after: 100,
        },
        labelled,
      ),
    ).toEqual({ text: "Alpha half → full", direction: "up" });
    // The direction still comes from the engine's delta, not the names.
    expect(
      describeChange(
        {
          source: { kind: "action" },
          stat: 0,
          delta: "-50",
          before: 100,
          after: 50,
        },
        labelled,
      ),
    ).toEqual({ text: "Alpha full → half", direction: "down" });
  });

  it("keeps the delta when a value is shown as a number", () => {
    expect(
      describeChange(
        {
          source: { kind: "action" },
          stat: 0,
          delta: "-1",
          before: 50,
          after: 49,
        },
        labelled,
      ),
    ).toEqual({ text: "Alpha half → 49 (−1)", direction: "down" });
  });

  it("hides changes to stats that are not observable", () => {
    expect(
      describeChange(
        {
          source: { kind: "per_step" },
          stat: 1,
          delta: "1",
          before: 0,
          after: 1,
        },
        view,
      ),
    ).toBeNull();
  });

  it("leaves out changes to unlisted stats", () => {
    expect(
      describeChange(
        {
          source: { kind: "action" },
          stat: 2,
          delta: "1",
          before: 1,
          after: 2,
        },
        unlisted,
      ),
    ).toBeNull();
  });
});

describe("direction", () => {
  it.each([
    ["5", "up"],
    ["0", "none"],
    ["-3", "down"],
  ] as const)("tells that %s goes %s", (delta, expected) => {
    expect(direction(delta)).toBe(expected);
  });
});

describe("describeStep", () => {
  type Change = StepResult["changes"][number];
  const change = (
    source: Change["source"],
    delta: string,
    before: number,
    after: number,
    stat = 0,
  ): Change => ({ source, stat, delta, before, after });
  const step = (
    changes: Change[],
    extra: Partial<StepResult> = {},
  ): StepResult => ({
    observation: [],
    acquired: undefined,
    changes,
    events: [],
    reward: 0,
    terminated: false,
    truncated: false,
    outcome: "none",
    ...extra,
  });

  it("groups the changes by cause, in the engine's order", () => {
    const result = step(
      [
        change({ kind: "price", item: 0 }, "-20", 50, 30),
        change({ kind: "action" }, "8", 30, 38),
        change({ kind: "action_outcome", outcome: 0 }, "2", 38, 40),
        change({ kind: "per_step" }, "-1", 40, 39),
        change({ kind: "per_step" }, "1", 0, 1, 1),
        change({ kind: "passive", item: 0 }, "3", 39, 42),
        change({ kind: "status_passive", status: 0 }, "-2", 42, 40),
        change({ kind: "event", event: 0 }, "0", 40, 40),
        change({ kind: "event_outcome", event: 0, outcome: 0 }, "-5", 40, 35),
      ],
      {
        events: [{ index: 0, id: "rain", text: "It rains." }],
        action_outcome: 0,
        event_outcomes: [0],
        applied: ["tired"],
      },
    );
    expect(describeStep(3, 0, result, view, en)).toEqual({
      step: 3,
      action: "Go",
      groups: [
        {
          kind: "price",
          title: "Price paid",
          name: "Car",
          note: undefined,
          texts: [],
          changes: [{ text: "Alpha 50 → 30 (−20)", direction: "down" }],
        },
        {
          kind: "action",
          title: "Your action",
          name: "Go",
          note: undefined,
          texts: ["It went well."],
          changes: [
            { text: "Alpha 30 → 38 (+8)", direction: "up" },
            { text: "Alpha 38 → 40 (+2)", direction: "up" },
          ],
        },
        {
          kind: "per_step",
          title: "The turn passes",
          name: undefined,
          note: "These changes happen on every turn, whatever you do.",
          texts: [],
          changes: [{ text: "Alpha 40 → 39 (−1)", direction: "down" }],
        },
        {
          kind: "passive",
          title: "Because you own",
          name: "Car",
          note: undefined,
          texts: [],
          changes: [{ text: "Alpha 39 → 42 (+3)", direction: "up" }],
        },
        {
          kind: "status",
          title: "Because of your status",
          name: "Tired",
          note: undefined,
          texts: [],
          changes: [{ text: "Alpha 42 → 40 (−2)", direction: "down" }],
        },
        {
          kind: "event",
          title: "Event",
          name: "Rain",
          note: undefined,
          event: 0,
          texts: ["It rains.", "You get wet."],
          changes: [
            { text: "Alpha 40 → 40 (0)", direction: "none" },
            { text: "Alpha 40 → 35 (−5)", direction: "down" },
          ],
        },
      ],
      statuses: ["Now: Tired"],
      milestones: [],
    });
  });

  describe("milestones", () => {
    // Rank is a headline status, such as a rank; Tired is not.
    const ranked: ScenarioView = {
      ...view,
      statuses: [
        ...(view.statuses ?? []),
        {
          id: "rank",
          label: "Rank 1",
          description: "Next: reach 40.",
          duration: undefined,
          observable: true,
          headline: true,
        },
      ],
    };

    it("marks a step that applies a headline status", () => {
      const result = step([], { applied: ["tired", "rank"] });
      const entry = describeStep(4, 0, result, ranked, en);
      expect(entry.milestones).toEqual(["Rank 1"]);
      // The milestone names the status: no second line for it.
      expect(entry.statuses).toEqual(["Now: Tired"]);
    });

    it("is not a milestone when no headline status is applied", () => {
      const result = step([], { applied: ["tired"], cleared: ["rank"] });
      const entry = describeStep(4, 0, result, ranked, en);
      expect(entry.milestones).toEqual([]);
      expect(entry.statuses).toEqual(["Now: Tired", "No longer: Rank 1"]);
    });

    it("is not a milestone when a headline status is only refreshed", () => {
      const result = step([], { applied: ["rank"] });
      const entry = describeStep(4, 0, result, ranked, en, [0, 1]);
      expect(entry.milestones).toEqual([]);
      expect(entry.statuses).toEqual(["Now: Rank 1"]);
      // Inactive before the step: a milestone.
      expect(describeStep(4, 0, result, ranked, en, [0, 0]).milestones).toEqual(
        ["Rank 1"],
      );
    });

    it("is never a milestone in a scenario without headline statuses", () => {
      const result = step([], { applied: ["tired"] });
      const entry = describeStep(4, 0, result, view, en);
      expect(entry.milestones).toEqual([]);
      expect(entry.statuses).toEqual(["Now: Tired"]);
    });
  });

  it("keeps one line per change of the same stat, never a sum", () => {
    const result = step([
      change({ kind: "action" }, "8", 54, 62),
      change({ kind: "per_step" }, "-1", 62, 61),
    ]);
    const groups = describeStep(1, 0, result, view, en).groups;
    expect(groups.map((group) => group.changes)).toEqual([
      [{ text: "Alpha 54 → 62 (+8)", direction: "up" }],
      [{ text: "Alpha 62 → 61 (−1)", direction: "down" }],
    ]);
  });

  it("always shows the action and every fired event, in order", () => {
    const twoEvents: ScenarioView = {
      ...view,
      events: [...view.events, { id: "sun", label: "Sun", text: undefined }],
    };
    const result = step([change({ kind: "event", event: 1 }, "4", 50, 54)], {
      events: [
        { index: 0, id: "rain", text: "It rains." },
        { index: 1, id: "sun", text: undefined },
      ],
    });
    const groups = describeStep(1, 0, result, twoEvents, en).groups;
    expect(
      groups.map(({ kind, name, texts, changes }) => ({
        kind,
        name,
        texts,
        changes: changes.length,
      })),
    ).toEqual([
      { kind: "action", name: "Go", texts: [], changes: 0 },
      { kind: "event", name: "Rain", texts: ["It rains."], changes: 0 },
      { kind: "event", name: "Sun", texts: [], changes: 1 },
    ]);
  });

  it("tells which event each event group is about", () => {
    const twoEvents: ScenarioView = {
      ...view,
      events: [...view.events, { id: "sun", label: "Sun", text: undefined }],
    };
    const result = step([change({ kind: "event", event: 1 }, "4", 50, 54)], {
      events: [
        { index: 0, id: "rain", text: "It rains." },
        { index: 1, id: "sun", text: undefined },
      ],
    });
    expect(
      describeStep(1, 0, result, twoEvents, en).groups.map(
        (group) => group.event,
      ),
    ).toEqual([undefined, 0, 1]);
  });

  describe("images", () => {
    const picture = (alt: string) => ({ src: `${alt}.svg`, alt });
    // The first outcome of the action and of the event has a picture.
    const pictured: ScenarioView = {
      ...view,
      actions: view.actions.map((action) => ({
        ...action,
        image: picture("go"),
        outcomes: [{ image: picture("well") }, {}],
      })),
      events: view.events.map((event) => ({
        ...event,
        image: picture("rain"),
        outcomes: [{ image: picture("wet") }, {}],
      })),
    };
    const rain = { index: 0, id: "rain", text: "It rains." };
    const images = (result: StepResult, of = pictured) =>
      describeStep(1, 0, result, of, en).groups.map(({ kind, image }) => [
        kind,
        image?.alt,
      ]);

    it("prefers the picture of the chosen outcome", () => {
      const result = step([], {
        events: [rain],
        action_outcome: 0,
        event_outcomes: [0],
      });
      expect(images(result)).toEqual([
        ["action", "well"],
        ["event", "wet"],
      ]);
      // The ending story is made of these groups.
      expect(
        endingEvents(describeStep(1, 0, result, pictured, en)).map(
          ({ image }) => image,
        ),
      ).toEqual([picture("wet")]);
    });

    it("falls back to the picture of the action or event", () => {
      expect(
        images(
          step([], { events: [rain], action_outcome: 1, event_outcomes: [1] }),
        ),
      ).toEqual([
        ["action", "go"],
        ["event", "rain"],
      ]);
      expect(images(step([], { events: [rain] }))).toEqual([
        ["action", "go"],
        ["event", "rain"],
      ]);
    });

    it("gives the picture of the acquired item to an action without one", () => {
      const sold = (item: Partial<ItemView>, action = {}): ScenarioView => ({
        ...view,
        actions: view.actions.map((declared) => ({ ...declared, ...action })),
        items: view.items.map((declared) => ({ ...declared, ...item })),
      });
      const itemImages = (result: StepResult, of: ScenarioView) =>
        describeStep(1, 0, result, of, en).groups.map(({ kind, itemImage }) => [
          kind,
          itemImage?.alt,
        ]);
      const bought = step([], { acquired: 0, events: [rain] });
      const car = picture("car");
      expect(itemImages(bought, sold({ image: car }))).toEqual([
        ["action", "car"],
        ["event", undefined],
      ]);
      // Nothing next to the action's own picture, for a step that buys
      // nothing, for an item drawn on the portrait, or for one the player is
      // not told about.
      const none = [
        ["action", undefined],
        ["event", undefined],
      ];
      const pose = { image: picture("go") };
      expect(itemImages(bought, sold({ image: car }, pose))).toEqual(none);
      expect(
        itemImages(step([], { events: [rain] }), sold({ image: car })),
      ).toEqual(none);
      expect(
        itemImages(bought, sold({ image: { ...car, layer: "body" } })),
      ).toEqual(none);
      expect(
        itemImages(bought, sold({ image: car, observable: false })),
      ).toEqual(none);
    });

    it("has none when the scenario gives none, or for another cause", () => {
      expect(
        images(
          step([], { events: [rain], action_outcome: 0, event_outcomes: [0] }),
          view,
        ),
      ).toEqual([
        ["action", undefined],
        ["event", undefined],
      ]);
      expect(
        images(step([change({ kind: "per_step" }, "-1", 50, 49)])),
      ).toEqual([
        ["action", "go"],
        ["per_step", undefined],
      ]);
    });
  });

  it("uses the interface language for headings and statuses", () => {
    const result = step(
      [
        change({ kind: "action" }, "8", 30, 38),
        change({ kind: "per_step" }, "-1", 38, 37),
      ],
      { cleared: ["tired"], expired: ["tired"] },
    );
    const entry = describeStep(1, 0, result, view, it_);
    expect(
      entry.groups.map(({ title, name, note }) => ({ title, name, note })),
    ).toEqual([
      { title: "La tua azione", name: "Go", note: undefined },
      {
        title: "Il turno passa",
        name: undefined,
        note: "Questi cambiamenti avvengono a ogni turno, qualunque cosa tu faccia.",
      },
    ]);
    expect(entry.statuses).toEqual(["Non più: Tired", "Fine: Tired"]);
  });

  it("drops a group whose changes are all hidden", () => {
    const result = step([change({ kind: "per_step" }, "1", 0, 1, 1)]);
    expect(
      describeStep(1, 0, result, view, en).groups.map((group) => group.kind),
    ).toEqual(["action"]);
  });

  it("leaves out the changes to unlisted stats", () => {
    const result = step(
      [
        change({ kind: "action" }, "1", 0, 1, 2),
        change({ kind: "action" }, "-2", 50, 48),
        change({ kind: "per_step" }, "1", 1, 2, 2),
      ],
      { action_outcome: 0 },
    );
    const groups = describeStep(1, 0, result, unlisted, en).groups;
    expect(
      groups.map(({ kind, texts, changes }) => ({ kind, texts, changes })),
    ).toEqual([
      {
        kind: "action",
        texts: ["It went well."],
        changes: [{ text: "Alpha 50 → 48 (−2)", direction: "down" }],
      },
    ]);
  });
});

describe("describeEnding", () => {
  it.each([
    ["victory", "You won!"],
    ["failure", "Game over."],
    ["truncated", "Time is up."],
  ] as const)("describes %s", (status, text) => {
    expect(describeEnding(status, en)).toBe(text);
  });

  it.each([
    ["victory", "Hai vinto!"],
    ["failure", "Hai perso."],
    ["truncated", "Tempo scaduto."],
  ] as const)("describes %s in Italian", (status, text) => {
    expect(describeEnding(status, it_)).toBe(text);
  });

  it("returns null while the game is running", () => {
    expect(describeEnding("running", en)).toBeNull();
  });
});

describe("endingQuip", () => {
  it("has a distinct comment for each ending", () => {
    const quips = (["victory", "failure", "truncated"] as const).map((status) =>
      endingQuip(status, it_),
    );
    expect(new Set(quips).size).toBe(3);
    expect(quips).not.toContain(null);
  });

  it("returns null while the game is running", () => {
    expect(endingQuip("running", en)).toBeNull();
  });
});

describe("statLevel", () => {
  it.each([
    [0, 0, 90, "low"],
    [29, 0, 90, "low"],
    [30, 0, 90, "mid"],
    [59, 0, 90, "mid"],
    [60, 0, 90, "high"],
    [90, 0, 90, "high"],
    [1, 1, 90, "low"],
    [-10, -10, 20, "low"],
    [0, -10, 20, "mid"],
  ] as const)(
    "puts %i in [%i, %i] in the %s band",
    (value, min, max, level) => {
      expect(statLevel(value, min, max)).toBe(level);
    },
  );

  it("calls a stat with a single value full", () => {
    expect(statLevel(5, 5, 5)).toBe("high");
  });
});

describe("deltasByStat", () => {
  const result: StepResult = {
    observation: [],
    acquired: undefined,
    changes: [
      { source: { kind: "action" }, stat: 0, delta: "8", before: 1, after: 9 },
      {
        source: { kind: "per_step" },
        stat: 1,
        delta: "1",
        before: 0,
        after: 1,
      },
      {
        source: { kind: "per_step" },
        stat: 0,
        delta: "-1",
        before: 9,
        after: 8,
      },
      {
        source: { kind: "event", event: 0 },
        stat: 0,
        delta: "0",
        before: 8,
        after: 8,
      },
    ],
    events: [],
    reward: 0,
    terminated: false,
    truncated: false,
    outcome: "none",
  };

  it("lists each stat's deltas in the engine's order, unsummed", () => {
    expect(deltasByStat(result, view)).toEqual([
      [
        { text: "+8", direction: "up" },
        { text: "−1", direction: "down" },
      ],
      [],
    ]);
  });

  it("gives no text to a delta between two named values", () => {
    const named: StepResult = {
      ...result,
      changes: [
        {
          source: { kind: "action" },
          stat: 0,
          delta: "-50",
          before: 100,
          after: 50,
        },
        {
          source: { kind: "action" },
          stat: 0,
          delta: "-1",
          before: 50,
          after: 49,
        },
        {
          source: { kind: "per_step" },
          stat: 0,
          delta: "8",
          before: 49,
          after: 57,
        },
      ],
    };
    expect(deltasByStat(named, labelled)).toEqual([
      [
        { text: undefined, direction: "down" },
        { text: "−1", direction: "down" },
        { text: "+8", direction: "up" },
      ],
      [],
    ]);
  });

  it("gives no delta to an unlisted stat", () => {
    const ranked: StepResult = {
      ...result,
      changes: [
        ...result.changes,
        {
          source: { kind: "action" },
          stat: 2,
          delta: "2",
          before: 0,
          after: 2,
        },
      ],
    };
    expect(deltasByStat(ranked, unlisted)).toEqual([
      [
        { text: "+8", direction: "up" },
        { text: "−1", direction: "down" },
      ],
      [],
      [],
    ]);
  });
});

describe("activeStatuses and headlineStatuses", () => {
  // Tired is timed and undescribed; the others are permanent. Rank is a
  // headline status; Secret is hidden.
  const statuses: ScenarioView = {
    ...view,
    statuses: [
      ...(view.statuses ?? []),
      {
        id: "rank",
        label: "Rank 1",
        description: "Next: reach 40.",
        duration: undefined,
        observable: true,
        headline: true,
      },
      {
        id: "secret",
        label: "Secret",
        description: "Hidden from the player.",
        duration: undefined,
        observable: false,
        headline: false,
      },
      {
        id: "perk",
        label: "Perk",
        description: "Quarrels cost less.",
        duration: undefined,
        observable: true,
        headline: false,
      },
    ],
  };

  it("reports the remaining steps of a timed status", () => {
    expect(activeStatuses(statuses, [2, 0, 0, 0])).toEqual([
      { id: "tired", label: "Tired", description: undefined, remaining: 2 },
    ]);
  });

  it("gives a permanent status its description and no remaining steps", () => {
    expect(activeStatuses(statuses, [0, 0, 0, 1])).toEqual([
      {
        id: "perk",
        label: "Perk",
        description: "Quarrels cost less.",
        remaining: undefined,
      },
    ]);
  });

  it("skips inactive and unobservable statuses", () => {
    expect(activeStatuses(statuses, [0, 0, 1, 0])).toEqual([]);
    expect(activeStatuses(statuses, undefined)).toEqual([]);
    expect(activeStatuses(statuses, [1, 1, 1, 1]).map(({ id }) => id)).toEqual([
      "tired",
      "perk",
    ]);
  });

  it("leaves the headline statuses to headlineStatuses", () => {
    expect(activeStatuses(statuses, [0, 1, 0, 0])).toEqual([]);
    expect(headlineStatuses(statuses, [1, 1, 1, 1])).toEqual([
      {
        id: "rank",
        label: "Rank 1",
        description: "Next: reach 40.",
        remaining: undefined,
      },
    ]);
  });

  it("gives each status its picture", () => {
    const image = { src: "rank.svg", alt: "A medal." };
    const pictured: ScenarioView = {
      ...statuses,
      statuses: (statuses.statuses ?? []).map((status) =>
        status.id === "rank" ? { ...status, image } : status,
      ),
    };
    expect(headlineStatuses(pictured, [0, 1, 0, 0])[0]?.image).toEqual(image);
    expect(activeStatuses(pictured, [1, 0, 0, 0])[0]?.image).toBeUndefined();
  });

  it("lists no headline status while none is active", () => {
    expect(headlineStatuses(statuses, [1, 0, 1, 1])).toEqual([]);
    expect(headlineStatuses(statuses, undefined)).toEqual([]);
    expect(headlineStatuses(view, [1])).toEqual([]);
  });

  it("lists nothing for a scenario without statuses", () => {
    const bare: ScenarioView = { ...view };
    delete bare.statuses;
    expect(activeStatuses(bare, undefined)).toEqual([]);
    expect(headlineStatuses(bare, undefined)).toEqual([]);
  });
});

describe("latestFiring", () => {
  const entry = (
    step: number,
    fired: readonly { event: number; texts: string[] }[],
  ): LogEntry => ({
    step,
    action: "Go",
    groups: [
      {
        kind: "action",
        title: "Your action",
        name: "Go",
        note: undefined,
        event: undefined,
        image: undefined,
        itemImage: undefined,
        texts: ["Done."],
        changes: [],
      },
      ...fired.map(({ event, texts }) => ({
        kind: "event" as const,
        title: "Event",
        name: "Rain",
        note: undefined,
        event,
        image: undefined,
        itemImage: undefined,
        texts,
        changes: [],
      })),
    ],
    statuses: [],
    milestones: [],
  });

  it("gives the texts of the latest step where the event fired", () => {
    // The log is newest first.
    const log = [
      entry(3, [{ event: 1, texts: ["Still waiting."] }]),
      entry(2, [{ event: 0, texts: ["It pours.", "You run."] }]),
      entry(1, [{ event: 0, texts: ["It drizzles."] }]),
    ];
    expect(latestFiring(log, 0)).toEqual(["It pours.", "You run."]);
    expect(latestFiring(log, 1)).toEqual(["Still waiting."]);
  });

  it("gives undefined when the event did not fire in the log", () => {
    expect(latestFiring([entry(1, [{ event: 1, texts: [] }])], 0)).toBe(
      undefined,
    );
    expect(latestFiring([], 0)).toBe(undefined);
  });
});

describe("endingEvents", () => {
  const group = (
    kind: "action" | "per_step" | "event",
    name: string,
    event: number | undefined,
    texts: string[],
  ) => ({
    kind,
    title: kind === "event" ? "Event" : "Your action",
    name,
    note: undefined,
    event,
    image: undefined,
    itemImage: undefined,
    texts,
    changes: [],
  });

  it("gives the events of the final step, in the engine's order", () => {
    const final: LogEntry = {
      step: 32,
      action: "Share",
      groups: [
        group("action", "Share", undefined, ["Shared."]),
        group("event", "Suspended", 4, ["A week off the app."]),
        group("per_step", "Time", undefined, []),
        group("event", "Alone", 1, ["Nobody listens.", "Not even the pigeon."]),
      ],
      statuses: [],
      milestones: [],
    };
    expect(
      endingEvents(final).map(({ name, texts }) => ({ name, texts })),
    ).toEqual([
      { name: "Suspended", texts: ["A week off the app."] },
      { name: "Alone", texts: ["Nobody listens.", "Not even the pigeon."] },
    ]);
  });

  it("gives nothing for a step without events or no step at all", () => {
    const quiet: LogEntry = {
      step: 8,
      action: "Study",
      groups: [group("action", "Study", undefined, [])],
      statuses: [],
      milestones: [],
    };
    expect(endingEvents(quiet)).toEqual([]);
    expect(endingEvents(undefined)).toEqual([]);
  });
});
