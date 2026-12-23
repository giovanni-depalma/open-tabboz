/**
 * The pictures of a scenario, shown as they are.
 *
 * Every scenario has its own art style (ADR-0007), so the style sheet gives
 * a picture a size and a place and nothing else: no filter, no frame.
 */
import { useState } from "preact/hooks";

import type { GameState, ImageView, ScenarioView } from "./engine";
import { resolveImage } from "./images";
import { portraitLayers } from "./portrait";

/** Where a picture is shown, which gives its box a size. */
export type PictureKind =
  | "acquired"
  | "cover"
  | "layer"
  | "headline"
  | "item"
  | "scene"
  | "thumbnail"
  | "ending";

interface ScenarioImageProps {
  /** The scenario that declares the image. */
  readonly view: ScenarioView;
  /** The image; `undefined` when the scenario gives none. */
  readonly image: ImageView | undefined;
  readonly kind: PictureKind;
}

/**
 * A picture of the scenario in a box of a fixed size, so that the layout
 * does not jump when the file arrives. Nothing is shown without an image or
 * when its file is missing.
 */
export function ScenarioImage({ view, image, kind }: ScenarioImageProps) {
  const url =
    image === undefined ? undefined : resolveImage(view.id, image.src);
  // The URL that failed, not a flag: the component may be given another one.
  const [failed, setFailed] = useState<string>();
  if (image === undefined || url === undefined || url === failed) {
    return null;
  }
  return (
    <img
      // A new element per file: a reused one would keep showing the old
      // picture, under the new text, until the new file arrives.
      key={url}
      class={`picture picture-${kind}`}
      src={url}
      alt={image.alt}
      lang={view.locale}
      onError={() => {
        setFailed(url);
      }}
    />
  );
}

interface PortraitProps {
  readonly view: ScenarioView;
  readonly state: GameState;
}

/** The player character: the layers of the portrait on top of each other. */
export function Portrait({ view, state }: PortraitProps) {
  const layers = portraitLayers(view, state);
  return layers.length === 0 ? null : (
    <div class="portrait">
      {layers.map((image, index) => (
        <ScenarioImage key={index} view={view} image={image} kind="layer" />
      ))}
    </div>
  );
}
