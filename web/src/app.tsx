import { useEffect, useState } from "preact/hooks";

import {
  type EngineError,
  type GameState,
  type LoadedScenario,
  gameRecord,
  initEngine,
  loadScenario,
  newGame,
  type Replay,
  replayGame,
  restoreGame,
} from "./engine";
import type { FeedSlots } from "./feed";
import { GameScreen } from "./game";
import { chooseLanguage, type Messages, messages } from "./i18n";
import { ScenarioCards } from "./picker";
import { scenarioFiles } from "./scenarios";
import { MAX_SEED, parseSeed, randomSeed } from "./seed";
import {
  browserStorage,
  forgetGame,
  readGame,
  recordActions,
  recordSeed,
  saveGame,
} from "./storage";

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
  /** Tells games apart, so that a new game starts a fresh screen. */
  readonly id: number;
  readonly scenario: LoadedScenario;
  readonly seed: string;
  readonly state: GameState;
  /** The feeds at the start of the steps already played, oldest first. */
  readonly history: readonly FeedSlots[];
  /**
   * The step that ended a resumed game, for the end screen; `undefined` for
   * a game that is running or started here.
   */
  readonly final: Replay["last"];
}

/**
 * Replays a saved game to rebuild the feeds it has shown, so that a resumed
 * game orders its feed as before the reload, and its last step, so that a
 * resumed game that has ended can tell why. Any problem gives an empty
 * replay. It moves the engine to the replayed game: call it only on a
 * record that `restoreGame` accepted, and restore the record afterwards.
 */
function pastGame(
  scenario: LoadedScenario,
  seed: string,
  record: string,
): Replay {
  const empty: Replay = { feeds: [], last: undefined };
  const ids = recordActions(record) ?? [];
  const actions = ids.map((id) =>
    scenario.view.actions.findIndex((action) => action.id === id),
  );
  if (actions.includes(-1)) {
    return empty;
  }
  const replay = replayGame(scenario.engine, seed, actions);
  return replay.ok ? replay.value : empty;
}

function loadAll(): Extract<Loading, { phase: "ready" }> {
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
  const [selected, setSelected] = useState("");

  // The interface speaks the language of the selected scenario.
  const locale =
    loading.phase === "ready"
      ? loading.scenarios.find(({ view }) => view.id === selected)?.view.locale
      : undefined;
  const lang = chooseLanguage(locale);
  const t = messages(lang);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    initEngine().then(
      () => {
        const ready = loadAll();
        setSelected(ready.scenarios[0]?.view.id ?? "");
        setLoading(ready);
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
        <p class="tagline">{t.tagline}</p>
      </header>
      <main>
        {loading.phase === "loading" && <p>{t.loading}</p>}
        {loading.phase === "failed" && (
          <p role="alert">{t.engineFailed(loading.message)}</p>
        )}
        {loading.phase === "ready" && (
          <Launcher
            scenarios={loading.scenarios}
            rejected={loading.rejected}
            selected={selected}
            select={setSelected}
            t={t}
          />
        )}
      </main>
      <footer>
        <p>
          {t.license} <a href={SOURCE_URL}>{t.sourceCode}</a>
        </p>
      </footer>
    </>
  );
}

interface LauncherProps {
  readonly scenarios: readonly LoadedScenario[];
  readonly rejected: readonly Rejected[];
  /** The id of the selected scenario. */
  readonly selected: string;
  readonly select: (id: string) => void;
  /** The interface text. */
  readonly t: Messages;
}

function Launcher({ scenarios, rejected, selected, select, t }: LauncherProps) {
  const [seedText, setSeedText] = useState(randomSeed);
  const [advanced, setAdvanced] = useState(false);
  // An object, so that the same text twice in a row still renders: a failed
  // resume also deletes the saved game, which the cards and buttons show.
  const [problem, setProblem] = useState<{ readonly text: string } | null>(
    null,
  );
  const [game, setGame] = useState<Game | null>(null);
  const [storage] = useState(browserStorage);

  // The saved game of a scenario to offer, unless it is the one on screen.
  const savedGame = (id: string) =>
    game?.scenario.view.id === id ? null : readGame(storage, id);
  const saved = savedGame(selected);

  const start = (event: Event) => {
    event.preventDefault();
    const scenario = scenarios.find(({ view }) => view.id === selected);
    if (scenario === undefined) {
      setProblem({ text: t.chooseScenario });
      return;
    }
    const seed = parseSeed(seedText);
    if (seed === null) {
      setProblem({ text: t.badSeed(MAX_SEED.toString()) });
      setAdvanced(true);
      return;
    }
    const result = newGame(scenario.engine, seed);
    if (result.ok) {
      forgetGame(storage, scenario.view.id);
      setProblem(null);
      // The seed field is folded away: starting over must not silently play
      // the same game again. The game screen shows the seed it runs on.
      setSeedText(randomSeed());
      setGame({
        id: (game?.id ?? 0) + 1,
        scenario,
        seed,
        state: result.value,
        history: [],
        final: undefined,
      });
    } else {
      setProblem({ text: describeError(result.error) });
    }
  };

  const resume = () => {
    const scenario = scenarios.find(({ view }) => view.id === selected);
    if (scenario === undefined || saved === null) {
      return;
    }
    const seed = recordSeed(saved);
    const restored = restoreGame(scenario.engine, saved);
    // The engine accepted the record: replay it once more for the feeds it
    // showed, then restore it again, so that a rejected record never leaves
    // the engine in a partly replayed game.
    const past =
      restored.ok && seed !== null
        ? pastGame(scenario, seed, saved)
        : { feeds: [], last: undefined };
    const result = restored.ok ? restoreGame(scenario.engine, saved) : restored;
    if (result.ok) {
      setProblem(null);
      setGame({
        id: (game?.id ?? 0) + 1,
        scenario,
        // The engine accepted the record, so its seed is valid.
        seed: seed ?? "?",
        state: result.value,
        history: past.feeds,
        final: result.value.status === "running" ? undefined : past.last,
      });
    } else {
      forgetGame(storage, scenario.view.id);
      setProblem({ text: t.savedDropped(describeError(result.error)) });
    }
  };

  // Called after every step of the game on screen.
  const save = (scenario: LoadedScenario) => {
    const record = gameRecord(scenario.engine);
    if (record.ok) {
      saveGame(storage, scenario.view.id, record.value);
    }
  };

  const form = (
    <form onSubmit={start}>
      <ScenarioCards
        scenarios={scenarios}
        selected={selected}
        select={select}
        hasSaved={(id) => savedGame(id) !== null}
        t={t}
      />
      <details
        class="advanced"
        open={advanced}
        onToggle={(event) => {
          setAdvanced(event.currentTarget.open);
        }}
      >
        <summary>{t.advanced}</summary>
        <div class="seed-row">
          <label>
            {t.seed}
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
            {t.randomSeed}
          </button>
        </div>
      </details>
      {problem !== null && <p role="alert">{problem.text}</p>}
      <button type="submit" disabled={scenarios.length === 0}>
        {t.newGame}
      </button>
      {saved !== null && (
        <button type="button" onClick={resume}>
          {t.resume}
        </button>
      )}
    </form>
  );

  return (
    <>
      {rejected.map(({ file, error }) => (
        <p key={file} role="alert">
          {t.scenarioRejected(file, describeError(error))}
        </p>
      ))}
      {game === null ? (
        form
      ) : (
        // The key folds the picker again for every new game.
        <details key={game.id} class="picker">
          <summary>{t.changeGame}</summary>
          {form}
        </details>
      )}
      {game !== null && (
        <GameScreen
          key={game.id}
          scenario={game.scenario}
          seed={game.seed}
          initial={game.state}
          initialHistory={game.history}
          initialFinal={game.final}
          onStep={() => {
            save(game.scenario);
          }}
        />
      )}
    </>
  );
}
