import { describe, expect, it } from "vitest";

import { MAX_SEED, parseSeed, randomSeed } from "./seed";

const DECIMAL = /^(0|[1-9][0-9]*)$/;

describe("randomSeed", () => {
  it("returns a decimal u64 string", () => {
    for (let i = 0; i < 100; i += 1) {
      const seed = randomSeed();
      expect(seed).toMatch(DECIMAL);
      expect(BigInt(seed)).toBeLessThanOrEqual(MAX_SEED);
    }
  });

  it("writes the drawn u64 in decimal, over the whole range", () => {
    const draw = (value: bigint) => (array: BigUint64Array) => {
      array[0] = value;
      return array;
    };
    expect(randomSeed(draw(0n))).toBe("0");
    expect(randomSeed(draw(1997n))).toBe("1997");
    expect(randomSeed(draw(MAX_SEED))).toBe("18446744073709551615");
  });
});

describe("parseSeed", () => {
  it("accepts the u64 range in decimal form", () => {
    expect(parseSeed("0")).toBe("0");
    expect(parseSeed("1997")).toBe("1997");
    expect(parseSeed("18446744073709551615")).toBe("18446744073709551615");
  });

  it("trims surrounding whitespace and leading zeros", () => {
    expect(parseSeed("  42 ")).toBe("42");
    expect(parseSeed("007")).toBe("7");
    expect(parseSeed("000")).toBe("0");
  });

  it.each([
    "",
    "   ",
    "-1",
    "+1",
    "1.5",
    "1e3",
    "0x10",
    "1 2",
    "12a",
    "١٢",
    "18446744073709551616",
    "99999999999999999999999",
  ])("rejects %j", (input) => {
    expect(parseSeed(input)).toBeNull();
  });
});
