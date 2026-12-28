/**
 * The interface text of the web game in every supported language.
 *
 * Player-facing scenario strings (labels, descriptions, texts) come from the
 * scenario view in the scenario's own locale; this table holds only the
 * chrome around them. Every language implements {@link Messages}, so a
 * missing or extra key fails the typecheck.
 */

/** The languages the interface is written in. */
export const LANGUAGES = ["it", "en"] as const;

/** A language the interface is written in. */
export type Language = (typeof LANGUAGES)[number];

/** The language used when the scenario's locale has no table. */
export const DEFAULT_LANGUAGE: Language = "en";

/** Every interface string, as text or as a function of its values. */
export interface Messages {
  // Page and picker.
  /** The tongue-in-cheek line under the title. */
  readonly tagline: string;
  /** Shown while the engine loads. */
  readonly loading: string;
  /** The engine failed to load, with the reason. */
  readonly engineFailed: (reason: string) => string;
  /** A bundled scenario file was rejected, with the reason. */
  readonly scenarioRejected: (file: string, reason: string) => string;
  /** The legend of the scenario cards. */
  readonly scenario: string;
  /** The mark on the card of a scenario with a saved game. */
  readonly savedGame: string;
  /** The disclosure with the seed field. */
  readonly advanced: string;
  /** The disclosure that holds the picker while a game is on screen. */
  readonly changeGame: string;
  /** The label of the seed field. */
  readonly seed: string;
  /** The button that draws a random seed. */
  readonly randomSeed: string;
  /** The button that starts a game. */
  readonly newGame: string;
  /** The button that resumes the game saved for the selected scenario. */
  readonly resume: string;
  /** The saved game was rejected and deleted, with the reason. */
  readonly savedDropped: (reason: string) => string;
  /** No scenario is selected. */
  readonly chooseScenario: string;
  /** The seed text is not a valid seed. */
  readonly badSeed: (max: string) => string;
  /** The license notice in the footer. */
  readonly license: string;
  /** The text of the link to the source code (AGPL-3.0 §13). */
  readonly sourceCode: string;

  // Game screen.
  /** The seed and the progress of the game. */
  readonly progress: (seed: string, step: number, maxSteps: number) => string;
  /** How many steps the game lasted, once it has ended. */
  readonly ended: (steps: number) => string;
  /** The button that saves the game record as a file. */
  readonly downloadRecord: string;
  /** The disclosure with the scenario description and the record download. */
  readonly gameInfo: string;
  /** The heading of the stat panel. */
  readonly stats: string;
  /** The turn in the phone stat bar, short: `T6/270`. */
  readonly turnShort: (step: number, maxSteps: number) => string;
  /** The turn in the phone stat bar, read out in full. */
  readonly turnLong: (step: number, maxSteps: number) => string;
  /** The name of the list of stats the latest step changed. */
  readonly changedStats: string;
  /** The button that shows the whole stat panel on a phone. */
  readonly allStats: string;
  /** The prefix of the list of owned items. */
  readonly owned: string;
  /** The prefix of the list of active statuses. */
  readonly activeStatuses: string;
  /** The heading of the headline statuses, such as the player's rank. */
  readonly headline: string;
  /** The remaining turns of an active timed status. */
  readonly statusRemaining: (steps: number) => string;
  /** The line above an open encounter, which waits for an answer. */
  readonly encounter: string;
  /** How many answers to an encounter are not available, before the reasons. */
  readonly blockedAnswers: (count: number) => string;
  /** The heading of the feed. */
  readonly feed: string;
  /** The heading of the actions. */
  readonly actions: string;
  /** The switch that shows the action descriptions under the buttons. */
  readonly showDescriptions: string;
  /** The name of the list of tags of an action. */
  readonly actionTags: string;
  /** The summary of the unavailable actions. */
  readonly unavailable: (count: number) => string;
  /** How many reactions to a post are not available, before the reasons. */
  readonly blockedReactions: (count: number) => string;
  /** Says that the reactions to posts not in the feed are not listed. */
  readonly hiddenReactions: string;
  /** The heading of the latest log entry. */
  readonly stepHeading: (step: number) => string;
  /** The summary of the earlier log entries. */
  readonly earlierSteps: (count: number) => string;

  // Endings.
  /** The game ended in victory. */
  readonly victory: string;
  /** The game ended in failure. */
  readonly failure: string;
  /** The game reached its last step. */
  readonly truncated: string;
  /** The comment under a victory. */
  readonly victoryQuip: string;
  /** The comment under a failure. */
  readonly failureQuip: string;
  /** The comment under a game that reached its last step. */
  readonly truncatedQuip: string;

  // Blockers.
  /** A requirement on a stat, item, or status the scenario hides. */
  readonly hiddenCondition: string;
  /** A requirement, with its subject, comparison, and value. */
  readonly needs: (subject: string, op: string, value: string) => string;
  /** A requirement that a status be inactive. */
  readonly notWhile: (status: string) => string;
  /** A requirement that a status be active. */
  readonly onlyWhile: (status: string) => string;
  /** The subject of a requirement on how many of an item are owned. */
  readonly itemOwned: (item: string) => string;
  /** An item is owned the maximum number of times. */
  readonly maxOwned: (item: string) => string;
  /** An item costs a hidden stat the player lacks. */
  readonly tooExpensive: (item: string) => string;
  /** An item costs more of a stat than the player has. */
  readonly price: (item: string, price: string, stat: string) => string;
  /** A card is not in the feed. */
  readonly notInFeed: (card: string) => string;

  // Log.
  /** The heading of the changes caused by the action. */
  readonly causeAction: string;
  /** The heading of the changes made on every step. */
  readonly causePerStep: string;
  /** Explains the changes made on every step. */
  readonly causePerStepNote: string;
  /** The heading of the price of an item. */
  readonly causePrice: string;
  /** The heading of the passive effects of an item. */
  readonly causePassive: string;
  /** The heading of the passive effects of a status. */
  readonly causeStatus: string;
  /** The heading of an event. */
  readonly causeEvent: string;
  /** A status was applied. */
  readonly statusApplied: (status: string) => string;
  /** The heading of a milestone: a headline status applied on the step. */
  readonly milestone: string;
  /** A status was cleared. */
  readonly statusCleared: (status: string) => string;
  /** A status expired. */
  readonly statusExpired: (status: string) => string;
}

const en: Messages = {
  tagline: "The life simulator nobody asked for.",
  loading: "Warming up the engine…",
  engineFailed: (reason) => `The engine failed to load: ${reason}`,
  scenarioRejected: (file, reason) =>
    `Scenario ${file} did not load: ${reason}`,
  scenario: "Choose a scenario",
  savedGame: "Saved game",
  advanced: "Advanced options",
  changeGame: "Start over or change scenario",
  seed: "Seed",
  randomSeed: "Let fate decide",
  newGame: "New game",
  resume: "Resume saved game",
  savedDropped: (reason) =>
    `The saved game could not be resumed and was deleted: ${reason}`,
  chooseScenario: "Choose a scenario.",
  badSeed: (max) => `The seed must be a whole number from 0 to ${max}.`,
  license:
    "open-tabboz is free software, licensed under the GNU Affero General " +
    "Public License v3.0 (AGPL-3.0-only).",
  sourceCode: "Source code",

  progress: (seed, step, maxSteps) =>
    `Seed ${seed} · step ${step.toString()} of ${maxSteps.toString()}`,
  ended: (steps) =>
    `The game ended after ${steps.toString()} ${steps === 1 ? "step" : "steps"}. ` +
    "Start a new game above.",
  downloadRecord: "Download record",
  gameInfo: "Game",
  stats: "How life is going",
  turnShort: (step, maxSteps) => `T${step.toString()}/${maxSteps.toString()}`,
  turnLong: (step, maxSteps) =>
    `Step ${step.toString()} of ${maxSteps.toString()}`,
  changedStats: "Changed in the last step",
  allStats: "All",
  owned: "In your pockets: ",
  activeStatuses: "Right now: ",
  headline: "Where you stand",
  statusRemaining: (steps) =>
    `${steps.toString()} more ${steps === 1 ? "step" : "steps"}`,
  encounter: "Your move",
  blockedAnswers: (count) =>
    count === 1
      ? "1 answer not available"
      : `${count.toString()} answers not available`,
  feed: "Meanwhile, on the feed",
  actions: "What now?",
  showDescriptions: "Show descriptions",
  actionTags: "Tags",
  unavailable: (count) => `Unavailable actions (${count.toString()})`,
  blockedReactions: (count) =>
    count === 1
      ? "1 reaction not available"
      : `${count.toString()} reactions not available`,
  hiddenReactions: "Reactions to posts that are not in the feed are hidden.",
  stepHeading: (step) => `Step ${step.toString()}`,
  earlierSteps: (count) => `Earlier steps (${count.toString()})`,

  victory: "You won!",
  failure: "Game over.",
  truncated: "Time is up.",
  victoryQuip:
    "Against all odds, you made it. Nobody saw that coming, least of all you.",
  failureQuip: "It went exactly as expected. Get up, the floor is cold.",
  truncatedQuip:
    "The calendar ran out before your ideas did. It waits for no one.",

  hiddenCondition: "A hidden condition is not met",
  needs: (subject, op, value) => `Needs ${subject} ${op} ${value}`,
  notWhile: (status) => `Not while: ${status}`,
  onlyWhile: (status) => `Only while: ${status}`,
  itemOwned: (item) => `${item} owned`,
  maxOwned: (item) => `${item} already owned the maximum number of times`,
  tooExpensive: (item) => `${item} costs more than you have`,
  price: (item, price, stat) => `${item} costs ${price} ${stat}: not enough`,
  notInFeed: (card) => `${card} is not in the feed`,

  causeAction: "Your action",
  causePerStep: "The turn passes",
  causePerStepNote: "These changes happen on every turn, whatever you do.",
  causePrice: "Price paid",
  causePassive: "Because you own",
  causeStatus: "Because of your status",
  causeEvent: "Event",
  statusApplied: (status) => `Now: ${status}`,
  milestone: "Milestone reached",
  statusCleared: (status) => `No longer: ${status}`,
  statusExpired: (status) => `Over: ${status}`,
};

const it: Messages = {
  tagline: "Il simulatore di vita che nessuno aveva chiesto.",
  loading: "Scaldo il motore…",
  engineFailed: (reason) => `Il motore non si è caricato: ${reason}`,
  scenarioRejected: (file, reason) =>
    `Lo scenario ${file} non si è caricato: ${reason}`,
  scenario: "Scegli uno scenario",
  savedGame: "Partita salvata",
  advanced: "Opzioni avanzate",
  changeGame: "Ricomincia o cambia scenario",
  seed: "Seed",
  randomSeed: "Lascia fare al caso",
  newGame: "Nuova partita",
  resume: "Riprendi la partita salvata",
  savedDropped: (reason) =>
    `Non è stato possibile riprendere la partita salvata, che è stata eliminata: ${reason}`,
  chooseScenario: "Scegli uno scenario.",
  badSeed: (max) => `Il seed deve essere un numero intero da 0 a ${max}.`,
  license:
    "open-tabboz è software libero, distribuito con licenza GNU Affero " +
    "General Public License v3.0 (AGPL-3.0-only).",
  sourceCode: "Codice sorgente",

  progress: (seed, step, maxSteps) =>
    `Seed ${seed} · turno ${step.toString()} di ${maxSteps.toString()}`,
  ended: (steps) =>
    `La partita è finita dopo ${steps.toString()} ${steps === 1 ? "turno" : "turni"}. ` +
    "Inizia una nuova partita qui sopra.",
  downloadRecord: "Scarica la registrazione",
  gameInfo: "Partita",
  stats: "Come ti va la vita",
  turnShort: (step, maxSteps) => `T${step.toString()}/${maxSteps.toString()}`,
  turnLong: (step, maxSteps) =>
    `Turno ${step.toString()} di ${maxSteps.toString()}`,
  changedStats: "Cambiate nell'ultimo turno",
  allStats: "Tutte",
  owned: "Nelle tasche: ",
  activeStatuses: "Al momento: ",
  headline: "A che punto sei",
  statusRemaining: (steps) =>
    `ancora ${steps.toString()} ${steps === 1 ? "turno" : "turni"}`,
  encounter: "Tocca a te",
  blockedAnswers: (count) =>
    count === 1
      ? "1 risposta non disponibile"
      : `${count.toString()} risposte non disponibili`,
  feed: "Intanto, sul feed",
  actions: "E adesso che si fa?",
  showDescriptions: "Mostra le descrizioni",
  actionTags: "Etichette",
  unavailable: (count) => `Azioni non disponibili (${count.toString()})`,
  blockedReactions: (count) =>
    count === 1
      ? "1 reazione non disponibile"
      : `${count.toString()} reazioni non disponibili`,
  hiddenReactions: "Le reazioni ai post che non sono nel feed sono nascoste.",
  stepHeading: (step) => `Turno ${step.toString()}`,
  earlierSteps: (count) => `Turni precedenti (${count.toString()})`,

  victory: "Hai vinto!",
  failure: "Hai perso.",
  truncated: "Tempo scaduto.",
  victoryQuip:
    "Contro ogni pronostico, ce l'hai fatta. Nessuno se l'aspettava, tu meno di tutti.",
  failureQuip:
    "È andata esattamente come doveva andare. Rialzati, che il pavimento è freddo.",
  truncatedQuip:
    "Il calendario è finito prima delle tue idee. Non aspetta nessuno.",

  hiddenCondition: "Una condizione nascosta non è soddisfatta",
  needs: (subject, op, value) => `Serve ${subject} ${op} ${value}`,
  notWhile: (status) => `Non mentre: ${status}`,
  onlyWhile: (status) => `Solo con: ${status}`,
  itemOwned: (item) => `${item} in possesso`,
  maxOwned: (item) => `${item}: ne possiedi già il numero massimo`,
  tooExpensive: (item) => `${item} costa più di quanto hai`,
  price: (item, price, stat) => `${item} costa ${price} ${stat}: non basta`,
  notInFeed: (card) => `${card} non è nel feed`,

  causeAction: "La tua azione",
  causePerStep: "Il turno passa",
  causePerStepNote:
    "Questi cambiamenti avvengono a ogni turno, qualunque cosa tu faccia.",
  causePrice: "Prezzo pagato",
  causePassive: "Perché possiedi",
  causeStatus: "Per il tuo stato",
  causeEvent: "Evento",
  statusApplied: (status) => `Ora: ${status}`,
  milestone: "Traguardo raggiunto",
  statusCleared: (status) => `Non più: ${status}`,
  statusExpired: (status) => `Fine: ${status}`,
};

const TABLES: Readonly<Record<Language, Messages>> = { it, en };

/**
 * Chooses the interface language for a scenario locale.
 *
 * Only the primary language subtag counts (`it-IT` → `it`), case-insensitively.
 *
 * @param locale - The scenario's `locale`, if any.
 * @returns The matching language, or {@link DEFAULT_LANGUAGE} when the table
 *   has none.
 */
export function chooseLanguage(locale: string | undefined): Language {
  const primary = (locale ?? "").split(/[-_]/)[0]?.toLowerCase();
  return LANGUAGES.find((lang) => lang === primary) ?? DEFAULT_LANGUAGE;
}

/**
 * Returns the interface text of a language.
 *
 * @param lang - The language.
 * @returns Its table.
 */
export function messages(lang: Language): Messages {
  return TABLES[lang];
}
