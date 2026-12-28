/**
 * The scenario cards of the start screen: every bundled scenario is on
 * screen at once, so that nobody starts the first one without knowing that
 * the others exist.
 */
import { useState } from "preact/hooks";

import type { LoadedScenario } from "./engine";
import type { Messages } from "./i18n";
import { ScenarioImage } from "./picture";

interface ScenarioCardsProps {
  readonly scenarios: readonly LoadedScenario[];
  /** The id of the selected scenario. */
  readonly selected: string;
  readonly select: (id: string) => void;
  /** Whether a scenario, by id, has a saved game to resume. */
  readonly hasSaved: (id: string) => boolean;
  /** The interface text. */
  readonly t: Messages;
}

/**
 * A group of radio buttons with a card each: cover, name, and description.
 * The style sheet cuts the descriptions short, except on the selected card.
 * Where the cards are stacked, that one opens only once the player picks it:
 * the card selected at the start must not push the others off the screen.
 * Assistive technology always gets the whole text.
 */
export function ScenarioCards({
  scenarios,
  selected,
  select,
  hasSaved,
  t,
}: ScenarioCardsProps) {
  const [picked, setPicked] = useState(false);
  return (
    <fieldset class="scenarios">
      <legend>{t.scenario}</legend>
      {scenarios.map(({ view }) => {
        const id = `scenario-${view.id}`;
        const saved = hasSaved(view.id);
        const describedBy = [
          ...(saved ? [`${id}-saved`] : []),
          ...(view.description === undefined ? [] : [`${id}-description`]),
        ];
        return (
          <label
            key={view.id}
            class={
              picked && view.id === selected
                ? "scenario-card picked"
                : "scenario-card"
            }
          >
            <ScenarioImage view={view} image={view.image} kind="cover" />
            <span class="scenario-title">
              <input
                type="radio"
                name="scenario"
                value={view.id}
                checked={view.id === selected}
                // Not `onChange`: the first card is selected already, and
                // picking it changes nothing. The arrow keys click too.
                onClick={() => {
                  select(view.id);
                  setPicked(true);
                }}
                aria-labelledby={`${id}-name`}
                aria-describedby={
                  describedBy.length === 0 ? undefined : describedBy.join(" ")
                }
              />
              <span id={`${id}-name`} class="scenario-name" lang={view.locale}>
                {view.name}
              </span>
            </span>
            {saved && (
              <span id={`${id}-saved`} class="scenario-saved">
                {t.savedGame}
              </span>
            )}
            {view.description !== undefined && (
              <span
                id={`${id}-description`}
                class="scenario-description"
                lang={view.locale}
              >
                {view.description}
              </span>
            )}
          </label>
        );
      })}
    </fieldset>
  );
}
