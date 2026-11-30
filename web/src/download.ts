/**
 * Saving a game record (`docs/game-record.md`) to a file on the player's
 * device.
 *
 * The file holds the string the engine's `record()` returned, unchanged, so
 * that it is the same document `tabboz play --record` writes.
 */

/**
 * Names the record file of a game, as `<scenario>-<seed>.json`.
 *
 * @param scenarioId - The scenario's `id`.
 * @param seed - The seed, as a decimal string.
 * @returns The file name.
 */
export function recordFileName(scenarioId: string, seed: string): string {
  return `${scenarioId}-${seed}.json`;
}

/**
 * Offers a JSON text to the browser as a file download.
 *
 * @param name - The suggested file name.
 * @param text - The file contents, saved as is.
 */
export function downloadJson(name: string, text: string): void {
  const url = URL.createObjectURL(
    new Blob([text], { type: "application/json" }),
  );
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  // Some browsers read the blob after the click returns, so it is released
  // only later; a record is small, so holding it a while costs little.
  setTimeout(() => {
    URL.revokeObjectURL(url);
  }, 10_000);
}
