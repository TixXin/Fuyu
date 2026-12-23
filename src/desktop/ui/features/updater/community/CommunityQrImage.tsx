import { useEffect, useRef } from "react";
import { COMMUNITY_SWITCH_MS } from "./communityGroups.ts";

export function CommunityQrImage({
  src,
  alt,
  size,
  draggable,
  onError,
  onSlow,
}: {
  src: string;
  alt: string;
  size: number;
  draggable?: boolean;
  onError: () => void;
  onSlow: () => void;
}) {
  const image = useRef<HTMLImageElement>(null);
  const slow = useRef(onSlow);
  useEffect(() => {
    slow.current = onSlow;
  }, [onSlow]);

  useEffect(() => {
    if (!src.startsWith("https:")) return;
    const timer = setTimeout(() => {
      if (image.current && !image.current.complete) slow.current();
    }, COMMUNITY_SWITCH_MS);
    return () => clearTimeout(timer);
  }, [src]);

  return <img ref={image} src={src} alt={alt} width={size} height={size} draggable={draggable} onError={onError} />;
}
