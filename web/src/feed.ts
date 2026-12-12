/**
 * The order in which the feed is shown: least recently seen posts first.
 *
 * Presentation only: the engine deals the cards and keeps them in
 * declaration order, so the observation does not depend on the dealing
 * order (`docs/scenario-format.md`, *Dealing*). The UI shows the posts the
 * player has not seen lately on top, and never changes what was dealt
 * (AGENTS.md §2, rule 3).
 */

/** The feed slots of a state: card index + 1, `0` for an empty slot. */
export type FeedSlots = readonly number[];

/**
 * Orders the cards of a feed for display.
 *
 * A card counts as seen at a step when it was in the feed at the start of
 * that step. Cards seen least recently come first, a card never seen counts
 * as the least recent of all, and ties keep the engine's feed order. Empty
 * slots are left out, and a card dealt in several slots is shown once, at
 * its first slot.
 *
 * @param feed - The feed of the current state.
 * @param history - The feeds at the start of every past step, oldest first.
 * @returns The non-empty slots of `feed`, each once, in display order.
 */
export function feedOrder(
  feed: FeedSlots,
  history: readonly FeedSlots[],
): number[] {
  // The step at which each card was last seen; a lookup, never iterated.
  const lastSeen = new Map<number, number>();
  history.forEach((past, step) => {
    for (const slot of past) {
      lastSeen.set(slot, step);
    }
  });
  const slots = feed.filter(
    (slot, index) => slot > 0 && feed.indexOf(slot) === index,
  );
  // `sort` is stable, so equal recencies keep the feed order.
  return slots.sort(
    (left, right) => (lastSeen.get(left) ?? -1) - (lastSeen.get(right) ?? -1),
  );
}
