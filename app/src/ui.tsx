// Lavalight's own controls: segmented picker, slider, switch, hex meters, copy field, title bar.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Check, Copy, Minus, Square, X } from "@phosphor-icons/react";

/** A segmented picker whose thumb slides to the chosen option. Arrow keys move between options. */
export function Seg<T extends string>({ value, options, onChange, full, label }: {
  value: T; options: { v: T; label: ReactNode }[]; onChange: (v: T) => void; full?: boolean; label?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [thumb, setThumb] = useState<{ left: number; width: number } | null>(null);
  useLayoutEffect(() => {
    const el = box.current?.querySelector<HTMLButtonElement>('button[aria-checked="true"]');
    if (el) setThumb({ left: el.offsetLeft, width: el.offsetWidth });
    const ro = new ResizeObserver(() => {
      const b = box.current?.querySelector<HTMLButtonElement>('button[aria-checked="true"]');
      if (b) setThumb({ left: b.offsetLeft, width: b.offsetWidth });
    });
    if (box.current) ro.observe(box.current);
    return () => ro.disconnect();
  }, [value, options.length]);
  const idx = options.findIndex((o) => o.v === value);
  return (
    <div className={`seg ${full ? "full" : ""}`} role="radiogroup" aria-label={label} ref={box}
      onKeyDown={(e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (d) { e.preventDefault(); onChange(options[(idx + d + options.length) % options.length].v); }
      }}>
      {thumb && <span className="seg-thumb" style={{ left: thumb.left, width: thumb.width }} />}
      {options.map((o) => (
        <button key={o.v} role="radio" aria-checked={o.v === value} tabIndex={o.v === value ? 0 : -1} onClick={() => onChange(o.v)}>{o.label}</button>
      ))}
    </div>
  );
}

/** A slider with a molten fill up to the thumb, and optional labelled stops underneath. */
export function Slider({ min, max, step = 1, value, onChange, ticks, label }: {
  min: number; max: number; step?: number; value: number; onChange: (v: number) => void; ticks?: string[]; label: string;
}) {
  const p = ((value - min) / (max - min)) * 100;
  return (
    <div className="slider">
      <input type="range" aria-label={label} min={min} max={max} step={step} value={value} style={{ ["--p" as string]: `${p}%` }}
        onChange={(e) => onChange(Number(e.target.value))} />
      {ticks && <div className="slider-ticks">{ticks.map((t, i) => <span key={i} className={i === Math.round(value - min) ? "on" : ""}>{t}</span>)}</div>}
    </div>
  );
}

export function Switch({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={(e) => { e.stopPropagation(); onChange(!on); }} />;
}

/** A row of small hexagons that fill with a fraction; warm when the value runs high. */
export function Pips({ frac, n = 22, heat = false }: { frac: number; n?: number; heat?: boolean }) {
  const on = Math.round(Math.max(0, Math.min(1, frac)) * n);
  return (
    <div className="pips" aria-hidden="true">
      {Array.from({ length: n }, (_, i) => (
        <i key={i} className={`${i < on ? "on" : ""} ${heat && i < on ? (i >= n * 0.85 ? "max" : "hot") : frac > 0.9 && i < on && i >= n - 3 ? "max" : ""}`} />
      ))}
    </div>
  );
}

export function CopyField({ text, onCopied }: { text: string; onCopied?: () => void }) {
  const [done, setDone] = useState(false);
  return (
    <div className="copyfield">
      <span>{text}</span>
      <button className="btn sm ghost icon" aria-label="Copy" onClick={() => navigator.clipboard.writeText(text).then(() => {
        setDone(true); onCopied?.(); setTimeout(() => setDone(false), 1400);
      })}>{done ? <Check size={16} weight="bold" /> : <Copy size={16} />}</button>
    </div>
  );
}

export function CopyButton({ text, onCopied }: { text: string; onCopied?: () => void }) {
  const [done, setDone] = useState(false);
  return (
    <button className="btn sm icon" aria-label="Copy" onClick={() => navigator.clipboard.writeText(text).then(() => {
      setDone(true); onCopied?.(); setTimeout(() => setDone(false), 1400);
    })}>{done ? <Check size={15} weight="bold" /> : <Copy size={15} />}</button>
  );
}

/** Our own window controls; the system title bar is off so the app can draw edge to edge. */
export function TitleBar() {
  const w = getCurrentWindow();
  return (
    <div className="titlebar">
      <div className="drag" data-tauri-drag-region />
      <button className="winbtn" aria-label="Minimize" onClick={() => w.minimize()}><Minus size={14} /></button>
      <button className="winbtn" aria-label="Maximize" onClick={() => w.toggleMaximize()}><Square size={12} /></button>
      <button className="winbtn close" aria-label="Close" onClick={() => w.close()}><X size={15} /></button>
    </div>
  );
}

/** A small tok/s history line, drawn as a glowing trace. */
export function Spark({ values, peak }: { values: number[]; peak: number }) {
  if (values.length < 2) return null;
  const w = 260, h = 56;
  const max = Math.max(peak * 0.6, ...values);
  const pts = values.map((v, i) => [(i / (values.length - 1)) * w, h - 4 - (v / max) * (h - 10)] as const);
  const d = pts.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  return (
    <svg className="spark" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id="sparkfill" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stopColor="#ffa33a" stopOpacity="0.35" /><stop offset="1" stopColor="#ffa33a" stopOpacity="0" /></linearGradient>
      </defs>
      <path d={`${d} L${w},${h} L0,${h} Z`} fill="url(#sparkfill)" />
      <path d={d} fill="none" stroke="#ffc070" strokeWidth="1.6" strokeLinejoin="round" />
    </svg>
  );
}
