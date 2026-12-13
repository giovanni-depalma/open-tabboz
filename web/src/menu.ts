/**
 * Sorts the actions the engine reports into the sections of the screen.
 *
 * Grouping only: which actions are legal, and why the others are not, is
 * what `blockers()` reported. The UI reads the `card` of each action and
 * never decides legality (AGENTS.md §2, rule 3).
 */
import type { Blocker, ScenarioView } from "./engine";

/** What `blockers()` reported for every action: `null` when legal. */
export type Legality = readonly (readonly Blocker[] | null)[];

/** A card in the feed, with the actions that react to it. */
export interface Post {
  /** The index of the card in the scenario's cards. */
  readonly card: number;
  /** The indices of its legal reactions, in scenario order. */
  readonly reactions: readonly number[];
  /** Its unavailable reactions, with their blockers, in scenario order. */
  readonly blocked: readonly BlockedAction[];
}

/** An action that is not available, with what holds it back. */
export interface BlockedAction {
  /** The index of the action. */
  readonly action: number;
  /** The blockers the engine reported, in its order. */
  readonly blockers: readonly Blocker[];
}

/** The actions of one step, sorted into the sections of the screen. */
export interface ActionMenu {
  /** The cards in the feed, in the order of the given slots, each once. */
  readonly posts: readonly Post[];
  /**
   * The other legal actions, in scenario order: the static menu, and any
   * legal reaction whose card is not in the feed.
   */
  readonly menu: readonly number[];
  /**
   * The other unavailable actions that are listed, in scenario order: the
   * blocked reactions to a post in the feed are under their post instead.
   */
  readonly blocked: readonly BlockedAction[];
  /** How many reactions are left out only because their card is not in the feed. */
  readonly hidden: number;
}

/**
 * Sorts the actions into posts, the static menu, and the unavailable list.
 *
 * Every legal action ends up in exactly one post or in the menu. An
 * unavailable reaction to a card in the feed goes under its post. Any other
 * unavailable action whose only blockers say that its card is not in the
 * feed is left out of the list and counted in `hidden` instead.
 *
 * @param view - The scenario view, for the `card` of each action.
 * @param feed - The feed slots (card index + 1, `0` for an empty slot) in
 *   the order to show them, or `undefined` when the scenario has no feed.
 * @param legal - What `blockers()` reported, one entry per action.
 * @returns The sections to show.
 */
export function groupActions(
  view: ScenarioView,
  feed: readonly number[] | undefined,
  legal: Legality,
): ActionMenu {
  const cards: number[] = [];
  for (const slot of feed ?? []) {
    if (slot > 0 && !cards.includes(slot - 1)) {
      cards.push(slot - 1);
    }
  }
  const reactions = new Map<number, number[]>(cards.map((card) => [card, []]));
  const blockedReactions = new Map<number, BlockedAction[]>(
    cards.map((card) => [card, []]),
  );
  const menu: number[] = [];
  const blocked: BlockedAction[] = [];
  let hidden = 0;
  view.actions.forEach((action, index) => {
    const blockers = legal[index];
    if (blockers === null) {
      const post =
        action.card === undefined ? undefined : reactions.get(action.card);
      (post ?? menu).push(index);
      return;
    }
    if (blockers === undefined) {
      return;
    }
    const post =
      action.card === undefined ? undefined : blockedReactions.get(action.card);
    if (post !== undefined) {
      post.push({ action: index, blockers });
    } else if (
      blockers.length > 0 &&
      blockers.every((blocker) => blocker.kind === "not_in_feed")
    ) {
      hidden += 1;
    } else {
      blocked.push({ action: index, blockers });
    }
  });
  return {
    posts: cards.map((card) => ({
      card,
      reactions: reactions.get(card) ?? [],
      blocked: blockedReactions.get(card) ?? [],
    })),
    menu,
    blocked,
    hidden,
  };
}
