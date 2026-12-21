/**
 * The scenario files bundled into the web game: every `scenarios/*.json` of
 * the repository, as raw text for the engine to load and validate.
 *
 * The end-to-end build (`vite build --mode e2e`, see `playwright.config.ts`)
 * also bundles `tabboz_1997`, the former baseline scenario that now lives with
 * the golden fixtures: the e2e tests play it because it is small and is not
 * rebalanced. It bundles the fixtures in `web/e2e/scenarios/` too, such as
 * `picture_day`, which has images (see `images.ts`). The game served to
 * players never contains any of them.
 */

const shipped = import.meta.glob<string>("../../scenarios/*.json", {
  query: "?raw",
  import: "default",
  eager: true,
});

const testOnly: Record<string, string> =
  import.meta.env.MODE === "e2e"
    ? import.meta.glob<string>(
        [
          "../../tests/golden/scenarios/tabboz_1997.json",
          "../e2e/scenarios/*.json",
        ],
        {
          query: "?raw",
          import: "default",
          eager: true,
        },
      )
    : {};

/** A bundled scenario file. */
export interface ScenarioFile {
  /** The file name, e.g. `outrage_bubble.json`. */
  readonly file: string;
  /** The JSON text. */
  readonly json: string;
}

/** The bundled scenario files, sorted by file name. */
export const scenarioFiles: readonly ScenarioFile[] = Object.entries({
  ...shipped,
  ...testOnly,
})
  .map(([path, json]) => ({
    file: path.slice(path.lastIndexOf("/") + 1),
    json,
  }))
  .sort((a, b) => a.file.localeCompare(b.file));
