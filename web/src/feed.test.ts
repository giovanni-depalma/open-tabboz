import { describe, expect, it } from "vitest";

import { feedOrder } from "./feed";

// Slots hold the card index + 1, `0` for an empty slot, as in `GameState`.
describe("feedOrder", () => {
  it("keeps the engine order when there is no history", () => {
    expect(feedOrder([3, 1, 2], [])).toEqual([3, 1, 2]);
  });

  it("puts a never seen card before the cards seen before", () => {
    // Card 1 was in the previous feed, card 4 never was.
    expect(feedOrder([1, 4], [[1, 2]])).toEqual([4, 1]);
  });

  it("puts the least recently seen card first", () => {
    // Card 1 was seen two steps ago, card 2 one step ago.
    expect(
      feedOrder(
        [2, 1],
        [
          [1, 5],
          [2, 5],
        ],
      ),
    ).toEqual([1, 2]);
  });

  it("breaks a recency tie in engine feed order", () => {
    expect(feedOrder([3, 1, 2], [[1, 2, 3]])).toEqual([3, 1, 2]);
    // Never seen cards tie too.
    expect(feedOrder([6, 1, 5], [[1]])).toEqual([6, 5, 1]);
  });

  it("only counts the latest time a card was seen", () => {
    // Card 1 was seen long ago and again in the previous feed.
    expect(feedOrder([1, 2], [[1], [2], [1]])).toEqual([2, 1]);
  });

  it("leaves out empty slots, in the feed and in the history", () => {
    expect(feedOrder([0, 2, 0, 1], [[0, 1, 0]])).toEqual([2, 1]);
    expect(feedOrder([0, 0], [[1]])).toEqual([]);
  });

  it("shows a card dealt in several slots once, at its first slot", () => {
    expect(feedOrder([2, 1, 2], [[2]])).toEqual([1, 2]);
    expect(feedOrder([2, 1, 2], [])).toEqual([2, 1]);
  });
});
