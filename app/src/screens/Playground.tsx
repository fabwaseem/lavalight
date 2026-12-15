// Talk to the model and measure it, right after changing a setting.
import { useEffect, useMemo, useRef, useState } from "react";
import { marked } from "marked";
import DOMPurify from "dompurify";
import {
  ArrowUp, Brain, CaretDown, Code, Gauge, Hash, ImageSquare, Lightning, Play, Plus, SlidersHorizontal, Sparkle, Stop, Timer, Translate,
} from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, onChat, type BenchResult, type ChatMessage, type ChatStats } from "../api";
import { Ember, Mark } from "../icons";
import { useJob } from "../job";
import { LavaField } from "../lava";
import { Seg, Slider } from "../ui";

interface Turn {
  id: string;
  role: "user" | "assistant";
  text: string;
  reasoning: string;
  images: string[];
  stats?: ChatStats;
  error?: string;
}

const EFFORTS = [
  { v: "none", label: "Off" },
  { v: "low", label: "Low" },
  { v: "medium", label: "Med" },
  { v: "high", label: "High" },
];

const SUGGESTIONS = [
  { icon: Code, text: "Write a Rust function that checks whether a string is a palindrome, ignoring case and spaces." },
  { icon: Translate, text: "Explain how a mixture-of-experts model decides which experts to use, in plain words." },
  { icon: Sparkle, text: "Give me five names for a coffee shop on the side of a volcano." },
];

function Markdown({ text }: { text: string }) {
  const html = useMemo(() => DOMPurify.sanitize(marked.parse(text, { async: false }) as string), [text]);
  return <div className="md" dangerouslySetInnerHTML={{ __html: html }} />;
}

export default function Playground({ ov, live, go, toast }: Shared) {
  const { job, start } = useJob();
  const st = live?.server ?? ov.server;
  const vision = !!ov.settings?.vision && ov.settings.vision !== "off";
  const [turns, setTurns] = useState<Turn[]>([]);
  const [draft, setDraft] = useState("");
  const [images, setImages] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [effort, setEffort] = useState("none");
  const [temp, setTemp] = useState<number | null>(null);
  const [maxTokens, setMaxTokens] = useState<number | null>(null);
  const [system, setSystem] = useState("");
  const [bench, setBench] = useState<BenchResult[] | null>(null);
  const [benching, setBenching] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const sub = onChat(({ id, delta }) =>
      setTurns((ts) => ts.map((t) => (t.id !== id ? t : delta.kind === "content" ? { ...t, text: t.text + delta.text } : { ...t, reasoning: t.reasoning + delta.text }))),
    );
    return () => { sub.then((u) => u()); };
  }, []);
  useEffect(() => { scroller.current?.scrollTo(0, scroller.current.scrollHeight); }, [turns]);
  useEffect(() => {
    const el = input.current;
    if (el) { el.style.height = "auto"; el.style.height = `${Math.min(220, el.scrollHeight)}px`; }
  }, [draft]);

  const send = async (override?: string) => {
    const text = (override ?? draft).trim();
    if (!text || busy) return;
    const user: Turn = { id: crypto.randomUUID(), role: "user", text, reasoning: "", images };
    const reply: Turn = { id: crypto.randomUUID(), role: "assistant", text: "", reasoning: "", images: [] };
    const history = [...turns.filter((t) => !t.error), user];
    setTurns((ts) => [...ts, user, reply]);
    setDraft("");
    setImages([]);
    setBusy(true);
    const messages: ChatMessage[] = [
      ...(system.trim() ? [{ role: "system" as const, content: system.trim() }] : []),
      ...history.map((t) => ({
        role: t.role,
        content: t.images.length ? [...t.images.map((url) => ({ type: "image_url", image_url: { url } })), { type: "text", text: t.text }] : t.text,
      })),
    ];
    try {
      const stats = await api.chat(reply.id, { messages, temperature: temp, maxTokens, reasoningEffort: effort });
      setTurns((ts) => ts.map((t) => (t.id === reply.id ? { ...t, stats } : t)));
    } catch (e) {
      setTurns((ts) => ts.map((t) => (t.id === reply.id ? { ...t, error: errText(e) } : t)));
    } finally {
      setBusy(false);
      input.current?.focus();
    }
  };

  const addImages = async (files: FileList | null) => {
    if (!files) return;
    const urls = await Promise.all([...files].slice(0, 4).map((f) => new Promise<string>((res) => {
      const r = new FileReader();
      r.onload = () => res(r.result as string);
      r.readAsDataURL(f);
    })));
    setImages((i) => [...i, ...urls].slice(0, 4));
  };

  const runBench = async () => {
    setBenching(true);
    setBench(null);
    try { setBench(await api.bench()); } catch (e) { toast(errText(e), true); } finally { setBenching(false); }
  };

  if (!st.ready) {
    const loading = st.running || (job.running && job.name === "start");
    return (
      <div className="page">
        <div className="hero" style={{ height: 380 }}>
          <LavaField mode={loading ? "loading" : "off"} progress={(st.loadPercent ?? 3) / 100} coreX={0.5} />
          <div className="hero-body" style={{ alignItems: "center", justifyContent: "center", textAlign: "center", background: "radial-gradient(ellipse at center, rgba(14,16,19,0.85), rgba(14,16,19,0.35))" }}>
            <Mark size={40} />
            <div className="hero-num" style={{ fontSize: 44, marginTop: 18 }}>{loading ? "Warming up" : "The model is off"}</div>
            <div className="hero-sub" style={{ marginBottom: 20 }}>{loading ? `Loading ${ov.settings?.alias}${st.loadPercent != null ? `: ${Math.round(st.loadPercent)}%` : "…"}` : "Start the server to chat with it and measure its speed."}</div>
            {!loading && <div style={{ pointerEvents: "auto" }}><button className="btn lava lg" disabled={job.running} onClick={() => start("start", api.startServer)}><Play size={17} weight="fill" />Start server</button></div>}
          </div>
        </div>
      </div>
    );
  }

  const maxBench = bench ? Math.max(...bench.map((b) => b.tokPerS)) : 1;

  return (
    <div className="play">
      <div className="convo">
        <div className="msgs" ref={scroller}>
          <div className="msgs-inner">
            {turns.length === 0 && (
              <div className="empty">
                <Mark size={44} />
                <h1>Ask {ov.settings?.alias} anything.</h1>
                <p>Change a setting on the right and ask again: every reply shows its speed and how soon the first token arrived.</p>
                <div className="suggest">
                  {SUGGESTIONS.map((sg) => (
                    <button key={sg.text} onClick={() => send(sg.text)}><sg.icon size={18} weight="duotone" />{sg.text}</button>
                  ))}
                </div>
              </div>
            )}
            {turns.map((t) => (
              <div key={t.id} className={`msg ${t.role}`}>
                {t.role === "user" ? (
                  <div className="bubble">
                    {t.images.length > 0 && <div className="imgs" style={{ padding: "0 0 8px" }}>{t.images.map((u, i) => <img key={i} src={u} alt="" />)}</div>}
                    {t.text}
                  </div>
                ) : (
                  <>
                    <div className="avatar"><Ember size={22} /></div>
                    <div style={{ minWidth: 0 }}>
                      {t.reasoning && (
                        <details className="thinking" open={!t.text}>
                          <summary><Brain size={15} weight="duotone" />{t.text ? "Thought it through" : "Thinking…"}<span className="spacer" /><CaretDown size={13} /></summary>
                          <div className="body">{t.reasoning}</div>
                        </details>
                      )}
                      {t.text ? <Markdown text={t.text} /> : !t.error && !t.stats && !t.reasoning && <div className="typing"><i /><i /><i /></div>}
                      {t.error && <div className="notice bad">{t.error}</div>}
                      {t.stats && (
                        <div className="stats">
                          <span className="chip xs hot"><Lightning size={12} weight="fill" />{t.stats.tokPerS.toFixed(0)} tok/s</span>
                          <span className="chip xs"><Hash size={12} />{t.stats.completionTokens.toLocaleString()} tokens</span>
                          <span className="chip xs"><Timer size={12} />first token {t.stats.ttftMs} ms</span>
                          {t.stats.stopped && <span className="chip xs">stopped</span>}
                          {t.stats.finishReason === "length" && <span className="chip xs">hit the token limit</span>}
                        </div>
                      )}
                    </div>
                  </>
                )}
              </div>
            ))}
          </div>
        </div>
        <div className="composer-wrap">
          <div className="composer">
            {images.length > 0 && (
              <div className="imgs">
                {images.map((u, i) => <img key={i} src={u} alt="Attached image; click to remove" onClick={() => setImages((im) => im.filter((_, j) => j !== i))} title="Remove" />)}
              </div>
            )}
            <textarea
              ref={input}
              rows={1}
              value={draft}
              aria-label="Message"
              placeholder={`Message ${ov.settings?.alias}`}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
              onPaste={(e) => { if (vision && e.clipboardData.files.length) addImages(e.clipboardData.files); }}
            />
            <div className="bar">
              {vision && (
                <>
                  <input ref={fileInput} type="file" accept="image/*" multiple hidden onChange={(e) => addImages(e.target.files)} />
                  <button className="btn sm ghost" onClick={() => fileInput.current?.click()}><ImageSquare size={17} />Image</button>
                </>
              )}
              <button className="btn sm ghost" onClick={() => setTurns([])} disabled={busy || !turns.length}><Plus size={16} />New chat</button>
              <span className="spacer" />
              {busy
                ? <button className="send stop" aria-label="Stop" onClick={() => api.chatStop()}><Stop size={16} weight="fill" /></button>
                : <button className="send" aria-label="Send" onClick={() => send()} disabled={!draft.trim()}><ArrowUp size={18} weight="bold" /></button>}
            </div>
          </div>
          <div className="hint"><kbd>Enter</kbd> to send · <kbd>Shift</kbd> + <kbd>Enter</kbd> for a new line</div>
        </div>
      </div>

      <aside className="side" aria-label="Generation settings">
        <div className="side-block">
          <div className="head"><span className="label">Thinking</span></div>
          <Seg full label="Thinking" value={effort} options={EFFORTS} onChange={setEffort} />
          <div className="faint small">Off answers fastest. Higher levels reason before answering.</div>
        </div>
        <div className="side-block">
          <div className="head">
            <span className="label">Temperature</span>
            {temp == null ? <span className="faint small">model default</span>
              : <button className="btn sm ghost" style={{ height: 22, padding: "0 6px" }} onClick={() => setTemp(null)}>{temp.toFixed(2)} · reset</button>}
          </div>
          <Slider label="Temperature" min={0} max={1.5} step={0.05} value={temp ?? 1} onChange={setTemp} />
        </div>
        <div className="side-block">
          <div className="head"><span className="label">Longest reply</span><span className="faint small">tokens</span></div>
          <input type="number" min={16} step={256} placeholder="No limit" value={maxTokens ?? ""}
            onChange={(e) => setMaxTokens(e.target.value ? Number(e.target.value) : null)} />
        </div>
        <div className="side-block">
          <div className="head"><span className="label">System prompt</span></div>
          <textarea rows={4} value={system} placeholder="You are a helpful assistant." onChange={(e) => setSystem(e.target.value)} />
        </div>
        <div className="side-block card" style={{ padding: 16 }}>
          <div className="head"><span className="label"><Gauge size={15} weight="duotone" style={{ verticalAlign: "-2px", marginRight: 6, color: "var(--ember)" }} />Speed test</span></div>
          <div className="faint small">Three short replies, thinking off.</div>
          <button className="btn sm" onClick={runBench} disabled={benching || busy}>{benching ? <><span className="spinner" />Measuring</> : "Run speed test"}</button>
          {bench && (
            <div className="bench">
              {bench.map((b) => (
                <div className="bench-row" key={b.name}>
                  <span className="muted">{b.name}</span>
                  <div className="bench-bar"><i style={{ width: `${(100 * b.tokPerS) / maxBench}%` }} /></div>
                  <b>{b.tokPerS.toFixed(0)}<span className="faint" style={{ fontWeight: 500, fontSize: 11 }}> tok/s</span></b>
                </div>
              ))}
              <div className="faint small">First token in {Math.round(bench.reduce((a, b) => a + b.ttftMs, 0) / bench.length)} ms on average</div>
            </div>
          )}
        </div>
        <button className="btn sm ghost" onClick={() => go("settings")}><SlidersHorizontal size={15} />Model settings</button>
      </aside>
    </div>
  );
}
