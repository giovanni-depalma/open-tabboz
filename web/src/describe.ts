/**
 * Turns what the engine reports into player-facing text.
 *
 * Formatting only: every value shown here (blockers, deltas, values before
 * and after, texts, endings) comes from the engine. Nothing is computed,
 * summed, or decided in the UI (AGENTS.md §4, *TypeScript*).
 */
import type {
  Blocker,
  ScenarioView,
  StatChange,
  Status,
  StepResult,
} from "./engine";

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

/** What the log shows for one step. */
export interface LogEntry {
  /** The number of the step (1 for the first action). */
  readonly step: number;
  /** The label of the action taken. */
  readonly action: string;
  /** The outcome and event texts, in the order they happened. */
  readonly texts: readonly string[];
  /** One line per change to an observable stat, in the engine's order. */
  readonly changes: readonly string[];
  /** The statuses applied, cleared, or expired on the step. */
  readonly statuses: readonly string[];
}

function labelOf(
  list: readonly { readonly label: string }[] | undefined,
  index: number,
): string {
  return list?.[index]?.label ?? `#${index.toString()}`;
}

/** The subject of a requirement, or `null` when the scenario hides it. */
function subject(value: Subject, view: ScenarioView): string | null {
  if ("stat" in value) {
    const stat = view.stats[value.stat];
    return stat?.observable === true ? stat.label : null;
  }
  if ("item" in value) {
    const item = view.items[value.item];
    return item?.observable === true ? `${item.label} owned` : null;
  }
  const status = view.statuses?.[value.status];
  return status?.observable === true ? status.label : null;
}

function source(value: Source, view: ScenarioView): string {
  switch (value.kind) {
    case "action":
    case "action_outcome":
      return "action";
    case "per_step":
      return "every step";
    case "price":
      return `${labelOf(view.items, value.item)} price`;
    case "passive":
      return labelOf(view.items, value.item);
    case "status_passive":
      return labelOf(view.statuses, value.status);
    case "event":
    case "event_outcome":
      return labelOf(view.events, value.event);
  }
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
 * Explains one reason an action is not available.
 *
 * Like the log, it never names a stat, item, or status that the scenario
 * keeps hidden, nor shows a threshold on it: it says that a hidden
 * condition holds the action back instead.
 *
 * @param blocker - A blocker reported by `blockers()`.
 * @param view - The scenario view, for the labels.
 * @returns A short sentence.
 */
export function describeBlocker(blocker: Blocker, view: ScenarioView): string {
  switch (blocker.kind) {
    case "requirement": {
      const name = subject(blocker.subject, view);
      return name === null
        ? "A hidden condition is not met"
        : `Needs ${name} ${OPS[blocker.op]} ${blocker.value.toString()}`;
    }
    case "max_owned":
      return `${labelOf(view.items, blocker.item)} already owned the maximum number of times`;
    case "price":
      if (view.stats[blocker.stat]?.observable !== true) {
        return `${labelOf(view.items, blocker.item)} costs more than you have`;
      }
      return `${labelOf(view.items, blocker.item)} costs ${blocker.price.toString()} ${labelOf(view.stats, blocker.stat)}: not enough`;
    case "not_in_feed":
      return `${labelOf(view.cards, blocker.card)} is not in the feed`;
  }
}

/**
 * Describes one stat change.
 *
 * @param change - A change reported by `step()`.
 * @param view - The scenario view, for the labels and observability.
 * @returns A line such as `Cash 50 → 40 (−10) · action`, or `null` for a
 *   stat the scenario keeps hidden.
 */
export function describeChange(
  change: StatChange,
  view: ScenarioView,
): string | null {
  const stat = view.stats[change.stat];
  if (stat?.observable !== true) {
    return null;
  }
  return `${stat.label} ${change.before.toString()} → ${change.after.toString()} (${signed(change.delta)}) · ${source(change.source, view)}`;
}

function statusLines(
  ids: readonly string[] | undefined,
  prefix: string,
  view: ScenarioView,
): string[] {
  return (ids ?? []).flatMap((id) => {
    const status = view.statuses?.find((candidate) => candidate.id === id);
    return status?.observable === true ? [`${prefix}: ${status.label}`] : [];
  });
}

/**
 * Builds the log entry of one step.
 *
 * @param step - The number of the step.
 * @param action - The index of the action taken.
 * @param result - What `step()` reported.
 * @param view - The scenario view.
 * @returns The texts and changes to show.
 */
export function describeStep(
  step: number,
  action: number,
  result: StepResult,
  view: ScenarioView,
): LogEntry {
  const texts: string[] = [];
  const taken = view.actions[action];
  if (result.action_outcome !== undefined) {
    const text = taken?.outcomes?.[result.action_outcome]?.text;
    if (text !== undefined) {
      texts.push(text);
    }
  }
  result.events.forEach((fired, position) => {
    const event = view.events[fired.index];
    texts.push(
      fired.text === undefined
        ? labelOf(view.events, fired.index)
        : `${labelOf(view.events, fired.index)}: ${fired.text}`,
    );
    const outcome = result.event_outcomes?.[position];
    if (outcome !== undefined) {
      const text = event?.outcomes?.[outcome]?.text;
      if (text !== undefined) {
        texts.push(text);
      }
    }
  });
  return {
    step,
    action: labelOf(view.actions, action),
    texts,
    changes: result.changes.flatMap((change) => {
      const line = describeChange(change, view);
      return line === null ? [] : [line];
    }),
    statuses: [
      ...statusLines(result.applied, "Now", view),
      ...statusLines(result.cleared, "No longer", view),
      ...statusLines(result.expired, "Over", view),
    ],
  };
}

/**
 * Describes how the game ended.
 *
 * @param status - The status of the game state.
 * @returns The ending text, or `null` while the game is running.
 */
export function describeEnding(status: Status): string | null {
  switch (status) {
    case "running":
      return null;
    case "victory":
      return "You won!";
    case "failure":
      return "Game over.";
    case "truncated":
      return "Time is up.";
  }
}
