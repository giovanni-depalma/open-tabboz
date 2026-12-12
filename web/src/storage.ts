/**
 * Saving the running game in the browser, so that a reload can resume it.
 *
 * The game is stored as its game record (`docs/game-record.md`), one per
 * scenario id, rather than as a `saveState()` string: a game restored with
 * `loadRecord()` keeps its history and can still be exported.
 *
 * Storage is best effort. `localStorage` can be missing, blocked, or full,
 * and every call here swallows what it throws: the game then runs without
 * saving.
 */

import { parseSeed } from "./seed";

/** The part of the Web Storage API used here; `localStorage` implements it. */
export interface KeyValueStorage {
  /** Returns the value stored under `key`, or `null` when there is none. */
  getItem(key: string): string | null;
  /** Stores `value` under `key`; may throw when the storage is full. */
  setItem(key: string, value: string): void;
  /** Removes the value stored under `key`, if any. */
  removeItem(key: string): void;
}

const KEY_PREFIX = "open-tabboz:game:";

/**
 * Returns the storage key of a scenario's game.
 *
 * @param scenarioId - The `id` of the scenario.
 * @returns The key its record is stored under.
 */
export function storageKey(scenarioId: string): string {
  return KEY_PREFIX + scenarioId;
}

/**
 * Finds the browser's `localStorage`.
 *
 * @param scope - Where to look for it; `globalThis` by default.
 * @returns The storage, or `null` when there is none or reading it throws
 *   (some browsers throw when site data is blocked).
 */
export function browserStorage(
  scope: { readonly localStorage?: KeyValueStorage } = globalThis,
): KeyValueStorage | null {
  try {
    return scope.localStorage ?? null;
  } catch {
    return null;
  }
}

/**
 * Stores the record of a scenario's game, replacing the previous one.
 *
 * @param storage - The storage, or `null` when there is none.
 * @param scenarioId - The `id` of the scenario.
 * @param record - The game record, as returned by `record()`.
 * @returns Whether the record was stored. When it was not, the previous
 *   record is removed if possible, so that an older step is never resumed.
 */
export function saveGame(
  storage: KeyValueStorage | null,
  scenarioId: string,
  record: string,
): boolean {
  try {
    storage?.setItem(storageKey(scenarioId), record);
    return storage !== null;
  } catch {
    forgetGame(storage, scenarioId);
    return false;
  }
}

/**
 * Reads the stored record of a scenario's game.
 *
 * @param storage - The storage, or `null` when there is none.
 * @param scenarioId - The `id` of the scenario.
 * @returns The stored record, unchecked, or `null` when there is none or the
 *   storage cannot be read.
 */
export function readGame(
  storage: KeyValueStorage | null,
  scenarioId: string,
): string | null {
  try {
    return storage?.getItem(storageKey(scenarioId)) ?? null;
  } catch {
    return null;
  }
}

/**
 * Removes the stored record of a scenario's game, if any.
 *
 * @param storage - The storage, or `null` when there is none.
 * @param scenarioId - The `id` of the scenario.
 */
export function forgetGame(
  storage: KeyValueStorage | null,
  scenarioId: string,
): void {
  try {
    storage?.removeItem(storageKey(scenarioId));
  } catch {
    // Nothing to do: the record stays, and the engine checks it on resume.
  }
}

/** Parses a game record into its top-level fields, or `null` if it is no object. */
function recordFields(record: string): Record<string, unknown> | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(record);
  } catch {
    return null;
  }
  return typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
    ? (parsed as Record<string, unknown>)
    : null;
}

/**
 * Reads the seed of a game record, to show it for a resumed game.
 *
 * Only for display: the engine's `loadRecord()` is what checks a record.
 *
 * @param record - A game record.
 * @returns Its `seed` in plain decimal form, or `null` when the record has
 *   no valid seed.
 */
export function recordSeed(record: string): string | null {
  const seed = recordFields(record)?.seed;
  // Record readers accept a leading `+`, as Rust's `u64` parser does.
  return typeof seed === "string" ? parseSeed(seed.replace(/^\+/, "")) : null;
}

/**
 * Reads the action ids of a game record, to rebuild the feeds a resumed
 * game has shown.
 *
 * Only for display: the engine's `loadRecord()` is what checks a record.
 *
 * @param record - A game record.
 * @returns Its `actions`, or `null` when they are not a list of strings.
 */
export function recordActions(record: string): string[] | null {
  const actions = recordFields(record)?.actions;
  return Array.isArray(actions) &&
    actions.every((action): action is string => typeof action === "string")
    ? actions
    : null;
}
