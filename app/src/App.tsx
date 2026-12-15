import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChatsCircle, CheckCircle, Cpu, House, Play, Plugs, SlidersHorizontal, Stack, Stop, TerminalWindow, WarningCircle, type Icon,
} from "@phosphor-icons/react";
import { api, errText, type Live, type Overview } from "./api";
import { Mark } from "./icons";
import { LavaField, type LavaMode } from "./lava";
import { useJob } from "./job";
import { TitleBar } from "./ui";
import { RailUpdate } from "./appUpdate";
import Setup from "./screens/Setup";
import Home from "./screens/Home";
import Playground from "./screens/Playground";
import Models from "./screens/Models";
import SettingsScreen from "./screens/Settings";
import Connect from "./screens/Connect";
import Logs from "./screens/Logs";
import System from "./screens/System";

export type Screen = "home" | "play" | "models" | "settings" | "connect" | "logs" | "system";
export interface Shared {
  ov: Overview;
  live: Live | null;
  /** Tokens per second over the last minutes, one sample per poll while the model is generating. */
  history: number[];
  refresh: () => Promise<void>;
  go: (s: Screen) => void;
  toast: (text: string, bad?: boolean) => void;
}

const NAV: { id: Screen; label: string; icon: Icon }[][] = [
  [
    { id: "home", label: "Home", icon: House },
    { id: "play", label: "Playground", icon: ChatsCircle },
    { id: "models", label: "Models", icon: Stack },
    { id: "settings", label: "Settings", icon: SlidersHorizontal },
  ],
  [
    { id: "connect", label: "Connect apps", icon: Plugs },
    { id: "logs", label: "Server log", icon: TerminalWindow },
    { id: "system", label: "System & updates", icon: Cpu },
  ],
];

export default function App() {
  const [ov, setOv] = useState<Overview | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const [history, setHistory] = useState<number[]>([]);
  const [screen, setScreen] = useState<Screen>("home");
  const [toastMsg, setToastMsg] = useState<{ text: string; bad: boolean; id: number } | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const { job, start } = useJob();
  // The setup wizard stays until it says it is done, even once a config exists mid-way.
  const [setupOpen, setSetupOpen] = useState<boolean | null>(null);
  const toastId = useRef(0);

  const refresh = useCallback(async () => {
    try { setOv(await api.overview()); } catch (e) { setLoadError(String(e)); }
  }, []);
  useEffect(() => { refresh(); }, [refresh, job.endCount]);

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const l = await api.live();
        if (!alive) return;
        setLive(l);
        const a = l.server.activity;
        if (a?.busy && a.tokPerS) setHistory((h) => [...h.slice(-79), a.tokPerS!]);
      } catch { /* the next tick retries */ }
    };
    tick();
    const t = setInterval(tick, 1500);
    return () => { alive = false; clearInterval(t); };
  }, []);

  const toast = useCallback((text: string, bad = false) => {
    const id = ++toastId.current;
    setToastMsg({ text, bad, id });
    setTimeout(() => setToastMsg((t) => (t?.id === id ? null : t)), bad ? 7000 : 3000);
  }, []);

  const body = (() => {
    if (loadError && !ov) return <div className="setup-inner"><div className="notice bad">{loadError}</div></div>;
    if (!ov) return null;
    if (setupOpen === null) { setSetupOpen(!ov.version || !ov.settings); return null; }
    if (setupOpen) return <Setup ov={ov} onDone={async () => { await refresh(); setSetupOpen(false); }} />;

    const shared: Shared = { ov, live, history, refresh, go: setScreen, toast };
    const st = live?.server ?? ov.server;
    const busy = st.activity?.busy;
    const starting = job.running && (job.name === "start" || job.name === "settings");
    const state = st.ready ? (busy ? "Generating" : "Running") : st.loading || starting || st.running
      ? `Loading${st.loadPercent != null ? ` ${Math.round(st.loadPercent)}%` : "…"}` : "Stopped";
    const rate = st.activity?.tokPerS ?? 0;
    const cardMode: LavaMode = st.ready ? (busy ? "busy" : "idle") : st.loading || starting || st.running ? "loading" : "off";

    return (
      <div className="shell">
        <nav className="rail" aria-label="Main">
          <div className="brand" data-tauri-drag-region><Mark size={26} /><span className="brand-name">Lavalight</span></div>
          {NAV.map((group, gi) => (
            <div key={gi}>
              {gi > 0 && <div className="nav-sep" />}
              {group.map((n) => (
                <button key={n.id} className="nav-item" aria-current={screen === n.id ? "page" : undefined} onClick={() => setScreen(n.id)}>
                  <n.icon size={19} weight={screen === n.id ? "duotone" : "regular"} />{n.label}
                </button>
              ))}
            </div>
          ))}
          <RailUpdate onOpen={() => setScreen("system")} />
          <div className={`server-card ${cardMode}`}>
            <div className="sc-field" aria-hidden><LavaField mode={cardMode} heat={Math.min(1, rate / 450)} progress={(st.loadPercent ?? 0) / 100} coreX={0.82} coreY={0.35} size={8} dim={0.9} /></div>
            <div className="sc-body">
              <div className="sc-head">
                <span className={`pulse ${st.ready ? (busy ? "busy" : "live") : st.running || starting ? "warm" : ""}`} />
                <span className="sc-state">{state}</span>
                {st.ready || st.running ? (
                  <button className="sc-btn stop" aria-label="Stop the server" title="Stop the server"
                    onClick={() => api.stopServer().catch((e) => toast(errText(e), true))}><Stop size={13} weight="fill" /></button>
                ) : (
                  <button className="sc-btn go" aria-label="Start the server" title="Start the server" disabled={job.running}
                    onClick={() => start("start", api.startServer)}><Play size={13} weight="fill" /></button>
                )}
              </div>
              <div className="sc-model" title={ov.settings?.model}>{ov.settings?.alias ?? "No model"}</div>
              {cardMode === "loading" && <div className="sc-bar"><i style={{ width: `${st.loadPercent ?? 4}%` }} /></div>}
              <div className="sc-meta">
                {busy && rate > 0 ? <span className="sc-rate"><b>{Math.round(rate)}</b> tok/s</span>
                  : <span>{ov.settings ? `${ov.settings.maxContext >= 1 << 20 ? `${ov.settings.maxContext >> 20}M` : `${ov.settings.maxContext >> 10}K`} context` : ""}</span>}
                <span className="sc-port">:{st.port}</span>
              </div>
            </div>
          </div>
        </nav>
        <main className="main" key={screen}>
          {screen === "home" && <Home {...shared} />}
          {screen === "play" && <Playground {...shared} />}
          {screen === "models" && <Models {...shared} />}
          {screen === "settings" && <SettingsScreen {...shared} />}
          {screen === "connect" && <Connect {...shared} />}
          {screen === "logs" && <Logs {...shared} />}
          {screen === "system" && <System {...shared} />}
        </main>
      </div>
    );
  })();

  return (
    <>
      <TitleBar />
      {body}
      {toastMsg && (
        <div className={`toast ${toastMsg.bad ? "bad" : ""}`} role="status" key={toastMsg.id}>
          {toastMsg.bad ? <WarningCircle size={18} weight="fill" /> : <CheckCircle size={18} weight="fill" />}{toastMsg.text}
        </div>
      )}
    </>
  );
}
