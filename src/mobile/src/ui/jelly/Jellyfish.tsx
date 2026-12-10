import type { JellyLook } from "./jellyLook.ts";
import type { JellyMood } from "./jellyShape.ts";
import { PixelJellyfish } from "./PixelJellyfish.tsx";
import { useJellyLook } from "./useJellyLook.ts";
import { VectorJellyfish } from "./VectorJellyfish.tsx";

type Props = { mood: JellyMood; height: number; light: boolean; still?: boolean; look?: JellyLook };

export function Jellyfish({ look, ...props }: Props) {
  const chosen = useJellyLook();
  const shown = look ?? chosen;
  return shown === "vector" ? <VectorJellyfish {...props} /> : <PixelJellyfish look={shown} {...props} />;
}
