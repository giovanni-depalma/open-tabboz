import type { RefObject } from "preact";
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "preact/hooks";

import {
  type ActiveStatus,
  activeStatuses,
  blockedReasons,
  type CauseKind,
  type ChangeGroup,
  deltasByStat,
  describeBlocker,
  describeEnding,
  describeStep,
  type DeltaBadge,
  endingEvents,
  endingQuip,
  headlineStatuses,
  itemPicture,
  isListed,
  latestFiring,
  type LogEntry,
  statLevel,
  valueLabel,
  valueText,
} from "./describe";
import { downloadJson, recordFileName } from "./download";
import {
  type GameState,
  type LoadedScenario,
  type ReplayedStep,
  type ScenarioView,
  gameRecord,
  legality,
  takeAction,
} from "./engine";
import { chooseLanguage, type Messages, messages } from "./i18n";
import { type FeedSlots, feedOrder } from "./feed";
import { groupActions, type Legality } from "./menu";
import { readShowDescriptions, writeShowDescriptions } from "./preferences";
import { Portrait, ScenarioImage } from "./picture";
import { browserStorage } from "./storage";

/** A game as started from the picker. */
export interface GameProps {
  /** The scenario of the game, whose engine was just reset. */
  readonly scenario: LoadedScenario;
  /** The seed, as a decimal string. */
  readonly seed: string;
  /** The state right after the reset. */
  readonly initial: GameState;
  /**
   * The feeds at the start of the steps played before `initial`, oldest
   * first: empty for a new game, replayed for a resumed one.
   */
  readonly initialHistory: readonly FeedSlots[];
  /**
   * The step that ended a resumed game, so that its end screen can tell why;
   * `undefined` otherwise.
   */
  readonly initialFinal: ReplayedStep | undefined;
  /** Called after every step the player takes, once the state has moved. */
  readonly onStep: () => void;
}

/** The game screen: stats, actions, log, and the ending. */
export function GameScreen({
  scenario,
  seed,
  initial,
  initialHistory,
  initialFinal,
  onStep,
}: GameProps) {
  const { engine, view } = scenario;
  // The game screen speaks the language of its own scenario.
  const lang = chooseLanguage(view.locale);
  const t = messages(lang);
  const [state, setState] = useState(initial);
  // What the feed showed at the start of every step, for its display order.
  const [history, setHistory] = useState(initialHistory);
  const [log, setLog] = useState<readonly LogEntry[]>(() =>
    initialFinal === undefined
      ? []
      : [
          describeStep(
            initial.step,
            initialFinal.action,
            initialFinal.result,
            view,
            t,
            initialFinal.before,
          ),
        ],
  );
  // The deltas of the latest step, per stat, for the feedback on the bars.
  const [deltas, setDeltas] = useState<readonly (readonly DeltaBadge[])[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  // The game info is open until the first step, then the player decides.
  const [infoOpen, setInfoOpen] = useState(initial.step === 0);
  // Compact actions and statuses unless the player asked for the
  // descriptions; one switch for both, remembered across games.
  const [showDescriptions, setShowDescriptions] = useState(() =>
    readShowDescriptions(browserStorage()),
  );
  const changeShowDescriptions = (show: boolean) => {
    setShowDescriptions(show);
    writeShowDescriptions(browserStorage(), show);
  };
  const sectionRef = useRef<HTMLElement>(null);
  const latestRef = useRef<HTMLDivElement>(null);
  const actionsRef = useRef<HTMLDivElement>(null);
  const endingRef = useRef<HTMLDivElement>(null);
  const endRef = useRef<HTMLHeadingElement>(null);

  const ending = describeEnding(state.status, t);
  const quip = endingQuip(state.status, t);
  // The final step's events are the story of the ending.
  const story = ending === null ? [] : endingEvents(log[0]);
  // Legality changes only with the state; the engine is fixed per game.
  const checked = useMemo(
    () => (ending === null ? legality(engine) : null),
    [engine, state, ending],
  );
  const legal = checked?.ok === true ? checked.value : null;
  const alert = checked?.ok === false ? checked.error.message : problem;

  // A new game brings its screen into view, below the picker.
  useEffect(() => {
    sectionRef.current?.scrollIntoView({ block: "start" });
  }, []);

  useEffect(() => {
    if (ending !== null) {
      // Show the end screen whole, wherever the layout put it.
      endingRef.current?.scrollIntoView({ block: "start" });
      endRef.current?.focus({ preventScroll: true });
      return;
    }
    // The outcome of a step is above the actions: bring it back into view
    // if the player scrolled down to pick an action.
    const latest = latestRef.current;
    latest?.scrollIntoView({ block: "nearest" });
    // A panel taller than the screen is aligned by its end: show its start
    // instead, where the step heading and any milestone are, below the
    // sticky phone bar that the scroll margin keeps clear.
    if (
      latest !== null &&
      latest.getBoundingClientRect().top <
        parseFloat(getComputedStyle(latest).scrollMarginTop)
    ) {
      latest.scrollIntoView({ block: "start" });
    }
    if (
      document.activeElement === null ||
      document.activeElement === document.body
    ) {
      // The button just pressed may now be gone: keep the keyboard on the
      // first available action.
      actionsRef.current
        ?.querySelector("button")
        ?.focus({ preventScroll: true });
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
      state.statuses,
    );
    setLog((previous) => [entry, ...previous]);
    setDeltas(deltasByStat(result.value.result, view));
    setHistory((previous) => [...previous, state.feed ?? []]);
    setState(result.value.state);
    setInfoOpen(false);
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
    <section
      ref={sectionRef}
      aria-labelledby="game-title"
      class="game"
      lang={lang}
    >
      <div class="game-header">
        <h2 id="game-title" lang={view.locale}>
          {view.name}
        </h2>
        <p class="progress">{t.progress(seed, state.step, view.max_steps)}</p>
        <details
          class="game-info"
          open={infoOpen}
          onToggle={(event) => {
            setInfoOpen(event.currentTarget.open);
          }}
        >
          <summary>{t.gameInfo}</summary>
          <div class="game-info-body">
            {view.description !== undefined && (
              <p lang={view.locale}>{view.description}</p>
            )}
            {ending === null && <p>{downloadButton}</p>}
          </div>
        </details>
      </div>
      <div class="board">
        <StatPanel
          view={view}
          state={state}
          deltas={deltas}
          showDescriptions={showDescriptions}
          t={t}
          lang={lang}
        />
        <div class="play">
          {ending !== null && (
            <div ref={endingRef} class={`ending ending-${state.status}`}>
              {/* The mark of the ending is drawn by the style sheet. */}
              <span class="emblem" aria-hidden="true" />
              <h3 ref={endRef} tabIndex={-1}>
                {ending}
              </h3>
              {quip !== null && <p class="quip">{quip}</p>}
              {story.map((event, index) => (
                <section
                  key={index}
                  // An event without a text or a picture is a bare line, so
                  // that what tells the ending stands out.
                  class={
                    event.texts.length === 0 && event.image === undefined
                      ? "ending-event bare"
                      : "ending-event"
                  }
                  lang={view.locale}
                >
                  {event.name !== undefined && <h4>{event.name}</h4>}
                  <ScenarioImage
                    view={view}
                    image={event.image}
                    kind="ending"
                  />
                  {event.texts.map((text, line) => (
                    <p key={line}>{text}</p>
                  ))}
                </section>
              ))}
              <p>{t.ended(state.step)}</p>
              <p>{downloadButton}</p>
            </div>
          )}
          <Latest
            view={view}
            log={log}
            t={t}
            latestRef={latestRef}
            eventTexts={ending === null}
          />
          {alert !== null && <p role="alert">{alert}</p>}
          {legal !== null && (
            <Actions
              view={view}
              feed={
                state.feed === undefined
                  ? undefined
                  : feedOrder(state.feed, history)
              }
              legal={legal}
              log={log}
              take={take}
              actionsRef={actionsRef}
              showDescriptions={showDescriptions}
              onShowDescriptions={changeShowDescriptions}
              t={t}
              lang={lang}
            />
          )}
          <History view={view} log={log} t={t} />
        </div>
      </div>
    </section>
  );
}

interface StatPanelProps {
  readonly view: ScenarioView;
  readonly state: GameState;
  /** The deltas of the latest step, per stat, as `deltasByStat` lists them. */
  readonly deltas: readonly (readonly DeltaBadge[])[];
  /** Whether the status descriptions start open. */
  readonly showDescriptions: boolean;
  readonly t: Messages;
  /** The interface language, for the chrome inside scenario text. */
  readonly lang: string;
}

function StatPanel({
  view,
  state,
  deltas,
  showDescriptions,
  t,
  lang,
}: StatPanelProps) {
  // On a phone the panel is a bar; the player opens the whole panel.
  const [expanded, setExpanded] = useState(false);
  // A step closes it: the outcome of the step must not be hidden under it.
  useEffect(() => {
    setExpanded(false);
  }, [state.step]);
  // The height of the bar, which grows with the headline statuses: the
  // outcome of a step scrolls into view below it, and the open panel fills
  // the rest of the screen (see the style sheet).
  const dashboardRef = useRef<HTMLElement>(null);
  const statBarRef = useRef<HTMLDivElement>(null);
  const toggleRef = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const dashboard = dashboardRef.current;
    const game = dashboard?.closest<HTMLElement>(".game");
    if (dashboard === null || game === null || game === undefined) {
      return;
    }
    const measure = () => {
      game.style.setProperty(
        "--bar-height",
        `${String(dashboard.offsetHeight)}px`,
      );
      // Its first line alone, with the toggle: on a short screen the open
      // panel covers the rest.
      const line = statBarRef.current;
      if (line !== null) {
        game.style.setProperty(
          "--bar-line-height",
          `${String(line.offsetTop + line.offsetHeight)}px`,
        );
      }
    };
    // The observer first reports after a while: a panel opened before then
    // would be out of place.
    measure();
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(dashboard);
    return () => {
      observer.disconnect();
    };
  }, []);
  // The open panel fills the screen below the bar: bring the bar to the top
  // first if the game header is still above it. Once there it sticks, and
  // opening the panel moves nothing.
  useLayoutEffect(() => {
    const dashboard = dashboardRef.current;
    if (
      expanded &&
      dashboard !== null &&
      dashboard.getBoundingClientRect().top >
        (parseFloat(getComputedStyle(dashboard).top) || 0)
    ) {
      dashboard.scrollIntoView({ block: "start" });
    }
  }, [expanded]);
  // The open panel covers the game: close it on Escape, when the keyboard
  // moves on to something behind it, and when the screen turns wide, where
  // the whole panel is always shown. A layout effect: a plain one starts to
  // listen after the paint, and misses a focus that moves on at once.
  useLayoutEffect(() => {
    const dashboard = dashboardRef.current;
    if (!expanded || dashboard === null) {
      return;
    }
    const wide = window.matchMedia("(min-width: 60rem)");
    const close = () => {
      setExpanded(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        close();
        toggleRef.current?.focus({ preventScroll: true });
      }
    };
    const onFocusOut = ({ relatedTarget }: FocusEvent) => {
      if (relatedTarget instanceof Node && !dashboard.contains(relatedTarget)) {
        close();
      }
    };
    dashboard.addEventListener("keydown", onKeyDown);
    dashboard.addEventListener("focusout", onFocusOut);
    wide.addEventListener("change", close);
    return () => {
      dashboard.removeEventListener("keydown", onKeyDown);
      dashboard.removeEventListener("focusout", onFocusOut);
      wide.removeEventListener("change", close);
    };
  }, [expanded]);
  const recent = view.stats.flatMap((stat, index) => {
    const badges = deltas[index] ?? [];
    return isListed(stat) && badges.length > 0
      ? [{ stat, value: state.stats[index] ?? stat.min, badges }]
      : [];
  });
  const owned = view.items.filter(
    (item, index) => item.observable && (state.items[index] ?? 0) > 0,
  );
  // An item with a picture of its own gets an entry; the others, such as the
  // ones drawn on the portrait, are only named.
  const pictured = owned.filter((item) => itemPicture(item) !== undefined);
  const named = owned.filter((item) => itemPicture(item) === undefined);
  const active = activeStatuses(view, state.statuses);
  const headline = headlineStatuses(view, state.statuses);
  return (
    <section
      ref={dashboardRef}
      class={expanded ? "dashboard expanded" : "dashboard"}
      aria-labelledby="stats-title"
      lang={view.locale}
      // Beside the play area it scrolls on its own when too tall: it
      // takes the focus so that the keyboard can scroll it too.
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
      tabIndex={0}
    >
      <h3 id="stats-title" lang={lang}>
        {t.stats}
      </h3>
      {/* The phone bar, hidden by the style sheet beside the play area. */}
      <div ref={statBarRef} class="stat-bar" lang={lang}>
        <p class="turn">
          <span aria-hidden="true">
            {t.turnShort(state.step, view.max_steps)}
          </span>
          <span class="visually-hidden">
            {t.turnLong(state.step, view.max_steps)}
          </span>
        </p>
        {recent.length > 0 && (
          <ul
            class="changed-stats"
            aria-label={t.changedStats}
            lang={view.locale}
            // The strip scrolls sideways when the changes do not fit: it
            // takes the focus so that the keyboard can scroll it too.
            // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
            tabIndex={0}
          >
            {recent.map(({ stat, value, badges }) => (
              <li key={stat.id}>
                <span class="name">{stat.label}</span>{" "}
                <span class="value">{valueText(stat, value)}</span>
                {badges.map(
                  (delta, position) =>
                    // A delta between two named values has no text: the
                    // stat is listed without a badge.
                    delta.text !== undefined && (
                      <span key={position} class={delta.direction}>
                        {" "}
                        {delta.text}
                      </span>
                    ),
                )}
              </li>
            ))}
          </ul>
        )}
        <button
          ref={toggleRef}
          type="button"
          class="stat-toggle"
          aria-expanded={expanded}
          aria-controls="stats-panel"
          onClick={() => {
            setExpanded((open) => !open);
          }}
        >
          {t.allStats}
        </button>
      </div>
      {headline.length > 0 && (
        // Outside the panel: on a phone it stays in the bar, closed or
        // open. Not a live region: the log announces the step that changed
        // it.
        <section class="headline" aria-labelledby="headline-title">
          <h4 id="headline-title" lang={lang}>
            {t.headline}
          </h4>
          <ul>
            {headline.map((status) => (
              <li key={status.id}>
                <ScenarioImage
                  view={view}
                  image={status.image}
                  kind="headline"
                />
                <p class="headline-label">
                  {status.label}
                  {status.remaining !== undefined && (
                    <span class="remaining" lang={lang}>
                      {" "}
                      ({t.statusRemaining(status.remaining)})
                    </span>
                  )}
                </p>
                {status.description !== undefined && (
                  <p class="description">{status.description}</p>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
      <div
        id="stats-panel"
        class="stats-panel"
        // Open on a phone, the panel scrolls on its own: it takes the focus
        // so that the keyboard can scroll it too.
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={expanded ? 0 : undefined}
        role={expanded ? "group" : undefined}
        aria-label={expanded ? t.allStats : undefined}
      >
        {/* Phone only: there the bar has room for the headline labels, not
            for their descriptions. The style sheet shows the labels here
            when the bar does not make them clear. */}
        {headline.length > 0 && (
          <div class="headline-details">
            {headline.map((status) => (
              <p key={status.id}>
                <strong>{status.label}</strong>
                {status.description !== undefined && (
                  <span class="description">{status.description}</span>
                )}
              </p>
            ))}
          </div>
        )}
        <Portrait view={view} state={state} />
        <dl class="stats">
          {view.stats.map((stat, index) => {
            if (!isListed(stat)) {
              return null;
            }
            const value = state.stats[index] ?? stat.min;
            const changed = deltas[index] ?? [];
            const pulse = changed.length > 0 ? state.step : -1;
            // A delta between two named values has no text, and no badge:
            // the bar still pulses for it.
            const shownDeltas = changed.filter(
              (delta) => delta.text !== undefined,
            );
            const named = valueLabel(stat, value);
            return (
              <div key={stat.id} class="stat">
                <dt id={`stat-${stat.id}`}>{stat.label}</dt>
                <dd>
                  <span class="reading">
                    {shownDeltas.length > 0 && (
                      // The log reads the same deltas out; this is decoration.
                      // A new key on every step restarts its animation.
                      <span key={pulse} class="pop" aria-hidden="true">
                        {shownDeltas.map((delta, position) => (
                          <span key={position} class={delta.direction}>
                            {delta.text}
                          </span>
                        ))}
                      </span>
                    )}
                    <span class="value">{named ?? value}</span>
                  </span>
                  <span class={changed.length > 0 ? "bar changed" : "bar"}>
                    {/* The bounds are the meter's tooltip and description. */}
                    <meter
                      class={`level-${statLevel(value, stat.min, stat.max)}`}
                      aria-labelledby={`stat-${stat.id}`}
                      title={`${String(stat.min)}–${String(stat.max)}`}
                      min={stat.min}
                      max={stat.max}
                      value={value}
                      // A named value is read out by name, like it is shown.
                      aria-valuetext={named}
                    />
                    {/* The meter stays mounted; a new key on every step
                      restarts the pulse of this decorative ring. */}
                    {changed.length > 0 && (
                      <span key={pulse} class="ring" aria-hidden="true" />
                    )}
                  </span>
                </dd>
              </div>
            );
          })}
        </dl>
        {owned.length > 0 && (
          <div class="owned">
            <p>
              <span id="owned-title" lang={lang}>
                {t.owned}
              </span>
              {named.map((item) => item.label).join(", ")}
            </p>
            {pictured.length > 0 && (
              <ul aria-labelledby="owned-title">
                {pictured.map((item) => (
                  <li key={item.id}>
                    <ScenarioImage
                      view={view}
                      image={itemPicture(item)}
                      kind="item"
                    />
                    {item.label}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
        {active.length > 0 && (
          <div class="statuses">
            <p id="statuses-title" lang={lang}>
              {t.activeStatuses}
            </p>
            <ul aria-labelledby="statuses-title" lang={view.locale}>
              {active.map((status) => (
                <StatusEntry
                  // The switch re-keys the entries, which then open or close
                  // to follow it; in between, the player opens each one.
                  key={`${status.id}-${String(showDescriptions)}`}
                  status={status}
                  open={showDescriptions}
                  t={t}
                  lang={lang}
                />
              ))}
            </ul>
          </div>
        )}
      </div>
    </section>
  );
}

interface StatusEntryProps {
  readonly status: ActiveStatus;
  /** Whether the description starts open. */
  readonly open: boolean;
  readonly t: Messages;
  /** The interface language, for the remaining turns. */
  readonly lang: string;
}

/**
 * An active status: its label and remaining turns, with the description, if
 * any, one click or keypress away in a disclosure.
 */
function StatusEntry({ status, open, t, lang }: StatusEntryProps) {
  // One inline element, so that the label and the turns wrap as one text.
  const name = (
    <span>
      {status.label}
      {status.remaining !== undefined && (
        <span class="remaining" lang={lang}>
          {" "}
          ({t.statusRemaining(status.remaining)})
        </span>
      )}
    </span>
  );
  return (
    <li>
      {status.description === undefined ? (
        name
      ) : (
        <details open={open}>
          <summary>{name}</summary>
          <p class="description">{status.description}</p>
        </details>
      )}
    </li>
  );
}

interface ActionsProps {
  readonly view: ScenarioView;
  /** The feed slots in display order, `undefined` without a feed. */
  readonly feed: FeedSlots | undefined;
  readonly legal: Legality;
  /** The log, newest first, for the text of an open encounter. */
  readonly log: readonly LogEntry[];
  readonly take: (action: number) => void;
  readonly actionsRef: RefObject<HTMLDivElement>;
  /** Whether the action descriptions are shown under the labels. */
  readonly showDescriptions: boolean;
  /** Called when the player flips the description switch. */
  readonly onShowDescriptions: (show: boolean) => void;
  readonly t: Messages;
  /** The interface language, for the chrome inside scenario text. */
  readonly lang: string;
}

/**
 * The available actions: the open encounters with their answers, then the
 * posts in the feed, least recently seen first, each with its reactions,
 * then the static menu, then the unavailable actions. The DOM order is the
 * display order, so the keyboard and screen readers follow it too, and the
 * keyboard lands on the first answer after a step.
 */
function Actions({
  view,
  feed,
  legal,
  log,
  take,
  actionsRef,
  showDescriptions,
  onShowDescriptions,
  t,
  lang,
}: ActionsProps) {
  const { encounters, posts, menu, blocked, hidden } = groupActions(
    view,
    feed,
    legal,
  );
  const actionCard = (index: number) => {
    const action = view.actions[index];
    return (
      action !== undefined && (
        <ActionCard
          key={action.id}
          index={index}
          action={action}
          take={take}
          showDescription={showDescriptions}
          tagsLabel={t.actionTags}
          lang={lang}
        />
      )
    );
  };
  return (
    <div ref={actionsRef} class="choices">
      {encounters.map(({ event: index, answers, blocked: held }) => {
        const event = view.events[index];
        // The text the engine reported the latest time the event fired;
        // none in this session (a resumed game) leaves only the label.
        const texts = latestFiring(log, index) ?? [];
        return (
          event !== undefined && (
            <section
              key={event.id}
              class="encounter"
              aria-labelledby={`encounter-${event.id}`}
            >
              <p class="encounter-kicker">{t.encounter}</p>
              <h3 id={`encounter-${event.id}`} lang={view.locale}>
                {event.label}
              </h3>
              <ScenarioImage view={view} image={event.image} kind="scene" />
              {texts.map((text, position) => (
                <p key={position} lang={view.locale}>
                  {text}
                </p>
              ))}
              <ul class="actions" lang={view.locale}>
                {answers.map(actionCard)}
              </ul>
              {held.length > 0 && (
                // The reasons the engine reported, each once.
                <p class="encounter-blocked">
                  {t.blockedAnswers(held.length)}:{" "}
                  {blockedReasons(held, view, t).join("; ")}
                </p>
              )}
            </section>
          )
        );
      })}
      {(encounters.length > 0 || posts.length > 0 || menu.length > 0) && (
        <label class="toggle">
          <input
            type="checkbox"
            checked={showDescriptions}
            onChange={(event) => {
              onShowDescriptions(event.currentTarget.checked);
            }}
          />
          {t.showDescriptions}
        </label>
      )}
      {posts.length > 0 && (
        <>
          <h3>{t.feed}</h3>
          <ul class="feed" lang={view.locale}>
            {posts.map(({ card: index, reactions, blocked: held }) => {
              const post = view.cards?.[index];
              return (
                post !== undefined && (
                  <li key={post.id} class="post">
                    <h4>{post.label}</h4>
                    <ScenarioImage
                      view={view}
                      image={post.image}
                      kind="thumbnail"
                    />
                    {post.text !== undefined && <p>{post.text}</p>}
                    {reactions.length > 0 && (
                      <ul class="actions">{reactions.map(actionCard)}</ul>
                    )}
                    {held.length > 0 && (
                      // The reasons the engine reported, each once.
                      <p class="post-blocked" lang={lang}>
                        {t.blockedReactions(held.length)}:{" "}
                        {blockedReasons(held, view, t).join("; ")}
                      </p>
                    )}
                  </li>
                )
              );
            })}
          </ul>
        </>
      )}
      {menu.length > 0 && (
        <>
          <h3>{t.actions}</h3>
          <ul class="actions" lang={view.locale}>
            {menu.map(actionCard)}
          </ul>
        </>
      )}
      {blocked.length > 0 && (
        <details>
          <summary>{t.unavailable(blocked.length)}</summary>
          <ul class="blocked">
            {blocked.map(({ action, blockers }) => (
              <li key={action}>
                <span lang={view.locale}>{view.actions[action]?.label}</span>:{" "}
                {blockers
                  .map((blocker) => describeBlocker(blocker, view, t))
                  .join("; ")}
              </li>
            ))}
          </ul>
        </details>
      )}
      {hidden > 0 && <p class="note">{t.hiddenReactions}</p>}
    </div>
  );
}

interface ActionCardProps {
  readonly index: number;
  readonly action: ScenarioView["actions"][number];
  readonly take: (action: number) => void;
  /** Whether the description is shown under the label. */
  readonly showDescription: boolean;
  /** The name of the list of tags, in the interface language. */
  readonly tagsLabel: string;
  /** The interface language, for the name of the list of tags. */
  readonly lang: string;
}

/**
 * An available action: a compact card that can be clicked anywhere, with
 * the label and the tags of the action. The description is always the
 * button's accessible description and tooltip; it is shown under the label
 * only when the player asks for it.
 */
function ActionCard({
  index,
  action,
  take,
  showDescription,
  tagsLabel,
  lang,
}: ActionCardProps) {
  const tags = action.tags ?? [];
  return (
    <li class="card">
      <button
        type="button"
        title={action.description}
        aria-describedby={
          action.description === undefined ? undefined : `action-${action.id}`
        }
        onClick={() => {
          take(index);
        }}
      >
        {action.label}
      </button>
      {tags.length > 0 && (
        // The format gives tags no labels: the chips show the tag ids,
        // which are English snake_case whatever the scenario locale.
        <ul class="tags" aria-label={tagsLabel} lang={lang}>
          {tags.map((tag) => (
            <li key={tag} lang="en">
              {tag}
            </li>
          ))}
        </ul>
      )}
      {action.description !== undefined && (
        // A hidden element still gives the button its description.
        <span
          id={`action-${action.id}`}
          class="description"
          hidden={!showDescription}
        >
          {action.description}
        </span>
      )}
    </li>
  );
}

interface LogProps {
  readonly view: ScenarioView;
  readonly log: readonly LogEntry[];
  readonly t: Messages;
}

/**
 * The causes that come back on most turns whatever the player does: their
 * groups are compact and muted, so that the action and the events stand
 * out. Presentation only: the engine's order of the groups is kept.
 */
const ROUTINE: readonly CauseKind[] = ["per_step", "passive", "status"];

interface GroupProps {
  readonly view: ScenarioView;
  readonly group: ChangeGroup;
  /** Whether an event group shows its texts (the end screen may hold them). */
  readonly eventTexts: boolean;
  /** Whether the group shows its picture. */
  readonly pictures: boolean;
}

function Group({ view, group, eventTexts, pictures }: GroupProps) {
  const routine = ROUTINE.includes(group.kind) ? " cause-routine" : "";
  // The end screen that holds the texts of an event holds its picture too.
  const told = group.kind !== "event" || eventTexts;
  return (
    <section class={`cause cause-${group.kind}${routine}`}>
      {pictures && (
        // Beside the title, so that a purchase does not push the actions
        // off the screen: the item is among the owned ones too.
        <ScenarioImage view={view} image={group.itemImage} kind="acquired" />
      )}
      <h4>
        {group.title}
        {group.name !== undefined && (
          <>
            : <span lang={view.locale}>{group.name}</span>
          </>
        )}
      </h4>
      {group.note !== undefined && <p class="note">{group.note}</p>}
      {pictures && told && (
        <ScenarioImage view={view} image={group.image} kind="scene" />
      )}
      {told &&
        group.texts.map((text, index) => (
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

interface EntryProps {
  readonly view: ScenarioView;
  readonly entry: LogEntry;
  readonly t: Messages;
  /** Whether event groups show their texts; by default they do. */
  readonly eventTexts?: boolean;
  /** Whether the groups show their pictures; by default they do not. */
  readonly pictures?: boolean;
}

function Entry({
  view,
  entry,
  t,
  eventTexts = true,
  pictures = false,
}: EntryProps) {
  return (
    <>
      {entry.milestones.length > 0 && (
        // First in the entry, so that the live region reads it first.
        <div class="milestone">
          {/* The mark is drawn by the style sheet. */}
          <span class="emblem" aria-hidden="true" />
          <div>
            <p class="milestone-title">{t.milestone}</p>
            {entry.milestones.map((label, index) => (
              <p key={index} class="milestone-label" lang={view.locale}>
                {label}
              </p>
            ))}
          </div>
        </div>
      )}
      {entry.groups.map((group, index) => (
        <Group
          key={index}
          view={view}
          group={group}
          eventTexts={eventTexts}
          pictures={pictures}
        />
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

interface LatestProps extends LogProps {
  readonly latestRef: RefObject<HTMLDivElement>;
  /**
   * Whether event groups show their texts: not once the game has ended,
   * because the end screen above tells them.
   */
  readonly eventTexts: boolean;
}

/** The latest step, the "this turn" panel above the actions. */
function Latest({ view, log, t, latestRef, eventTexts }: LatestProps) {
  const latest = log[0];
  return (
    // Always rendered: screen readers announce changes to a live region
    // that already exists, not one inserted with its content.
    <div ref={latestRef} class={latest && "latest"} aria-live="polite">
      {latest && (
        <>
          <h3>{t.stepHeading(latest.step)}</h3>
          <Entry
            view={view}
            entry={latest}
            t={t}
            eventTexts={eventTexts}
            pictures
          />
        </>
      )}
    </div>
  );
}

/** The steps before the latest one, collapsed. */
function History({ view, log, t }: LogProps) {
  const earlier = log.slice(1);
  if (earlier.length === 0) {
    return null;
  }
  return (
    <details class="history">
      <summary>{t.earlierSteps(earlier.length)}</summary>
      <ol class="log">
        {earlier.map((entry) => (
          <li key={entry.step} value={entry.step}>
            <Entry view={view} entry={entry} t={t} />
          </li>
        ))}
      </ol>
    </details>
  );
}
