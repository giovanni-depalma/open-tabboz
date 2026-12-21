import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// What Vite serves for each file: a path, or a `data:` URL for a small one.
import coverUrl from "../e2e/scenarios/picture_day/cover.svg?url";
import hatUrl from "../e2e/scenarios/picture_day/items/hat.svg?url";

/** Loads the module as a build in the given Vite mode would. */
async function load(mode: string) {
  vi.stubEnv("MODE", mode);
  const { resolveImage } = await import("./images");
  const { scenarioFiles } = await import("./scenarios");
  return { resolveImage, scenarioFiles };
}

/** Collects every `src` of a parsed scenario document. */
function sources(value: unknown): string[] {
  if (typeof value !== "object" || value === null) {
    return [];
  }
  return Object.entries(value).flatMap(([key, child]) =>
    key === "src" && typeof child === "string" ? [child] : sources(child),
  );
}

beforeEach(() => {
  vi.resetModules();
});

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("resolveImage", () => {
  it("finds a bundled image, also in a subdirectory", async () => {
    const { resolveImage } = await load("e2e");
    expect(resolveImage("picture_day", "cover.svg")).toBe(coverUrl);
    expect(resolveImage("picture_day", "items/hat.svg")).toBe(hatUrl);
  });

  it("gives undefined for a file that is not bundled", async () => {
    const { resolveImage } = await load("e2e");
    expect(resolveImage("picture_day", "missing.svg")).toBeUndefined();
    expect(resolveImage("picture_day", "hat.svg")).toBeUndefined();
  });

  it("does not find the image of another scenario", async () => {
    const { resolveImage } = await load("e2e");
    expect(resolveImage("tabboz_1997", "cover.svg")).toBeUndefined();
  });

  it("bundles every image the fixture scenario names", async () => {
    const { resolveImage, scenarioFiles } = await load("e2e");
    const fixture = scenarioFiles.find(
      ({ file }) => file === "picture_day.json",
    );
    const srcs = sources(JSON.parse(fixture?.json ?? "null"));
    expect(srcs).not.toEqual([]);
    expect(
      srcs.filter((src) => resolveImage("picture_day", src) === undefined),
    ).toEqual([]);
  });

  it("leaves the fixture out of the game served to players", async () => {
    const { resolveImage, scenarioFiles } = await load("production");
    expect(resolveImage("picture_day", "cover.svg")).toBeUndefined();
    expect(scenarioFiles.map(({ file }) => file)).not.toContain(
      "picture_day.json",
    );
  });
});
