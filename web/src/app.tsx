import { useEffect, useState } from "preact/hooks";

import {
  type EngineError,
  type GameState,
  type LoadedScenario,
  initEngine,
  loadScenario,
  newGame,
} from "./engine";
import { scenarioFiles } from "./scenarios";
import { MAX_SEED, parseSeed, randomSeed } from "./seed";

/** The repository with the source code of this game (AGPL-3.0 §13). */
export const SOURCE_URL = "https://github.com/giovanni-depalma/open-tabboz";

/** A bundled scenario file that the engine rejected. */
interface Rejected {
  readonly file: string;
  readonly error: EngineError;
}

type Loading =
  | { phase: "loading" }
  | { phase: "failed"; message: string }
  | {
      phase: "ready";
      scenarios: readonly LoadedScenario[];
      rejected: readonly Rejected[];
    };

/** A game started from the picker. */
interface Game {
  readonly scenario: LoadedScenario;
  readonly seed: string;
  readonly state: GameState;
}

function loadAll(): Loading {
  const scenarios: LoadedScenario[] = [];
  const rejected: Rejected[] = [];
  for (const { file, json } of scenarioFiles) {
    const result = loadScenario(json);
    if (result.ok) {
      scenarios.push(result.value);
    } else {
      rejected.push({ file, error: result.error });
    }
  }
  return { phase: "ready", scenarios, rejected };
}

function describeError(error: EngineError): string {
  // The JSON path of the document root is empty.
  return error.path === undefined || error.path === ""
    ? error.message
    : `${error.path}: ${error.message}`;
}

/** The web game. */
export function App() {
  const [loading, setLoading] = useState<Loading>({ phase: "loading" });

  useEffect(() => {
    initEngine().then(
      () => {
        setLoading(loadAll());
      },
      (err: unknown) => {
        setLoading({ phase: "failed", message: String(err) });
      },
    );
  }, []);

  return (
    <>
      <header>
        <h1>open-tabboz</h1>
      </header>
      <main>
        {loading.phase === "loading" && <p>Loading the engine…</p>}
        {loading.phase === "failed" && (
          <p role="alert">The engine failed to load: {loading.message}</p>
        )}
        {loading.phase === "ready" && (
          <Launcher scenarios={loading.scenarios} rejected={loading.rejected} />
        )}
      </main>
      <footer>
        <p>
          open-tabboz is free software, licensed under the GNU Affero General
          Public License v3.0 (AGPL-3.0-only).{" "}
          <a href={SOURCE_URL}>Source code</a>
        </p>
      </footer>
    </>
  );
}

interface LauncherProps {
  readonly scenarios: readonly LoadedScenario[];
  readonly rejected: readonly Rejected[];
}

function Launcher({ scenarios, rejected }: LauncherProps) {
  const [selected, setSelected] = useState(scenarios[0]?.view.id ?? "");
  const [seedText, setSeedText] = useState(randomSeed);
  const [problem, setProblem] = useState<string | null>(null);
  const [game, setGame] = useState<Game | null>(null);

  const start = (event: Event) => {
    event.preventDefault();
    const scenario = scenarios.find(({ view }) => view.id === selected);
    if (scenario === undefined) {
      setProblem("Choose a scenario.");
      return;
    }
    const seed = parseSeed(seedText);
    if (seed === null) {
      setProblem(
        `The seed must be a whole number from 0 to ${MAX_SEED.toString()}.`,
      );
      return;
    }
    const result = newGame(scenario.engine, seed);
    if (result.ok) {
      setProblem(null);
      setGame({ scenario, seed, state: result.value });
    } else {
      setProblem(describeError(result.error));
    }
  };

  return (
    <>
      {rejected.map(({ file, error }) => (
        <p key={file} role="alert">
          Scenario {file} did not load: {describeError(error)}
        </p>
      ))}
      <form onSubmit={start}>
        <label>
          Scenario
          <select
            value={selected}
            onChange={(event) => {
              setSelected(event.currentTarget.value);
            }}
          >
            {scenarios.map(({ view }) => (
              <option key={view.id} value={view.id} lang={view.locale}>
                {view.name}
              </option>
            ))}
          </select>
        </label>
        <div class="seed-row">
          <label>
            Seed
            <input
              inputMode="numeric"
              value={seedText}
              onInput={(event) => {
                setSeedText(event.currentTarget.value);
              }}
            />
          </label>
          <button
            type="button"
            onClick={() => {
              setSeedText(randomSeed());
            }}
          >
            Random seed
          </button>
        </div>
        {problem !== null && <p role="alert">{problem}</p>}
        <button type="submit" disabled={scenarios.length === 0}>
          New game
        </button>
      </form>
      {game !== null && <GameSummary game={game} />}
    </>
  );
}

function GameSummary({ game }: { readonly game: Game }) {
  const { view } = game.scenario;
  return (
    <section aria-labelledby="game-title">
      <h2 id="game-title" lang={view.locale}>
        {view.name}
      </h2>
      {view.description !== undefined && (
        <p lang={view.locale}>{view.description}</p>
      )}
      <p>
        Seed {game.seed} · step {game.state.step} of {view.max_steps}
      </p>
      <dl>
        {view.stats.map((stat, index) =>
          stat.observable ? (
            <div key={stat.id}>
              <dt lang={view.locale}>{stat.label}</dt>
              <dd>{game.state.stats[index]}</dd>
            </div>
          ) : null,
        )}
      </dl>
    </section>
  );
}
