// The lava field: a honeycomb of basalt column tops, seen from above, that heats up with the model's speed.
// Off it is cold stone; loading, heat spreads left to right; idle, the core glows faintly; generating,
// the glow spreads outward from the core in proportion to tokens per second.
import { useEffect, useRef } from "react";

export type LavaMode = "off" | "loading" | "idle" | "busy";

const STOPS: [number, [number, number, number]][] = [
  [0.0, [27, 31, 37]],
  [0.18, [46, 30, 28]],
  [0.38, [120, 34, 14]],
  [0.6, [232, 74, 26]],
  [0.8, [255, 150, 52]],
  [1.0, [255, 226, 160]],
];

function heatColor(t: number): string {
  t = Math.max(0, Math.min(1, t));
  for (let i = 1; i < STOPS.length; i++) {
    const [b, cb] = STOPS[i];
    const [a, ca] = STOPS[i - 1];
    if (t <= b) {
      const k = (t - a) / (b - a);
      return `rgb(${Math.round(ca[0] + (cb[0] - ca[0]) * k)},${Math.round(ca[1] + (cb[1] - ca[1]) * k)},${Math.round(ca[2] + (cb[2] - ca[2]) * k)})`;
    }
  }
  return "rgb(255,226,160)";
}

interface Cell { x: number; y: number; seed: number; jitter: number }

export function LavaField({ mode, heat = 0, progress = 0, coreX = 0.74, coreY = 0.5, size = 19, dim = 1 }: {
  mode: LavaMode; heat?: number; progress?: number; coreX?: number; coreY?: number; size?: number; dim?: number;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  const target = useRef({ mode, heat, progress });
  target.current = { mode, heat, progress };

  useEffect(() => {
    const canvas = ref.current!;
    const ctx = canvas.getContext("2d")!;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    let cells: Cell[] = [];
    let w = 0, h = 0, raf = 0, last = 0;
    const shown = { heat: 0, progress: 0, glow: 0 };

    const layout = () => {
      const dpr = Math.min(2, devicePixelRatio || 1);
      w = canvas.clientWidth; h = canvas.clientHeight;
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      cells = [];
      const dx = Math.sqrt(3) * size, dy = 1.5 * size;
      for (let r = -1, y = -size; y < h + size * 2; r++, y += dy) {
        for (let x = (r & 1) * dx / 2 - dx; x < w + dx; x += dx) {
          const seed = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453;
          cells.push({ x, y, seed: seed - Math.floor(seed), jitter: 0 });
        }
      }
    };

    const hex = (x: number, y: number, r: number) => {
      ctx.beginPath();
      for (let k = 0; k < 6; k++) {
        const a = (Math.PI / 3) * k - Math.PI / 6;
        const px = x + r * Math.cos(a), py = y + r * Math.sin(a);
        k ? ctx.lineTo(px, py) : ctx.moveTo(px, py);
      }
      ctx.closePath();
    };

    const draw = (t: number) => {
      const tg = target.current;
      const ease = still ? 1 : 0.05;
      const goalHeat = tg.mode === "busy" ? tg.heat : 0;
      const goalGlow = tg.mode === "off" ? 0 : tg.mode === "loading" ? 0.35 : tg.mode === "idle" ? 0.55 : 1;
      shown.heat += (goalHeat - shown.heat) * ease;
      shown.glow += (goalGlow - shown.glow) * ease;
      shown.progress += ((tg.mode === "loading" ? tg.progress : tg.mode === "off" ? 0 : 1) - shown.progress) * (still ? 1 : 0.08);

      ctx.fillStyle = "#0b0c0f";
      ctx.fillRect(0, 0, w, h);
      const cx = w * coreX, cy = h * coreY;
      const reach = Math.max(w, h) * (0.16 + 0.55 * shown.heat);
      const breath = still ? 0.5 : 0.5 + 0.5 * Math.sin(t / 1400);
      const s = t / 1000;

      for (const c of cells) {
        const d = Math.hypot(c.x - cx, (c.y - cy) * 1.25);
        const core = Math.max(0, 1 - d / reach);
        // A slow, uneven shimmer, different on every column.
        const flicker = still ? 0.5 : 0.5 + 0.5 * Math.sin(s * (1.1 + c.seed * 2.2) + c.seed * 40);
        let v = 0;
        if (tg.mode === "busy" || shown.heat > 0.01) {
          v = Math.pow(core, 1.35) * (0.55 + 0.45 * shown.heat) * (0.82 + 0.18 * flicker);
        }
        // Idle: just the core and its neighbours, breathing.
        const idle = Math.pow(Math.max(0, 1 - d / (size * 5.5)), 1.6) * shown.glow * (0.4 + 0.25 * breath) * (0.85 + 0.15 * flicker);
        v = Math.max(v, idle);
        // Loading: a warm front sweeping left to right.
        if (tg.mode === "loading") {
          const front = shown.progress * (w + size * 4) - size * 2;
          const behind = front - c.x;
          if (behind > 0) v = Math.max(v, 0.2 + 0.14 * flicker * Math.min(1, behind / 200));
          if (Math.abs(behind) < size * 2.2) v = Math.max(v, 0.55 * (1 - Math.abs(behind) / (size * 2.2)) + 0.1 * flicker);
        }
        // Every column keeps a faint mineral variation even when cold.
        const base = 0.04 + c.seed * 0.05;
        hex(c.x, c.y, size - 1.6);
        ctx.fillStyle = heatColor(Math.max(base, v) * dim);
        ctx.fill();
        if (v > 0.55) {
          ctx.fillStyle = `rgba(255,240,200,${(v - 0.55) * 0.35 * dim})`;
          hex(c.x - size * 0.12, c.y - size * 0.15, size * 0.45);
          ctx.fill();
        }
      }
    };

    const loop = (t: number) => {
      raf = requestAnimationFrame(loop);
      if (document.hidden || t - last < (still ? 500 : 33)) return;
      last = t;
      draw(t);
    };
    layout();
    const ro = new ResizeObserver(() => { layout(); draw(performance.now()); });
    ro.observe(canvas);
    draw(0);
    raf = requestAnimationFrame(loop);
    return () => { cancelAnimationFrame(raf); ro.disconnect(); };
  }, [coreX, coreY, size, dim]);

  return <canvas ref={ref} aria-hidden="true" />;
}
