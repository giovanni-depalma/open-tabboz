/**
 * Turns what the engine reports into player-facing text.
 *
 * Formatting only: every value shown here (blockers, deltas, values before
 * and after, texts, endings) comes from the engine. Nothing is computed,
 * summed, or decided in the UI (AGENTS.md §4, *TypeScript*). The
 * interface words come from the {@link Messages} table passed in.
 */
import type {
  Blocker,
  ImageView,
  ItemView,
  ScenarioView,
  StatChange,
  Status,
  StepResult,
} from "./engine";
import type { Messages } from "./i18n";
import type { BlockedAction } from "./menu";

type Op = Extract<Blocker, { kind: "requirement" }>["op"];
type Subject = Extract<Blocker, { kind: "requirement" }>["subject"];
type Source = StatChange["source"];

const OPS: Readonly<Record<Op, string>> = {
  "<": "<",
  "<=": "≤",
  "==": "=",
  "!=": "≠",
  ">=": "≥",
  ">": ">",
};

/** Whether a change raised or lowered its stat. */
export type Direction = "up" | "down" | "none";

/** One change to a listed stat (see `isListed`), as the log shows it. */
export interface ChangeLine {
  /**
   * For example `Cash 50 → 40 (−10)`, or `Day Monday → Tuesday` between two
   * values the scenario names.
   */
  readonly text: string;
  /** The sign of the delta the engine reported. */
  readonly direction: Direction;
}

/** What caused the changes of a group. */
export type CauseKind =
  "action" | "per_step" | "price" | "passive" | "status" | "event";

/** The changes of one step that share a cause, with the cause explained. */
export interface ChangeGroup {
  /** The kind of cause. */
  readonly kind: CauseKind;
  /** The interface part of the heading, such as `Your action`. */
  readonly title: string;
  /** The scenario label in the heading (in the scenario's locale), if any. */
  readonly name: string | undefined;
  /** An interface line that explains the cause, if any. */
  readonly note: string | undefined;
  /** The index of the event, for an event group; `undefined` otherwise. */
  readonly event: number | undefined;
  /**
   * The picture of the action or event: the one of its chosen outcome, else
   * its own; `undefined` when the scenario gives none, and for other causes.
   */
  readonly image: ImageView | undefined;
  /**
   * The picture of the item the action acquired, when the group has no
   * `image` (see `itemPicture`).
   */
  readonly itemImage: ImageView | undefined;
  /** Scenario texts (outcome, event), in the order they happened. */
  readonly texts: readonly string[];
  /** The changes to listed stats, in the engine's order. */
  readonly changes: readonly ChangeLine[];
}

/** What the log shows for one step. */
export interface LogEntry {
  /** The number of the step (1 for the first action). */
  readonly step: number;
  /** The label of the action taken. */
  readonly action: string;
  /** The changes grouped by cause, in the engine's order. */
  readonly groups: readonly ChangeGroup[];
  /**
   * The statuses applied, cleared, or expired on the step, except the
   * headline statuses applied, which are its milestones.
   */
  readonly statuses: readonly string[];
  /**
   * The labels of the headline statuses applied on the step, such as a new
   * rank: the step is a milestone when there is one.
   */
  readonly milestones: readonly string[];
}

/** An active, observable status, as the stat panel lists it. */
export interface ActiveStatus {
  /** The status id. */
  readonly id: string;
  /** The player-facing label. */
  readonly label: string;
  /** The player-facing description, if the scenario gives one. */
  readonly description: string | undefined;
  /** The remaining steps of a timed status; `undefined` when permanent. */
  readonly remaining: number | undefined;
  /** The picture of the status, if the scenario gives one. */
  readonly image: ImageView | undefined;
}

/**
 * Lists the statuses the player can see as active, apart from the headline
 * ones (see `headlineStatuses`).
 *
 * A lookup only: a status is active when the engine reports a value above
 * zero, and the value of a timed status is its remaining steps (see
 * *Status values* in `docs/scenario-format.md`).
 *
 * @param view - The scenario view.
 * @param values - The status values of the game state, if any.
 * @returns The active, observable, non-headline statuses, in declaration
 *   order.
 */
export function activeStatuses(
  view: ScenarioView,
  values: readonly number[] | undefined,
): readonly ActiveStatus[] {
  return shownStatuses(view, values, false);
}

/**
 * Lists the active headline statuses, which the scenario asks to show apart
 * from the others, such as the player's rank.
 *
 * @param view - The scenario view.
 * @param values - The status values of the game state, if any.
 * @returns The active headline statuses, in declaration order.
 */
export function headlineStatuses(
  view: ScenarioView,
  values: readonly number[] | undefined,
): readonly ActiveStatus[] {
  return shownStatuses(view, values, true);
}

function shownStatuses(
  view: ScenarioView,
  values: readonly number[] | undefined,
  headline: boolean,
): readonly ActiveStatus[] {
  return (view.statuses ?? []).flatMap((status, index) => {
    const value = values?.[index] ?? 0;
    return status.observable && status.headline === headline && value > 0
      ? [
          {
            id: status.id,
            label: status.label,
            description: status.description,
            remaining: status.duration === undefined ? undefined : value,
            image: status.image,
          },
        ]
      : [];
  });
}

function labelOf(
  list: readonly { readonly label: string }[] | undefined,
  index: number,
): string {
  return list?.[index]?.label ?? `#${index.toString()}`;
}

/** A stat of the scenario view. */
type StatView = ScenarioView["stats"][number];

/**
 * Tells whether the stat list and the changes of each step show a stat.
 *
 * An unlisted stat (`listed: false`) is observable, but a front end leaves
 * it out of the stat list and of the per-step changes: blockers still name
 * it (`docs/scenario-format.md`, *Stats*). A hidden stat is never listed.
 *
 * @param stat - The stat, from the scenario view.
 * @returns Whether the stat is observable and listed.
 */
export function isListed(stat: StatView): boolean {
  return stat.observable && stat.listed;
}

/**
 * Looks up the scenario's name for a stat value.
 *
 * @param stat - The stat, from the scenario view.
 * @param value - A value of the stat, as the engine reported it.
 * @returns The label of the value in the stat's value labels, or
 *   `undefined` when the scenario does not name it.
 */
export function valueLabel(stat: StatView, value: number): string | undefined {
  return stat.value_labels?.find((entry) => entry.value === value)?.label;
}

/**
 * Shows a stat value the way the scenario names it.
 *
 * A lookup only: the name comes from the stat's value labels in the view,
 * and a value without one is shown as its number.
 *
 * @param stat - The stat, from the scenario view.
 * @param value - A value of the stat, as the engine reported it.
 * @returns The scenario's name for the value, or the number.
 */
export function valueText(stat: StatView, value: number): string {
  return valueLabel(stat, value) ?? value.toString();
}

/**
 * Whether the scenario names both values of a change.
 *
 * Between two named values the delta is a number of the scenario's
 * encoding (a weekday wrapping around to 0), not something the player
 * reads in the names, so it is left out of the text.
 */
function bothNamed(stat: StatView, before: number, after: number): boolean {
  return (
    valueLabel(stat, before) !== undefined &&
    valueLabel(stat, after) !== undefined
  );
}

/** The subject of a requirement, or `null` when the scenario hides it. */
function subject(
  value: Subject,
  view: ScenarioView,
  t: Messages,
): string | null {
  if ("stat" in value) {
    const stat = view.stats[value.stat];
    return stat?.observable === true ? stat.label : null;
  }
  if ("item" in value) {
    const item = view.items[value.item];
    return item?.observable === true ? t.itemOwned(item.label) : null;
  }
  const status = view.statuses?.[value.status];
  return status?.observable === true ? status.label : null;
}

interface Cause {
  readonly kind: CauseKind;
  /** The index of the item, status, or event, or -1. */
  readonly index: number;
}

function cause(value: Source): Cause {
  switch (value.kind) {
    case "action":
    case "action_outcome":
      return { kind: "action", index: -1 };
    case "per_step":
      return { kind: "per_step", index: -1 };
    case "price":
      return { kind: "price", index: value.item };
    case "passive":
      return { kind: "passive", index: value.item };
    case "status_passive":
      return { kind: "status", index: value.status };
    case "event":
    case "event_outcome":
      return { kind: "event", index: value.event };
  }
}

/**
 * Tells the sign of a delta.
 *
 * @param delta - A delta as the engine reports it (a decimal string).
 * @returns `up`, `down`, or `none` for a zero delta.
 */
export function direction(delta: string): Direction {
  if (delta.startsWith("-")) {
    return "down";
  }
  return delta === "0" ? "none" : "up";
}

/**
 * Shows a decimal delta with its sign.
 *
 * @param delta - A delta as the engine reports it (a decimal string).
 * @returns The delta with a leading `+` or `−`, or `0`.
 */
export function signed(delta: string): string {
  if (delta.startsWith("-")) {
    return `−${delta.slice(1)}`;
  }
  return delta === "0" ? delta : `+${delta}`;
}

/**
 * Tells whether a requirement on a status only asks for it to be active or
 * inactive. A status value is never negative (see *Status values* in
 * `docs/scenario-format.md`), so `== 0`, `<= 0`, and `< 1` all mean
 * inactive, and `>= 1`, `> 0`, and `!= 0` all mean active.
 *
 * @returns `inactive`, `active`, or `undefined` for any other threshold.
 */
function statusPresence(
  op: Op,
  value: number,
): "inactive" | "active" | undefined {
  if (
    ((op === "==" || op === "<=") && value === 0) ||
    (op === "<" && value === 1)
  ) {
    return "inactive";
  }
  if (
    ((op === ">" || op === "!=") && value === 0) ||
    (op === ">=" && value === 1)
  ) {
    return "active";
  }
  return undefined;
}

/**
 * Explains one reason an action is not available.
 *
 * Like the log, it never names a stat, item, or status that the scenario
 * keeps hidden, nor shows a threshold on it: it says that a hidden
 * condition holds the action back instead.
 *
 * A threshold on a stat is shown by its value label when the scenario
 * gives one, whatever the operator: the scenario names values of ordered
 * scales (days, grades), so `Rank ≥ Local voice` reads as it should.
 *
 * A requirement that a status be inactive or active reads `Not while:
 * Tired` or `Only while: Tired`, without the comparison.
 *
 * @param blocker - A blocker reported by `blockers()`.
 * @param view - The scenario view, for the labels.
 * @param t - The interface text.
 * @returns A short sentence.
 */
export function describeBlocker(
  blocker: Blocker,
  view: ScenarioView,
  t: Messages,
): string {
  switch (blocker.kind) {
    case "requirement": {
      const name = subject(blocker.subject, view, t);
      if (name === null) {
        return t.hiddenCondition;
      }
      if ("status" in blocker.subject) {
        switch (statusPresence(blocker.op, blocker.value)) {
          case "inactive":
            return t.notWhile(name);
          case "active":
            return t.onlyWhile(name);
          case undefined:
            break;
        }
      }
      const stat =
        "stat" in blocker.subject
          ? view.stats[blocker.subject.stat]
          : undefined;
      const value =
        stat === undefined
          ? blocker.value.toString()
          : valueText(stat, blocker.value);
      return t.needs(name, OPS[blocker.op], value);
    }
    case "max_owned":
      return t.maxOwned(labelOf(view.items, blocker.item));
    case "price":
      if (view.stats[blocker.stat]?.observable !== true) {
        return t.tooExpensive(labelOf(view.items, blocker.item));
      }
      return t.price(
        labelOf(view.items, blocker.item),
        blocker.price.toString(),
        labelOf(view.stats, blocker.stat),
      );
    case "not_in_feed":
      return t.notInFeed(labelOf(view.cards, blocker.card));
  }
}

/**
 * Explains why some actions are not available, each reason once.
 *
 * The reasons are those of {@link describeBlocker}, deduplicated by their
 * text, in the order they first appear.
 *
 * @param blocked - Unavailable actions, with the blockers the engine
 *   reported, such as the blocked reactions of a post.
 * @param view - The scenario view, for the labels.
 * @param t - The interface text.
 * @returns The distinct reasons.
 */
export function blockedReasons(
  blocked: readonly BlockedAction[],
  view: ScenarioView,
  t: Messages,
): readonly string[] {
  const reasons: string[] = [];
  for (const { blockers } of blocked) {
    for (const blocker of blockers) {
      const reason = describeBlocker(blocker, view, t);
      if (!reasons.includes(reason)) {
        reasons.push(reason);
      }
    }
  }
  return reasons;
}

/**
 * Describes one stat change, without its cause (the group gives it).
 *
 * The delta is left out between two values the scenario names (`Day Monday
 * → Tuesday`), but the direction still follows the delta the engine
 * reported.
 *
 * @param change - A change reported by `step()`.
 * @param view - The scenario view, for the labels and whether the stat is
 *   listed.
 * @returns A line such as `Cash 50 → 40 (−10)`, or `Day Monday → Tuesday`
 *   between two values the scenario names, with its direction; `null` for
 *   a stat the scenario keeps hidden or unlisted.
 */
export function describeChange(
  change: StatChange,
  view: ScenarioView,
): ChangeLine | null {
  const stat = view.stats[change.stat];
  if (stat === undefined || !isListed(stat)) {
    return null;
  }
  const values = `${valueText(stat, change.before)} → ${valueText(stat, change.after)}`;
  const delta = bothNamed(stat, change.before, change.after)
    ? ""
    : ` (${signed(change.delta)})`;
  return {
    text: `${stat.label} ${values}${delta}`,
    direction: direction(change.delta),
  };
}

function heading(
  { kind, index }: Cause,
  action: number,
  view: ScenarioView,
  t: Messages,
): Pick<ChangeGroup, "title" | "name" | "note"> {
  switch (kind) {
    case "action":
      return {
        title: t.causeAction,
        name: labelOf(view.actions, action),
        note: undefined,
      };
    case "per_step":
      return {
        title: t.causePerStep,
        name: undefined,
        note: t.causePerStepNote,
      };
    case "price":
      return {
        title: t.causePrice,
        name: labelOf(view.items, index),
        note: undefined,
      };
    case "passive":
      return {
        title: t.causePassive,
        name: labelOf(view.items, index),
        note: undefined,
      };
    case "status":
      return {
        title: t.causeStatus,
        name: labelOf(view.statuses, index),
        note: undefined,
      };
    case "event":
      return {
        title: t.causeEvent,
        name: labelOf(view.events, index),
        note: undefined,
      };
  }
}

function statusLines(
  ids: readonly string[] | undefined,
  line: (status: string) => string,
  view: ScenarioView,
): string[] {
  return (ids ?? []).flatMap((id) => {
    const status = view.statuses?.find((candidate) => candidate.id === id);
    return status?.observable === true ? [line(status.label)] : [];
  });
}

/**
 * Splits the statuses a step applied into milestones (headline statuses
 * that were not active before the step) and the others.
 */
function milestoneSplit(
  applied: readonly string[] | undefined,
  view: ScenarioView,
  before: readonly number[] | undefined,
): { milestones: string[]; others: string[] } {
  const milestones: string[] = [];
  const others: string[] = [];
  for (const id of applied ?? []) {
    const index = view.statuses?.findIndex((status) => status.id === id) ?? -1;
    const headline = view.statuses?.[index]?.headline === true;
    const wasActive = (before?.[index] ?? 0) > 0;
    (headline && !wasActive ? milestones : others).push(id);
  }
  return { milestones, others };
}

/**
 * The picture that shows an item on its own, beside its name.
 *
 * An image that names a layer is a transparent overlay already drawn on the
 * portrait, so it is not shown again; an item that is not observable is not
 * told to the player, so neither is its picture.
 *
 * @param item - The item; `undefined` gives no picture.
 * @returns The image to show, if any.
 */
export function itemPicture(item: ItemView | undefined): ImageView | undefined {
  return item?.observable === true && item.image?.layer === undefined
    ? item.image
    : undefined;
}

/**
 * Builds the log entry of one step.
 *
 * The changes are grouped by cause in the engine's order: a new group
 * starts whenever the cause changes. The action group is always shown, with
 * the outcome text; every fired event has a group with its texts, even when
 * it changes no listed stat. Other groups are shown only when they hold a
 * change to a listed stat (see `isListed`). Deltas are never summed.
 *
 * The placement follows the normative step order of
 * `docs/scenario-format.md` (*Step order*): a price (step 3) is the only
 * source before the action (step 4), and events (step 7) are the last
 * sources, so fired events without changes are placed at the end.
 *
 * @param step - The number of the step.
 * @param action - The index of the action taken.
 * @param result - What `step()` reported.
 * A headline status the step applies is a milestone only when it was not
 * active before: the engine also lists refreshes in `applied`, and those
 * get a status line like any other status.
 *
 * @param step - The number of the step.
 * @param action - The index of the action taken.
 * @param result - What `step()` reported.
 * @param view - The scenario view.
 * @param t - The interface text.
 * @param before - The status values of the state before the step; without
 *   them, every headline status applied is a milestone.
 * @returns The groups, statuses, and milestones to show.
 */
export function describeStep(
  step: number,
  action: number,
  result: StepResult,
  view: ScenarioView,
  t: Messages,
  before?: readonly number[],
): LogEntry {
  interface Draft {
    readonly cause: Cause;
    readonly image: ImageView | undefined;
    readonly texts: string[];
    readonly changes: ChangeLine[];
  }
  const drafts: Draft[] = [];
  const open = (
    next: Cause,
    texts: string[] = [],
    image?: ImageView,
  ): Draft => {
    const draft = { cause: next, image, texts, changes: [] };
    drafts.push(draft);
    return draft;
  };
  const same = (left: Cause, right: Cause) =>
    left.kind === right.kind && left.index === right.index;

  const taken = view.actions[action];
  const actionOutcome =
    result.action_outcome === undefined
      ? undefined
      : taken?.outcomes?.[result.action_outcome];
  const actionDraft: Draft = {
    cause: { kind: "action", index: -1 },
    image: actionOutcome?.image ?? taken?.image,
    texts: actionOutcome?.text === undefined ? [] : [actionOutcome.text],
    changes: [],
  };
  const acquired =
    result.acquired === undefined ? undefined : view.items[result.acquired];
  let actionPlaced = false;
  const placeAction = () => {
    if (!actionPlaced) {
      drafts.push(actionDraft);
      actionPlaced = true;
    }
  };
  const fired = result.events.map((event, position) => {
    const texts = event.text === undefined ? [] : [event.text];
    const declared = view.events[event.index];
    const chosen = result.event_outcomes?.[position];
    const outcome =
      chosen === undefined ? undefined : declared?.outcomes?.[chosen];
    if (outcome?.text !== undefined) {
      texts.push(outcome.text);
    }
    const image = outcome?.image ?? declared?.image;
    return { index: event.index, texts, image, placed: false };
  });
  // Places the fired events up to the given one, in the order they fired.
  const placeEvent = (index: number): Draft | undefined => {
    const position = fired.findIndex((event) => event.index === index);
    let placed: Draft | undefined;
    for (const event of fired.slice(0, position + 1)) {
      if (!event.placed) {
        event.placed = true;
        placed = open(
          { kind: "event", index: event.index },
          event.texts,
          event.image,
        );
      }
    }
    return placed;
  };

  let current: Draft | undefined;
  for (const change of result.changes) {
    const next = cause(change.source);
    if (current === undefined || !same(current.cause, next)) {
      if (next.kind !== "price") {
        // Only a price comes before the action (step 3 of the step order).
        placeAction();
      }
      if (next.kind === "action") {
        current = actionDraft;
      } else if (next.kind === "event") {
        current = placeEvent(next.index) ?? open(next);
      } else {
        current = open(next);
      }
    }
    const line = describeChange(change, view);
    if (line !== null) {
      current.changes.push(line);
    }
  }
  placeAction();
  const last = fired.at(-1);
  if (last !== undefined) {
    placeEvent(last.index);
  }

  const reached = milestoneSplit(result.applied, view, before);
  return {
    step,
    action: labelOf(view.actions, action),
    groups: drafts.flatMap(({ cause: which, image, texts, changes }) =>
      which.kind === "action" || which.kind === "event" || changes.length > 0
        ? [
            {
              kind: which.kind,
              ...heading(which, action, view, t),
              event: which.kind === "event" ? which.index : undefined,
              image,
              itemImage:
                which.kind === "action" && image === undefined
                  ? itemPicture(acquired)
                  : undefined,
              texts,
              changes,
            },
          ]
        : [],
    ),
    statuses: [
      ...statusLines(reached.others, t.statusApplied, view),
      ...statusLines(result.cleared, t.statusCleared, view),
      ...statusLines(result.expired, t.statusExpired, view),
    ],
    milestones: statusLines(reached.milestones, (label) => label, view),
  };
}

/**
 * Finds what the log showed the latest time an event fired.
 *
 * @param log - The log entries, newest first.
 * @param event - The index of the event.
 * @returns The scenario texts of the event's group on the latest step where
 *   it fired (possibly none), or `undefined` when it did not fire in the
 *   log, for example before a resumed game's first new step.
 */
export function latestFiring(
  log: readonly LogEntry[],
  event: number,
): readonly string[] | undefined {
  for (const entry of log) {
    const group = entry.groups.find(
      (candidate) => candidate.kind === "event" && candidate.event === event,
    );
    if (group !== undefined) {
      return group.texts;
    }
  }
  return undefined;
}

/**
 * Finds the events of the step that ended the game, which tell why it ended:
 * scenarios write their endings as events.
 *
 * @param final - The log entry of the final step, if the log has it.
 * @returns The event groups of the step, in the engine's order; none without
 *   the entry.
 */
export function endingEvents(
  final: LogEntry | undefined,
): readonly ChangeGroup[] {
  return final?.groups.filter((group) => group.kind === "event") ?? [];
}

/**
 * Describes how the game ended.
 *
 * @param status - The status of the game state.
 * @param t - The interface text.
 * @returns The ending text, or `null` while the game is running.
 */
export function describeEnding(status: Status, t: Messages): string | null {
  switch (status) {
    case "running":
      return null;
    case "victory":
      return t.victory;
    case "failure":
      return t.failure;
    case "truncated":
      return t.truncated;
  }
}

/**
 * Gives the comment shown under an ending.
 *
 * @param status - The status reported by the engine.
 * @param t - The interface text.
 * @returns The comment, or `null` while the game is running.
 */
export function endingQuip(status: Status, t: Messages): string | null {
  switch (status) {
    case "running":
      return null;
    case "victory":
      return t.victoryQuip;
    case "failure":
      return t.failureQuip;
    case "truncated":
      return t.truncatedQuip;
  }
}

/** Which third of its range a stat value is in, for the color of its bar. */
export type StatLevel = "low" | "mid" | "high";

/**
 * Tells which third of its range a stat value sits in.
 *
 * A presentation band, like the fill of the bar: it says where the value
 * the engine reported sits between the bounds the scenario declares, not
 * whether that is good or bad (the scenario does not say).
 *
 * @param value - The stat value, as the engine reported it.
 * @param min - The smallest value of the stat.
 * @param max - The largest value of the stat.
 * @returns `low` in the bottom third, `mid` in the middle one, `high` in the
 *   top one; `high` for a stat whose range holds a single value.
 */
export function statLevel(value: number, min: number, max: number): StatLevel {
  const span = max - min;
  const position = 3 * (value - min);
  if (position < span) {
    return "low";
  }
  return position < 2 * span ? "mid" : "high";
}

/** One delta of a stat, as the feedback on its bar shows it. */
export interface DeltaBadge {
  /**
   * The delta with its sign, for example `−4`; `undefined` for a change
   * between two values the scenario names, whose delta is a number of the
   * scenario's encoding rather than something the player reads (the log
   * leaves it out too). The badge is still there, with its direction.
   */
  readonly text: string | undefined;
  /** The sign of the delta the engine reported. */
  readonly direction: Direction;
}

/**
 * Lists the deltas of one step for each listed stat (see `isListed`).
 *
 * Every nonzero delta the engine reported is kept on its own, signed, in the
 * engine's order: the deltas are never summed. A delta between two values
 * the scenario names has no text, like in the log.
 *
 * @param result - What `step()` reported.
 * @param view - The scenario view, for whether each stat is listed.
 * @returns One list per stat of the view, in declaration order; empty for a
 *   hidden or unlisted stat, or one the step did not change.
 */
export function deltasByStat(
  result: StepResult,
  view: ScenarioView,
): DeltaBadge[][] {
  const deltas = view.stats.map((): DeltaBadge[] => []);
  for (const { stat, delta, before, after } of result.changes) {
    const declared = view.stats[stat];
    if (declared !== undefined && isListed(declared) && delta !== "0") {
      deltas[stat]?.push({
        text: bothNamed(declared, before, after) ? undefined : signed(delta),
        direction: direction(delta),
      });
    }
  }
  return deltas;
}
