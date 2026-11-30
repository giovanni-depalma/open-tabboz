/**
 * The scenario files bundled into the web game: every `scenarios/*.json` of
 * the repository, as raw text for the engine to load and validate.
 */

const files = import.meta.glob<string>("../../scenarios/*.json", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** A bundled scenario file. */
export interface ScenarioFile {
  /** The file name, e.g. `tabboz_1997.json`. */
  readonly file: string;
  /** The JSON text. */
  readonly json: string;
}

/** The bundled scenario files, sorted by file name. */
export const scenarioFiles: readonly ScenarioFile[] = Object.entries(files)
  .map(([path, json]) => ({
    file: path.slice(path.lastIndexOf("/") + 1),
    json,
  }))
  .sort((a, b) => a.file.localeCompare(b.file));
