import { describe, expect, it } from "vitest";

import {
  readShowDescriptions,
  SHOW_DESCRIPTIONS_KEY,
  writeShowDescriptions,
} from "./preferences";
import type { KeyValueStorage } from "./storage";

/** An in-memory `localStorage`. */
class MemoryStorage implements KeyValueStorage {
  readonly items = new Map<string, string>();

  getItem(key: string): string | null {
    return this.items.get(key) ?? null;
  }

  setItem(key: string, value: string): void {
    this.items.set(key, value);
  }

  removeItem(key: string): void {
    this.items.delete(key);
  }
}

/** A storage whose every call throws, as a blocked or full one does. */
class ThrowingStorage implements KeyValueStorage {
  getItem(): string | null {
    throw new DOMException("denied", "SecurityError");
  }

  setItem(): void {
    throw new DOMException("full", "QuotaExceededError");
  }

  removeItem(): void {
    throw new DOMException("denied", "SecurityError");
  }
}

describe("the show-descriptions preference", () => {
  it("is off when nothing is stored", () => {
    expect(readShowDescriptions(new MemoryStorage())).toBe(false);
  });

  it("reads back what was written", () => {
    const storage = new MemoryStorage();
    expect(writeShowDescriptions(storage, true)).toBe(true);
    expect(readShowDescriptions(storage)).toBe(true);
    expect(storage.items.get(SHOW_DESCRIPTIONS_KEY)).toBe("true");
    expect(writeShowDescriptions(storage, false)).toBe(true);
    expect(readShowDescriptions(storage)).toBe(false);
  });

  it("is off for a value it did not write", () => {
    const storage = new MemoryStorage();
    storage.setItem(SHOW_DESCRIPTIONS_KEY, "yes");
    expect(readShowDescriptions(storage)).toBe(false);
  });

  it("does not share its key with saved games", () => {
    expect(SHOW_DESCRIPTIONS_KEY.startsWith("open-tabboz:game:")).toBe(false);
  });

  it("works without a storage", () => {
    expect(readShowDescriptions(null)).toBe(false);
    expect(writeShowDescriptions(null, true)).toBe(false);
  });

  it("swallows what a storage throws", () => {
    const storage = new ThrowingStorage();
    expect(readShowDescriptions(storage)).toBe(false);
    expect(writeShowDescriptions(storage, true)).toBe(false);
  });
});
