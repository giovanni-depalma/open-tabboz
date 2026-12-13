import { describe, expect, it } from "vitest";

import type { Blocker, ScenarioView } from "./engine";
import { groupActions } from "./menu";

function action(id: string, card?: number): ScenarioView["actions"][number] {
  return {
    id,
    label: id,
    description: undefined,
    acquires: undefined,
    ...(card === undefined ? {} : { card }),
  };
}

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
      label: "A",
      min: 0,
      max: 9,
      initial: 0,
      observable: true,
      listed: true,
    },
  ],
  actions: [
    action("rest"), // 0
    action("news_like", 0), // 1
    action("ad_skip", 1), // 2
    action("news_share", 0), // 3
    action("gossip_read", 2), // 4
    action("shop"), // 5
    action("news_buy", 0), // 6
  ],
  items: [],
  cards: [
    { id: "news", label: "News", text: undefined },
    { id: "ad", label: "Ad", text: "Buy now" },
    { id: "gossip", label: "Gossip", text: undefined },
  ],
  feed: { size: 3 },
  events: [],
};

const notInFeed = (card: number): Blocker => ({ kind: "not_in_feed", card });
const requirement: Blocker = {
  kind: "requirement",
  subject: { stat: 0 },
  op: ">=",
  value: 5,
};

describe("groupActions", () => {
  it("puts each card's legal reactions under its post, in scenario order", () => {
    // The feed holds `ad` then `news`, and an empty slot.
    const menu = groupActions(
      view,
      [2, 1, 0],
      [null, null, null, null, [notInFeed(2)], null, [requirement]],
    );
    expect(menu.posts).toEqual([
      { card: 1, reactions: [2], blocked: [] },
      {
        card: 0,
        reactions: [1, 3],
        blocked: [{ action: 6, blockers: [requirement] }],
      },
    ]);
    expect(menu.menu).toEqual([0, 5]);
  });

  it("keeps a post whose reactions are all blocked, with its blocked reactions", () => {
    const menu = groupActions(
      view,
      [3],
      [null, null, null, null, [requirement], null, null],
    );
    expect(menu.posts).toEqual([
      {
        card: 2,
        reactions: [],
        blocked: [{ action: 4, blockers: [requirement] }],
      },
    ]);
    // Not repeated in the list of unavailable actions.
    expect(menu.blocked).toEqual([]);
  });

  it("attaches the blocked reactions to their post, and only to it", () => {
    const status: Blocker = {
      kind: "requirement",
      subject: { status: 0 },
      op: "==",
      value: 0,
    };
    const menu = groupActions(
      view,
      [1, 2],
      [
        null,
        [status],
        [status, requirement],
        null,
        [notInFeed(2)],
        [requirement],
        [requirement],
      ],
    );
    expect(menu.posts).toEqual([
      {
        card: 0,
        reactions: [3],
        blocked: [
          { action: 1, blockers: [status] },
          { action: 6, blockers: [requirement] },
        ],
      },
      {
        card: 1,
        reactions: [],
        blocked: [{ action: 2, blockers: [status, requirement] }],
      },
    ]);
    // The static menu's own blocked action stays in the list.
    expect(menu.blocked).toEqual([{ action: 5, blockers: [requirement] }]);
    expect(menu.hidden).toBe(1);
  });

  it("hides the reactions blocked only because their post is not in the feed", () => {
    const both = [notInFeed(0), requirement];
    const menu = groupActions(
      view,
      [2],
      [
        null,
        [notInFeed(0)],
        null,
        both,
        [notInFeed(2)],
        [requirement],
        [notInFeed(0)],
      ],
    );
    expect(menu.blocked).toEqual([
      { action: 3, blockers: both },
      { action: 5, blockers: [requirement] },
    ]);
    expect(menu.hidden).toBe(3);
  });

  it("never drops a legal action, even a reaction to a card not in the feed", () => {
    const legal = view.actions.map(() => null);
    const menu = groupActions(view, [2, 0, 0], legal);
    expect(menu.posts).toEqual([{ card: 1, reactions: [2], blocked: [] }]);
    // Legal reactions to cards not in the feed join the static menu.
    expect(menu.menu).toEqual([0, 1, 3, 4, 5, 6]);
    const shown = [
      ...menu.posts.flatMap((post) => post.reactions),
      ...menu.menu,
    ];
    expect(shown.sort((left, right) => left - right)).toEqual([
      0, 1, 2, 3, 4, 5, 6,
    ]);
    expect(menu.blocked).toEqual([]);
    expect(menu.hidden).toBe(0);
  });

  it("shows a card in the feed twice as a single post", () => {
    const legal = view.actions.map(() => null);
    const menu = groupActions(view, [1, 1], legal);
    expect(menu.posts).toEqual([
      { card: 0, reactions: [1, 3, 6], blocked: [] },
    ]);
  });

  it("lists every action in the static menu without a feed", () => {
    const menu = groupActions(view, undefined, [
      null,
      null,
      null,
      null,
      null,
      [requirement],
      null,
    ]);
    expect(menu.posts).toEqual([]);
    expect(menu.menu).toEqual([0, 1, 2, 3, 4, 6]);
    expect(menu.blocked).toEqual([{ action: 5, blockers: [requirement] }]);
    expect(menu.hidden).toBe(0);
  });

  describe("encounters", () => {
    function answer(
      id: string,
      event: number,
    ): ScenarioView["actions"][number] {
      return { ...action(id), answers: event };
    }
    // Two events, each with answers; `snub_b` is declared before the
    // answers of event 0, so the order of events wins over action order.
    const encounters: ScenarioView = {
      ...view,
      actions: [
        action("rest"), // 0
        answer("snub_b", 1), // 1
        answer("hug_a", 0), // 2
        answer("flee_a", 0), // 3
        answer("help_b", 1), // 4
        action("news_like", 0), // 5
      ],
      events: [
        { id: "a", label: "A", text: undefined },
        { id: "b", label: "B", text: undefined },
      ],
    };

    it("groups the legal answers under their event, apart from the menu", () => {
      const menu = groupActions(
        encounters,
        [1],
        [[requirement], null, null, [requirement], null, null],
      );
      expect(menu.encounters).toEqual([
        {
          event: 0,
          answers: [2],
          blocked: [{ action: 3, blockers: [requirement] }],
        },
        { event: 1, answers: [1, 4], blocked: [] },
      ]);
      expect(menu.posts).toEqual([{ card: 0, reactions: [5], blocked: [] }]);
      expect(menu.menu).toEqual([]);
      // The blocked answer is under its encounter, not repeated here.
      expect(menu.blocked).toEqual([{ action: 0, blockers: [requirement] }]);
    });

    it("leaves out an event without a legal answer, and its answers stay in the list", () => {
      const menu = groupActions(
        encounters,
        [1],
        [null, [requirement], [requirement], [requirement], null, null],
      );
      expect(menu.encounters).toEqual([
        {
          event: 1,
          answers: [4],
          blocked: [{ action: 1, blockers: [requirement] }],
        },
      ]);
      expect(menu.menu).toEqual([0]);
      expect(menu.blocked).toEqual([
        { action: 2, blockers: [requirement] },
        { action: 3, blockers: [requirement] },
      ]);
    });

    it("shows no encounter when no answer is legal", () => {
      const legal = encounters.actions.map((entry) =>
        entry.answers === undefined ? null : [requirement],
      );
      const menu = groupActions(encounters, [1], legal);
      expect(menu.encounters).toEqual([]);
      expect(menu.menu).toEqual([0]);
      expect(menu.blocked.map((entry) => entry.action)).toEqual([1, 2, 3, 4]);
    });
  });
});
