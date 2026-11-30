/**
 * Seeds for a new game.
 *
 * The engine takes a seed as a decimal `u64` string (ADR-0002: no integer
 * that can leave ±(2^53 − 1) becomes a JavaScript `number`), so seeds stay
 * strings here and are only checked with `BigInt`.
 */

/** The largest seed, 2^64 − 1. */
export const MAX_SEED = 0xffff_ffff_ffff_ffffn;

/** Fills an array with random values, like `crypto.getRandomValues`. */
export type RandomFill = (array: BigUint64Array) => BigUint64Array;

const cryptoFill: RandomFill = (array) => crypto.getRandomValues(array);

/**
 * Draws a uniformly random `u64` seed.
 *
 * @param fill - The random source; `crypto.getRandomValues` by default.
 * @returns The seed as a decimal string.
 */
export function randomSeed(fill: RandomFill = cryptoFill): string {
  const [value] = fill(new BigUint64Array(1));
  return (value ?? 0n).toString();
}

/**
 * Reads a seed typed by the player.
 *
 * @param input - The text of the seed field.
 * @returns The seed as a canonical decimal string (surrounding whitespace
 *   and leading zeros removed), or `null` when the text is not a decimal
 *   number between 0 and 2^64 − 1.
 */
export function parseSeed(input: string): string | null {
  const text = input.trim();
  if (!/^[0-9]+$/.test(text)) {
    return null;
  }
  const value = BigInt(text);
  return value <= MAX_SEED ? value.toString() : null;
}
