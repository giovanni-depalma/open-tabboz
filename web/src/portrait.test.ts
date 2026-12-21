import { describe, expect, it } from "vitest";

import type { ImageView, ScenarioView } from "./engine";
import { portraitLayers } from "./portrait";

const picture = (name: string, layer?: string): ImageView => ({
  src: `${name}.svg`,
  alt: name,
  ...(layer === undefined ? {} : { layer }),
});

const item = (
  id: string,
  image?: ImageView,
): ScenarioView["items"][number] => ({
  id,
  label: id,
  description: undefined,
  max_owned: 3,
  observable: true,
  ...(image === undefined ? {} : { image }),
});

const status = (
  id: string,
  image?: ImageView,
): NonNullable<ScenarioView["statuses"]>[number] => ({
  id,
  label: id,
  description: undefined,
  duration: undefined,
  observable: true,
  headline: false,
  ...(image === undefined ? {} : { image }),
});

// The layers are declared in the opposite order of the entities on them.
const view: ScenarioView = {
  id: "fixture",
  name: "Fixture",
  description: undefined,
  locale: "en",
  max_steps: 10,
  stats: [],
  actions: [],
  events: [],
  portrait: { base: picture("base"), layers: ["back", "empty", "front"] },
  items: [
    item("hat", picture("hat", "front")),
    item("coat", picture("coat", "back")),
    item("scarf", picture("scarf", "back")),
    item("radio", picture("radio")),
    item("coin"),
  ],
  statuses: [
    status("glow", picture("glow", "back")),
    status("aura", picture("aura", "back")),
    status("tired"),
  ],
};

const drawn = (items: number[], statuses?: number[], of = view) =>
  portraitLayers(of, {
    items,
    ...(statuses === undefined ? {} : { statuses }),
  }).map(({ alt }) => alt);

describe("portraitLayers", () => {
  it("draws nothing without a portrait", () => {
    const bare: ScenarioView = { ...view };
    delete bare.portrait;
    expect(drawn([1, 1, 1, 1, 1], [1, 1, 1], bare)).toEqual([]);
  });

  it("draws only the base when every layer is empty", () => {
    expect(drawn([0, 0, 0, 0, 0], [0, 0, 0])).toEqual(["base"]);
  });

  it("draws layer by layer, items before statuses, in declaration order", () => {
    expect(drawn([1, 1, 1, 0, 0], [1, 1, 0])).toEqual([
      "base",
      "coat",
      "scarf",
      "glow",
      "aura",
      "hat",
    ]);
  });

  it("draws an item owned twice once", () => {
    expect(drawn([0, 2, 0, 0, 0], [0, 0, 0])).toEqual(["base", "coat"]);
  });

  it("draws a status only while it is active", () => {
    expect(drawn([0, 0, 0, 0, 0], [0, 3, 0])).toEqual(["base", "aura"]);
  });

  it("leaves out owned items and active statuses without a layer", () => {
    expect(drawn([0, 0, 0, 1, 1], [0, 0, 1])).toEqual(["base"]);
  });

  it("works for a scenario without statuses", () => {
    const calm: ScenarioView = { ...view };
    delete calm.statuses;
    expect(drawn([1, 0, 0, 0, 0], undefined, calm)).toEqual(["base", "hat"]);
  });
});
