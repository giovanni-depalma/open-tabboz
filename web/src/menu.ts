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

/** An open encounter: an event with the answers the player can give now. */
export interface Encounter {
  /** The index of the event in the scenario's events. */
  readonly event: number;
  /** The indices of its legal answers, in scenario order. */
  readonly answers: readonly number[];
  /** Its unavailable answers, with their blockers, in scenario order. */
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
  /**
   * The open encounters, in event declaration order: each event with at
   * least one legal answer, once.
   */
  readonly encounters: readonly Encounter[];
  /** The cards in the feed, in the order of the given slots, each once. */
  readonly posts: readonly Post[];
  /**
   * The other legal actions, in scenario order: the static menu, and any
   * legal reaction whose card is not in the feed.
   */
  readonly menu: readonly number[];
  /**
   * The other unavailable actions that are listed, in scenario order: the
   * blocked reactions to a post in the feed are under their post, and the
   * blocked answers of an open encounter under their encounter, instead.
   */
  readonly blocked: readonly BlockedAction[];
  /** How many reactions are left out only because their card is not in the feed. */
  readonly hidden: number;
}

/**
 * Sorts the actions into encounters, posts, the static menu, and the
 * unavailable list.
 *
 * Every legal action ends up in exactly one encounter, post, or in the
 * menu. A legal answer (an action that `answers` an event) goes under its
 * event, which is then an open encounter; an unavailable answer of an open
 * encounter goes there too, and the answers of any other event are listed
 * like other actions. An unavailable reaction to a card in the feed goes
 * under its post. Any other unavailable action whose only blockers say that
 * its card is not in the feed is left out of the list and counted in
 * `hidden` instead.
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
  // An event is an open encounter when one of its answers is legal.
  const open = new Set<number>();
  view.actions.forEach((action, index) => {
    if (action.answers !== undefined && legal[index] === null) {
      open.add(action.answers);
    }
  });
  const answers = new Map<number, number[]>();
  const blockedAnswers = new Map<number, BlockedAction[]>();
  const menu: number[] = [];
  const blocked: BlockedAction[] = [];
  let hidden = 0;
  view.actions.forEach((action, index) => {
    const blockers = legal[index];
    const event = action.answers;
    if (event !== undefined && open.has(event)) {
      if (blockers === null) {
        answers.set(event, [...(answers.get(event) ?? []), index]);
      } else if (blockers !== undefined) {
        blockedAnswers.set(event, [
          ...(blockedAnswers.get(event) ?? []),
          { action: index, blockers },
        ]);
      }
      return;
    }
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
    encounters: [...open]
      .sort((left, right) => left - right)
      .map((event) => ({
        event,
        answers: answers.get(event) ?? [],
        blocked: blockedAnswers.get(event) ?? [],
      })),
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
