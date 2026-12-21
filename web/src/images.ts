/**
 * The scenario images bundled into the web game: every picture under
 * `scenarios/<scenario id>/`, as the URL Vite serves it at.
 *
 * The end-to-end build (`vite build --mode e2e`) also bundles the images of
 * the fixture scenario in `web/e2e/scenarios/`, like `scenarios.ts` does for
 * its JSON. The game served to players never contains them.
 */

const shipped = import.meta.glob<string>(
  "../../scenarios/*/**/*.{svg,png,webp}",
  { query: "?url", import: "default", eager: true },
);

const testOnly: Record<string, string> =
  import.meta.env.MODE === "e2e"
    ? import.meta.glob<string>("../e2e/scenarios/*/**/*.{svg,png,webp}", {
        query: "?url",
        import: "default",
        eager: true,
      })
    : {};

const ROOT = "scenarios/";

/** The URL of each image, by `<scenario id>/<src>`. */
const urls: ReadonlyMap<string, string> = new Map(
  Object.entries({ ...shipped, ...testOnly }).map(([path, url]) => [
    path.slice(path.indexOf(ROOT) + ROOT.length),
    url,
  ]),
);

/**
 * Finds the bundled file of a scenario image.
 *
 * @param scenarioId - The id of the scenario that declares the image.
 * @param src - The `src` of the image, relative to the directory named
 *   after the scenario id (`docs/scenario-format.md`, *Images*).
 * @returns The URL of the file, or `undefined` when it is not bundled.
 */
export function resolveImage(
  scenarioId: string,
  src: string,
): string | undefined {
  return urls.get(`${scenarioId}/${src}`);
}
