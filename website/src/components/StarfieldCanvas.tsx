import { useEffect, useRef } from "react";

interface StarfieldCanvasProps {
  ecoMotion: boolean;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  depth: number;
  hue: string;
  phase: number;
}

const PALETTE = ["#00C2FF", "#6FD0FF", "#2D5BFF", "#00FFC8", "#7A3DFF"];

export function StarfieldCanvas({ ecoMotion }: StarfieldCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = window.innerWidth;
    let height = window.innerHeight;
    let dpr = Math.min(window.devicePixelRatio || 1, 2);
    let rafId = 0;

    const pointer = { x: width * 0.5, y: height * 0.3, active: false };
    const particles: Particle[] = [];

    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    const seedParticles = () => {
      particles.length = 0;
      const count = Math.min(96, Math.max(42, Math.floor((width * height) / 18500)));
      for (let i = 0; i < count; i += 1) {
        const depth = 0.35 + Math.random() * 0.95;
        particles.push({
          x: Math.random() * width,
          y: Math.random() * height,
          vx: (Math.random() - 0.5) * 0.28 * depth,
          vy: (-0.08 - Math.random() * 0.22) * depth,
          r: (0.85 + Math.random() * 1.9) * depth,
          depth,
          hue: PALETTE[i % PALETTE.length],
          phase: Math.random() * Math.PI * 2,
        });
      }
    };

    resize();
    seedParticles();

    const onMove = (e: MouseEvent) => {
      pointer.x = e.clientX;
      pointer.y = e.clientY;
      pointer.active = true;
    };

    const onLeave = () => {
      pointer.active = false;
    };

    window.addEventListener("resize", () => {
      resize();
      seedParticles();
    });
    window.addEventListener("mousemove", onMove, { passive: true });
    window.addEventListener("mouseleave", onLeave);

    const drawFrame = (time: number) => {
      ctx.clearRect(0, 0, width, height);

      const cx = width * 0.5 + (pointer.active ? (pointer.x - width * 0.5) * 0.035 : 0);
      const cy = height * 0.14 + (pointer.active ? (pointer.y - height * 0.3) * 0.025 : 0);

      ctx.save();
      ctx.strokeStyle = "rgba(0, 194, 255, 0.075)";
      ctx.lineWidth = 1;
      for (let ring = 1; ring <= 3; ring += 1) {
        const radius = ring * Math.min(width, 960) * 0.24;
        ctx.beginPath();
        ctx.setLineDash(ring === 2 ? [5, 11] : []);
        ctx.arc(cx, cy, radius, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.restore();

      const t = time * 0.001;

      for (let i = 0; i < particles.length; i += 1) {
        const p = particles[i];
        if (!ecoMotion) {
          p.x += p.vx;
          p.y += p.vy;
          if (pointer.active) {
            const dx = pointer.x - p.x;
            const dy = pointer.y - p.y;
            const distSq = dx * dx + dy * dy;
            if (distSq > 1600 && distSq < 46000) {
              const force = 0.000018 * p.depth;
              p.x += dx * force * 40;
              p.y += dy * force * 40;
            }
          }
          if (p.x < -20) p.x = width + 20;
          if (p.x > width + 20) p.x = -20;
          if (p.y < -20) p.y = height + 20;
          if (p.y > height + 20) p.y = -20;
        }

        const alpha = 0.28 + 0.45 * (0.5 + 0.5 * Math.sin(t * 1.4 + p.phase));

        ctx.beginPath();
        ctx.fillStyle = p.hue;
        ctx.globalAlpha = alpha;
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();

        if (p.r > 1.85) {
          const glow = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.r * 5.2);
          glow.addColorStop(0, p.hue);
          glow.addColorStop(1, "transparent");
          ctx.globalAlpha = alpha * 0.26;
          ctx.fillStyle = glow;
          ctx.beginPath();
          ctx.arc(p.x, p.y, p.r * 5.2, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      ctx.globalAlpha = 1;
      for (let i = 0; i < particles.length; i += 1) {
        const a = particles[i];
        if (pointer.active) {
          const mdx = a.x - pointer.x;
          const mdy = a.y - pointer.y;
          const mdist = Math.hypot(mdx, mdy);
          if (mdist < 165) {
            ctx.strokeStyle = `rgba(0, 194, 255, ${(1 - mdist / 165) * 0.22})`;
            ctx.lineWidth = 0.8;
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.lineTo(pointer.x, pointer.y);
            ctx.stroke();
          }
        }
        for (let j = i + 1; j < particles.length; j += 1) {
          const b = particles[j];
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const dist = dx * dx + dy * dy;
          if (dist < 11500) {
            const opacity = (1 - dist / 11500) * 0.1;
            ctx.strokeStyle = `rgba(111, 208, 255, ${opacity})`;
            ctx.lineWidth = 0.65;
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.lineTo(b.x, b.y);
            ctx.stroke();
          }
        }
      }

      if (!ecoMotion) {
        rafId = window.requestAnimationFrame(drawFrame);
      }
    };

    rafId = window.requestAnimationFrame(drawFrame);

    return () => {
      window.cancelAnimationFrame(rafId);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseleave", onLeave);
    };
  }, [ecoMotion]);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      style={{
        position: "fixed",
        inset: 0,
        zIndex: -2,
        pointerEvents: "none",
      }}
    />
  );
}
