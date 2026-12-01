/**
 * The player's display preferences, remembered per browser.
 *
 * Storage is best effort, as for the saved game (`storage.ts`): every call
 * swallows what the storage throws, and the default applies.
 */

import type { KeyValueStorage } from "./storage";

/** The storage key of the "show descriptions" preference. */
export const SHOW_DESCRIPTIONS_KEY = "open-tabboz:show-descriptions";

/**
 * Reads whether the action descriptions are shown under the buttons.
 *
 * @param storage - The storage, or `null` when there is none.
 * @returns The stored choice; `false` (compact buttons) when nothing valid
 *   is stored or the storage cannot be read.
 */
export function readShowDescriptions(storage: KeyValueStorage | null): boolean {
  try {
    return storage?.getItem(SHOW_DESCRIPTIONS_KEY) === "true";
  } catch {
    return false;
  }
}

/**
 * Remembers whether the action descriptions are shown under the buttons.
 *
 * @param storage - The storage, or `null` when there is none.
 * @param show - The player's choice.
 * @returns Whether the choice was stored.
 */
export function writeShowDescriptions(
  storage: KeyValueStorage | null,
  show: boolean,
): boolean {
  try {
    storage?.setItem(SHOW_DESCRIPTIONS_KEY, String(show));
    return storage !== null;
  } catch {
    return false;
  }
}
