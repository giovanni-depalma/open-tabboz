import { describe, expect, it } from "vitest";

import { recordFileName } from "./download";

describe("recordFileName", () => {
  it("names the file after the scenario and the seed", () => {
    expect(recordFileName("tabboz_1997", "1997")).toBe("tabboz_1997-1997.json");
  });

  it("keeps a seed beyond 2^53 exact", () => {
    expect(recordFileName("s", "18446744073709551615")).toBe(
      "s-18446744073709551615.json",
    );
  });
});
