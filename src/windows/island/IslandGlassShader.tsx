import { useEffect, useRef } from "react";
import type { GlassPalette } from "../../lib/theme/glassPalette";
import { createGlassShader, startGlassShaderLoop, type GlassShader } from "./glassShader";

export function IslandGlassShader({ palette, paused, collapsed = false, strength, onFail }: {
  palette: GlassPalette;
  paused: boolean;
  collapsed?: boolean;
  strength: number;
  onFail: () => void;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const shaderRef = useRef<GlassShader | null>(null);
  const timeRef = useRef(0);
  const opacity = Math.min(1, strength / 0.7) * 0.8;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const shader = createGlassShader(canvas);
    if (!shader) {
      onFail();
      return;
    }
    shaderRef.current = shader;
    const lost = (event: Event) => {
      event.preventDefault();
      onFail();
    };
    canvas.addEventListener("webglcontextlost", lost);
    return () => {
      canvas.removeEventListener("webglcontextlost", lost);
      shader.dispose();
      shaderRef.current = null;
    };
  }, [onFail]);

  useEffect(() => {
    const shader = shaderRef.current;
    if (!shader) return;
    return startGlassShaderLoop({
      paused,
      collapsed,
      onDraw: (deltaSeconds) => {
        timeRef.current += deltaSeconds;
        shader.draw(timeRef.current, palette, opacity);
      },
    });
  }, [paused, collapsed, palette, opacity]);

  return <canvas ref={canvasRef} className="island__glass-shader" />;
}
