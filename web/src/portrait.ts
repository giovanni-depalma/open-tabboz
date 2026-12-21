/**
 * Composes the layered portrait of the player character.
 *
 * Presentation only: the scenario declares the layers and what is on them,
 * the state says what is owned and active, and the draw order is normative
 * (`docs/scenario-format.md`, *Portrait*). Nothing is decided here.
 */
import type { GameState, ImageView, ScenarioView } from "./engine";

/**
 * Lists the images that make up the portrait, from the bottom to the top.
 *
 * The base comes first, then each declared layer; on a layer, the images of
 * the owned items (once each, whatever the count) come before those of the
 * active statuses, each in declaration order. As in the format, whether an
 * item or status is observable makes no difference.
 *
 * @param view - The scenario view.
 * @param state - The owned counts and status values of the game state.
 * @returns The images to draw; none when the scenario has no portrait.
 */
export function portraitLayers(
  view: ScenarioView,
  state: Pick<GameState, "items" | "statuses">,
): readonly ImageView[] {
  if (view.portrait === undefined) {
    return [];
  }
  const { base, layers } = view.portrait;
  const present = [
    ...presentImages(view.items, state.items),
    ...presentImages(view.statuses, state.statuses),
  ];
  return [
    base,
    ...layers.flatMap((layer) =>
      present.filter((image) => image.layer === layer),
    ),
  ];
}

/** The images of the entities whose value in the state is above zero. */
function presentImages(
  entities: readonly { readonly image?: ImageView }[] | undefined,
  values: readonly number[] | undefined,
): ImageView[] {
  return (entities ?? []).flatMap(({ image }, index) =>
    image !== undefined && (values?.[index] ?? 0) > 0 ? [image] : [],
  );
}
