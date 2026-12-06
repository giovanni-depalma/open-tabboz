import { describe, expect, it } from "vitest";

import { chooseLanguage, LANGUAGES, messages } from "./i18n";

describe("messages", () => {
  it("has the same keys in every language", () => {
    const keys = LANGUAGES.map((lang) => Object.keys(messages(lang)).sort());
    for (const other of keys.slice(1)) {
      expect(other).toEqual(keys[0]);
    }
  });

  it("uses the singular for one turn and the plural otherwise", () => {
    expect(messages("it").ended(1)).toContain("1 turno.");
    expect(messages("it").ended(3)).toContain("3 turni.");
    expect(messages("en").ended(1)).toContain("1 step.");
    expect(messages("en").ended(0)).toContain("0 steps.");
  });

  it("counts the remaining turns of a status", () => {
    expect(messages("it").statusRemaining(1)).toBe("ancora 1 turno");
    expect(messages("it").statusRemaining(3)).toBe("ancora 3 turni");
    expect(messages("en").statusRemaining(1)).toBe("1 more step");
    expect(messages("en").statusRemaining(3)).toBe("3 more steps");
  });
});

describe("chooseLanguage", () => {
  it.each([
    ["it", "it"],
    ["en", "en"],
    ["it-IT", "it"],
    ["IT", "it"],
    ["en_GB", "en"],
    ["fr", "en"],
    ["", "en"],
    [undefined, "en"],
  ] as const)("chooses %s → %s", (locale, lang) => {
    expect(chooseLanguage(locale)).toBe(lang);
  });
});
