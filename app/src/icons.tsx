// The Lavalight mark: the tops of basalt's hexagonal columns, the centre one molten. Our own mark, not Basalt's logo.
const CELLS: [number, number, string][] = [
  [11.6, 8.3, "#c4c8c2"], [20.4, 8.3, "#b3b8b2"],
  [7.1, 16, "#a9aea8"], [24.9, 16, "#8e948f"],
  [11.6, 23.7, "#5b615d"], [20.4, 23.7, "#6e7470"],
];

function hex(cx: number, cy: number, r: number) {
  return Array.from({ length: 6 }, (_, k) => {
    const a = (Math.PI / 3) * k - Math.PI / 6;
    return `${(cx + r * Math.cos(a)).toFixed(2)},${(cy + r * Math.sin(a)).toFixed(2)}`;
  }).join(" ");
}

export function Mark({ size = 28, glow = true }: { size?: number; glow?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" style={{ flex: "none", overflow: "visible" }}>
      <defs>
        <radialGradient id="mark-core" cx="0.42" cy="0.38" r="0.75">
          <stop offset="0" stopColor="#ffd27a" /><stop offset="0.5" stopColor="#ff8a3d" /><stop offset="1" stopColor="#d9401f" />
        </radialGradient>
        <filter id="mark-glow" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="2.2" /></filter>
      </defs>
      {CELLS.map(([x, y, c], i) => <polygon key={i} points={hex(x, y, 4.6)} fill={c} />)}
      {glow && <polygon points={hex(16, 16, 4.6)} fill="#ff6a2a" opacity="0.7" filter="url(#mark-glow)" />}
      <polygon points={hex(16, 16, 4.6)} fill="url(#mark-core)" />
    </svg>
  );
}

/** A compact molten hexagon, used as the model's avatar in the chat. */
export function Ember({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" style={{ flex: "none" }}>
      <polygon points={hex(12, 12, 10)} fill="url(#mark-core)" />
      <polygon points={hex(12, 12, 10)} fill="none" stroke="#ffcf8a" strokeOpacity="0.5" strokeWidth="1" />
    </svg>
  );
}
