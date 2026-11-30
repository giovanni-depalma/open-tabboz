import { describe, expect, it } from "vitest";

import {
  describeBlocker,
  describeChange,
  describeEnding,
  describeStep,
  signed,
} from "./describe";
import type { ScenarioView, StepResult } from "./engine";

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
    },
    {
      id: "h",
      label: "Hidden",
      min: 0,
      max: 9,
      initial: 0,
      observable: false,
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
      ),
    ).toBe("Needs Alpha ≥ 10");
    expect(
      describeBlocker(
        { kind: "requirement", subject: { item: 0 }, op: "==", value: 0 },
        view,
      ),
    ).toBe("Needs Car owned = 0");
    expect(
      describeBlocker(
        { kind: "requirement", subject: { status: 0 }, op: "<", value: 1 },
        view,
      ),
    ).toBe("Needs Tired < 1");
  });

  it("does not reveal a hidden stat or its threshold", () => {
    expect(
      describeBlocker(
        { kind: "requirement", subject: { stat: 1 }, op: ">=", value: 5 },
        view,
      ),
    ).toBe("A hidden condition is not met");
    expect(
      describeBlocker({ kind: "price", item: 0, stat: 1, price: 3 }, view),
    ).toBe("Car costs more than you have");
  });

  it("explains the other blockers", () => {
    expect(describeBlocker({ kind: "max_owned", item: 0 }, view)).toBe(
      "Car already owned the maximum number of times",
    );
    expect(
      describeBlocker({ kind: "price", item: 0, stat: 0, price: 30 }, view),
    ).toBe("Car costs 30 Alpha: not enough");
    expect(describeBlocker({ kind: "not_in_feed", card: 0 }, view)).toBe(
      "Big news is not in the feed",
    );
  });
});

describe("describeChange", () => {
  it("shows the stat, the values, the delta, and the source", () => {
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
    ).toBe("Alpha 50 → 58 (+8) · action");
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
    ).toBe("Alpha 58 → 53 (−5) · Rain");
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
});

describe("describeStep", () => {
  const result: StepResult = {
    observation: [53],
    acquired: undefined,
    changes: [
      {
        source: { kind: "action" },
        stat: 0,
        delta: "8",
        before: 50,
        after: 58,
      },
      {
        source: { kind: "per_step" },
        stat: 1,
        delta: "1",
        before: 0,
        after: 1,
      },
    ],
    events: [{ index: 0, id: "rain", text: "It rains." }],
    action_outcome: 0,
    event_outcomes: [0],
    reward: 0,
    terminated: false,
    truncated: false,
    outcome: "none",
    applied: ["tired"],
  };

  it("collects the texts and the visible changes of a step", () => {
    expect(describeStep(3, 0, result, view)).toEqual({
      step: 3,
      action: "Go",
      texts: ["It went well.", "Rain: It rains.", "You get wet."],
      changes: ["Alpha 50 → 58 (+8) · action"],
      statuses: ["Now: Tired"],
    });
  });
});

describe("describeEnding", () => {
  it.each([
    ["victory", "You won!"],
    ["failure", "Game over."],
    ["truncated", "Time is up."],
  ] as const)("describes %s", (status, text) => {
    expect(describeEnding(status)).toBe(text);
  });

  it("returns null while the game is running", () => {
    expect(describeEnding("running")).toBeNull();
  });
});
