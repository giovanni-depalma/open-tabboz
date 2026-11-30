import type { RefObject } from "preact";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";

import {
  type ChangeGroup,
  describeBlocker,
  describeEnding,
  describeStep,
  type LogEntry,
} from "./describe";
import { downloadJson, recordFileName } from "./download";
import {
  type Blocker,
  type GameState,
  type LoadedScenario,
  type ScenarioView,
  gameRecord,
  legality,
  takeAction,
} from "./engine";
import { chooseLanguage, type Messages, messages } from "./i18n";

/** A game as started from the picker. */
export interface GameProps {
  /** The scenario of the game, whose engine was just reset. */
  readonly scenario: LoadedScenario;
  /** The seed, as a decimal string. */
  readonly seed: string;
  /** The state right after the reset. */
  readonly initial: GameState;
  /** Called after every step the player takes, once the state has moved. */
  readonly onStep: () => void;
}

type Legality = readonly (readonly Blocker[] | null)[];

/** The game screen: stats, actions, log, and the ending. */
export function GameScreen({ scenario, seed, initial, onStep }: GameProps) {
  const { engine, view } = scenario;
  // The game screen speaks the language of its own scenario.
  const lang = chooseLanguage(view.locale);
  const t = messages(lang);
  const [state, setState] = useState(initial);
  const [log, setLog] = useState<readonly LogEntry[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const actionsRef = useRef<HTMLUListElement>(null);
  const endRef = useRef<HTMLHeadingElement>(null);

  const ending = describeEnding(state.status, t);
  // Legality changes only with the state; the engine is fixed per game.
  const checked = useMemo(
    () => (ending === null ? legality(engine) : null),
    [engine, state, ending],
  );
  const legal = checked?.ok === true ? checked.value : null;
  const alert = checked?.ok === false ? checked.error.message : problem;

  useEffect(() => {
    if (ending !== null) {
      endRef.current?.focus();
    } else if (
      document.activeElement === null ||
      document.activeElement === document.body
    ) {
      // The button just pressed may now be gone: keep the keyboard in the list.
      actionsRef.current?.querySelector("button")?.focus();
    }
  }, [state, ending]);

  const take = (action: number) => {
    const result = takeAction(engine, action);
    if (!result.ok) {
      setProblem(result.error.message);
      return;
    }
    setProblem(null);
    const entry = describeStep(
      result.value.state.step,
      action,
      result.value.result,
      view,
      t,
    );
    setLog((previous) => [entry, ...previous]);
    setState(result.value.state);
    onStep();
  };

  // The file is the record exactly as the engine returned it.
  const download = () => {
    const record = gameRecord(engine);
    if (record.ok) {
      setProblem(null);
      downloadJson(recordFileName(view.id, seed), record.value);
    } else {
      setProblem(record.error.message);
    }
  };
  const downloadButton = (
    <button type="button" onClick={download}>
      {t.downloadRecord}
    </button>
  );

  return (
    <section aria-labelledby="game-title" class="game" lang={lang}>
      <h2 id="game-title" lang={view.locale}>
        {view.name}
      </h2>
      {view.description !== undefined && (
        <p lang={view.locale}>{view.description}</p>
      )}
      <p>{t.progress(seed, state.step, view.max_steps)}</p>
      {ending === null && <p>{downloadButton}</p>}
      {ending !== null && (
        <div class="ending">
          <h3 ref={endRef} tabIndex={-1}>
            {ending}
          </h3>
          <p>{t.ended(state.step)}</p>
          <p>{downloadButton}</p>
        </div>
      )}
      <Log view={view} log={log} t={t} />
      <StatPanel view={view} state={state} t={t} lang={lang} />
      {alert !== null && <p role="alert">{alert}</p>}
      {legal !== null && (
        <Actions
          view={view}
          legal={legal}
          take={take}
          listRef={actionsRef}
          t={t}
        />
      )}
    </section>
  );
}

interface StatPanelProps {
  readonly view: ScenarioView;
  readonly state: GameState;
  readonly t: Messages;
  /** The interface language, for the chrome inside scenario text. */
  readonly lang: string;
}

function StatPanel({ view, state, t, lang }: StatPanelProps) {
  const owned = view.items.filter(
    (item, index) => item.observable && (state.items[index] ?? 0) > 0,
  );
  const active = (view.statuses ?? []).filter(
    (status, index) => status.observable && (state.statuses?.[index] ?? 0) > 0,
  );
  const feed = (state.feed ?? []).flatMap((slot) => {
    const card = slot > 0 ? view.cards?.[slot - 1] : undefined;
    return card === undefined ? [] : [card];
  });
  return (
    <div lang={view.locale}>
      <h3 lang={lang}>{t.stats}</h3>
      <dl class="stats">
        {view.stats.map((stat, index) =>
          stat.observable ? (
            <div key={stat.id}>
              <dt id={`stat-${stat.id}`}>{stat.label}</dt>
              <dd>
                <meter
                  aria-labelledby={`stat-${stat.id}`}
                  min={stat.min}
                  max={stat.max}
                  value={state.stats[index]}
                />{" "}
                {state.stats[index]}{" "}
                <span class="bounds">
                  ({stat.min}–{stat.max})
                </span>
              </dd>
            </div>
          ) : null,
        )}
      </dl>
      {owned.length > 0 && (
        <p>
          <span lang={lang}>{t.owned}</span>
          {owned.map((item) => item.label).join(", ")}
        </p>
      )}
      {active.length > 0 && (
        <p>
          <span lang={lang}>{t.activeStatuses}</span>
          {active.map((status) => status.label).join(", ")}
        </p>
      )}
      {feed.length > 0 && (
        <>
          <h3 lang={lang}>{t.feed}</h3>
          <ul>
            {feed.map((card, position) => (
              <li key={position}>
                <strong>{card.label}</strong>
                {card.text !== undefined && <> — {card.text}</>}
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

interface ActionsProps {
  readonly view: ScenarioView;
  readonly legal: Legality;
  readonly take: (action: number) => void;
  readonly listRef: RefObject<HTMLUListElement>;
  readonly t: Messages;
}

function Actions({ view, legal, take, listRef, t }: ActionsProps) {
  const available = view.actions.flatMap((action, index) =>
    legal[index] === null ? [{ action, index }] : [],
  );
  const blocked = view.actions.flatMap((action, index) => {
    const blockers = legal[index];
    return blockers ? [{ action, blockers }] : [];
  });
  return (
    <>
      <h3>{t.actions}</h3>
      <ul ref={listRef} class="actions" lang={view.locale}>
        {available.map(({ action, index }) => (
          <li key={action.id}>
            <button
              type="button"
              onClick={() => {
                take(index);
              }}
            >
              {action.label}
            </button>
            {action.description !== undefined && (
              <span class="description">{action.description}</span>
            )}
          </li>
        ))}
      </ul>
      {blocked.length > 0 && (
        <details>
          <summary>{t.unavailable(blocked.length)}</summary>
          <ul class="blocked">
            {blocked.map(({ action, blockers }) => (
              <li key={action.id}>
                <span lang={view.locale}>{action.label}</span>:{" "}
                {blockers
                  .map((blocker) => describeBlocker(blocker, view, t))
                  .join("; ")}
              </li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

interface LogProps {
  readonly view: ScenarioView;
  readonly log: readonly LogEntry[];
  readonly t: Messages;
}

function Group({ view, group }: { view: ScenarioView; group: ChangeGroup }) {
  return (
    <section class={`cause cause-${group.kind}`}>
      <h4>
        {group.title}
        {group.name !== undefined && (
          <>
            : <span lang={view.locale}>{group.name}</span>
          </>
        )}
      </h4>
      {group.note !== undefined && <p class="note">{group.note}</p>}
      {group.texts.map((text, index) => (
        <p key={index} lang={view.locale}>
          {text}
        </p>
      ))}
      {group.changes.length > 0 && (
        <ul class="changes" lang={view.locale}>
          {group.changes.map((line, index) => (
            <li key={index} class={line.direction}>
              {line.text}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Entry({ view, entry }: { view: ScenarioView; entry: LogEntry }) {
  return (
    <>
      {entry.groups.map((group, index) => (
        <Group key={index} view={view} group={group} />
      ))}
      {entry.statuses.length > 0 && (
        <ul class="changes">
          {entry.statuses.map((line, index) => (
            <li key={index}>{line}</li>
          ))}
        </ul>
      )}
    </>
  );
}

function Log({ view, log, t }: LogProps) {
  const [latest, ...earlier] = log;
  return (
    <>
      {/* Always rendered: screen readers announce changes to a live region
          that already exists, not one inserted with its content. */}
      <div class={latest && "latest"} aria-live="polite">
        {latest && (
          <>
            <h3>{t.stepHeading(latest.step)}</h3>
            <Entry view={view} entry={latest} />
          </>
        )}
      </div>
      {earlier.length > 0 && (
        <details class="history">
          <summary>{t.earlierSteps(earlier.length)}</summary>
          <ol class="log">
            {earlier.map((entry) => (
              <li key={entry.step} value={entry.step}>
                <Entry view={view} entry={entry} />
              </li>
            ))}
          </ol>
        </details>
      )}
    </>
  );
}
