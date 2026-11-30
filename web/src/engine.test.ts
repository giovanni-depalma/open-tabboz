import { describe, expect, it } from "vitest";

import { attempt, isEngineError } from "./engine";

describe("isEngineError", () => {
  it("accepts the thrown error objects", () => {
    expect(isEngineError({ kind: "argument", message: "bad seed" })).toBe(true);
    expect(
      isEngineError({ kind: "scenario", message: "unknown stat", path: "" }),
    ).toBe(true);
  });

  it.each([
    null,
    undefined,
    "boom",
    42,
    new Error("boom"),
    { kind: "unknown", message: "x" },
    { kind: "toString", message: "x" },
    { kind: "state" },
    { kind: "state", message: "x", path: 3 },
  ])("rejects %j", (value) => {
    expect(isEngineError(value)).toBe(false);
  });
});

describe("attempt", () => {
  it("returns the value of a call that succeeds", () => {
    expect(attempt(() => 7)).toEqual({ ok: true, value: 7 });
  });

  it("returns a thrown EngineError unchanged", () => {
    const error = { kind: "action", message: "the episode has ended" };
    expect(
      attempt(() => {
        // tabboz-wasm throws plain `EngineError` objects, not `Error`s.
        // eslint-disable-next-line @typescript-eslint/only-throw-error
        throw error;
      }),
    ).toEqual({ ok: false, error });
  });

  it("turns any other thrown value into an internal error", () => {
    expect(
      attempt(() => {
        throw new TypeError("glue bug");
      }),
    ).toEqual({
      ok: false,
      error: { kind: "internal", message: "TypeError: glue bug" },
    });
  });
});
