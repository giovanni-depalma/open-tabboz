import { describe, expect, it } from "vitest";

import {
  browserStorage,
  forgetGame,
  type KeyValueStorage,
  readGame,
  recordActions,
  recordSeed,
  saveGame,
  storageKey,
} from "./storage";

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

describe("storageKey", () => {
  it("keeps one key per scenario id", () => {
    expect(storageKey("tabboz_1997")).toBe("open-tabboz:game:tabboz_1997");
    expect(storageKey("a")).not.toBe(storageKey("b"));
  });
});

describe("saveGame, readGame, forgetGame", () => {
  it("stores the record of each scenario under its own key", () => {
    const storage = new MemoryStorage();
    expect(saveGame(storage, "a", '{"seed":"1"}')).toBe(true);
    expect(saveGame(storage, "b", '{"seed":"2"}')).toBe(true);
    expect(readGame(storage, "a")).toBe('{"seed":"1"}');
    expect(readGame(storage, "b")).toBe('{"seed":"2"}');
    expect(storage.items.get(storageKey("a"))).toBe('{"seed":"1"}');
  });

  it("replaces the record of a scenario after a later step", () => {
    const storage = new MemoryStorage();
    saveGame(storage, "a", "first");
    saveGame(storage, "a", "second");
    expect(readGame(storage, "a")).toBe("second");
  });

  it("reads nothing for a scenario without a stored game", () => {
    expect(readGame(new MemoryStorage(), "a")).toBeNull();
  });

  it("forgets the record of one scenario only", () => {
    const storage = new MemoryStorage();
    saveGame(storage, "a", "x");
    saveGame(storage, "b", "y");
    forgetGame(storage, "a");
    expect(readGame(storage, "a")).toBeNull();
    expect(readGame(storage, "b")).toBe("y");
  });

  it("works without a storage", () => {
    expect(saveGame(null, "a", "x")).toBe(false);
    expect(readGame(null, "a")).toBeNull();
    expect(() => {
      forgetGame(null, "a");
    }).not.toThrow();
  });

  it("swallows what a storage throws", () => {
    const storage = new ThrowingStorage();
    expect(saveGame(storage, "a", "x")).toBe(false);
    expect(readGame(storage, "a")).toBeNull();
    expect(() => {
      forgetGame(storage, "a");
    }).not.toThrow();
  });
});

describe("a full storage", () => {
  it("removes the older record when a save fails", () => {
    const storage = new MemoryStorage();
    saveGame(storage, "a", "step 3");
    storage.setItem = () => {
      throw new DOMException("full", "QuotaExceededError");
    };
    expect(saveGame(storage, "a", "step 4")).toBe(false);
    expect(readGame(storage, "a")).toBeNull();
  });
});

describe("browserStorage", () => {
  it("returns null when reading localStorage throws", () => {
    const scope = {
      get localStorage(): Storage {
        throw new DOMException("denied", "SecurityError");
      },
    };
    expect(browserStorage(scope)).toBeNull();
  });

  it("returns null when there is no localStorage", () => {
    expect(browserStorage({})).toBeNull();
  });

  it("returns the localStorage of the scope", () => {
    const storage = new MemoryStorage();
    expect(browserStorage({ localStorage: storage })).toBe(storage);
  });
});

describe("recordSeed", () => {
  it("reads the seed of a record in its plain form", () => {
    expect(recordSeed('{"format":1,"seed":"42","actions":[]}')).toBe("42");
    expect(recordSeed('{"seed":"+007"}')).toBe("7");
    expect(recordSeed('{"seed":"18446744073709551615"}')).toBe(
      "18446744073709551615",
    );
  });

  it.each(["", "not json", "[]", "null", '{"seed":7}', '{"seed":"x"}', "{}"])(
    "reads no seed from %j",
    (record) => {
      expect(recordSeed(record)).toBeNull();
    },
  );
});

describe("recordActions", () => {
  it("reads the action ids of a record, in order", () => {
    expect(
      recordActions('{"format":1,"seed":"42","actions":["rest","work"]}'),
    ).toEqual(["rest", "work"]);
    expect(recordActions('{"actions":[]}')).toEqual([]);
  });

  it.each([
    "",
    "not json",
    '["rest"]',
    "null",
    "{}",
    '{"actions":"rest"}',
    '{"actions":["rest",2]}',
  ])("reads no actions from %j", (record) => {
    expect(recordActions(record)).toBeNull();
  });
});
