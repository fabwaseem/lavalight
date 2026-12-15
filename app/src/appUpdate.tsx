// Updates for the Lavalight app itself (Basalt's own updates are separate, on the System screen).
// The Rust side checks, downloads and verifies; this file shows the state and offers the restart.
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowClockwise, ArrowSquareOut, CloudArrowDown, Sparkle } from "@phosphor-icons/react";
import { api, errText, onAppUpdate, type AppUpdate } from "./api";
import { Mark } from "./icons";

const Ctx = createContext<AppUpdate | null>(null);
export const useAppUpdate = () => useContext(Ctx);

export function AppUpdateProvider({ children }: { children: ReactNode }) {
  const [st, setSt] = useState<AppUpdate | null>(null);
  useEffect(() => {
    let alive = true;
    const un = onAppUpdate((u) => alive && setSt(u));
    api.appUpdateStatus().then((u) => alive && setSt(u)).catch(() => {});
    return () => { alive = false; un.then((f) => f()); };
  }, []);
  return <Ctx.Provider value={st}>{children}</Ctx.Provider>;
}

const mb = (n: number) => `${(n / 1048576).toFixed(n < 10485760 ? 1 : 0)} MB`;

function ago(secs: number | null) {
  if (!secs) return "";
  const m = Math.round((Date.now() / 1000 - secs) / 60);
  return m < 1 ? "just now" : m < 60 ? `${m} min ago` : m < 1440 ? `${Math.round(m / 60)} h ago` : `${Math.round(m / 1440)} d ago`;
}

async function restart(toast?: (t: string, bad?: boolean) => void) {
  try { await api.appUpdateInstall(); } catch (e) { toast?.(errText(e), true); }
}

/** A small notice above the server card when there's something to do. Silent otherwise. */
export function RailUpdate({ onOpen }: { onOpen: () => void }) {
  const u = useAppUpdate();
  if (!u?.version) return null;
  if (u.phase === "ready" || u.phase === "installing") {
    return (
      <button className="rail-update ready" onClick={() => restart()} disabled={u.phase === "installing"}>
        <Sparkle size={16} weight="fill" />
        <span><b>{u.phase === "installing" ? "Updating…" : `Lavalight ${u.version} is ready`}</b><small>Restart to update</small></span>
        <ArrowClockwise size={15} weight="bold" className="ru-go" />
      </button>
    );
  }
  if (u.phase === "available" || u.phase === "downloading") {
    const pct = u.total ? Math.round((u.downloaded / u.total) * 100) : null;
    return (
      <button className="rail-update" onClick={onOpen}>
        <CloudArrowDown size={16} weight="duotone" />
        <span><b>Lavalight {u.version}</b><small>{u.phase === "downloading" ? `Downloading${pct != null ? ` ${pct}%` : "…"}` : "Update available"}</small></span>
      </button>
    );
  }
  return null;
}

/** The app's update card on the System screen. */
export function AppUpdateCard({ toast }: { toast: (t: string, bad?: boolean) => void }) {
  const u = useAppUpdate();
  const [checking, setChecking] = useState(false);
  if (!u) return null;

  const check = async () => {
    setChecking(true);
    try { await api.appUpdateCheck(); } catch (e) { toast(errText(e), true); } finally { setChecking(false); }
  };
  const busy = checking || u.phase === "checking" || u.phase === "downloading" || u.phase === "installing";
  const pct = u.total ? Math.min(100, (u.downloaded / u.total) * 100) : 0;

  const title = {
    idle: `Lavalight ${u.current}`,
    checking: "Checking for a new version…",
    upToDate: `Lavalight ${u.current} is up to date`,
    available: `Lavalight ${u.version} is available`,
    downloading: `Downloading Lavalight ${u.version}`,
    ready: `Lavalight ${u.version} is ready to install`,
    installing: `Installing Lavalight ${u.version}…`,
    error: u.version ? `Lavalight ${u.version} is available` : "Couldn't check for a new version",
  }[u.phase];

  const sub =
    u.phase === "downloading" ? (u.total ? `${mb(u.downloaded)} of ${mb(u.total)}` : mb(u.downloaded))
    : u.phase === "ready" ? `You have ${u.current}. Restart now, or it installs the next time you quit.`
    : u.phase === "available" ? `You have ${u.current}.${u.canInstall ? "" : " This build can't update itself: download the new version from GitHub."}`
    : u.phase === "error" ? u.error
    : u.checkedAt ? `Checked ${ago(u.checkedAt)}` : "Signed updates from GitHub Releases";

  return (
    <div className="card app-upd">
      <div className="row" style={{ gap: 18, alignItems: "center" }}>
        <div className={`upd-icon ${u.phase === "ready" || u.phase === "available" ? "hot" : ""}`}>
          {u.phase === "ready" ? <Sparkle size={24} weight="fill" /> : <Mark size={30} glow={false} />}
        </div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="upd-title">{title}</div>
          <div className={`small ${u.phase === "error" ? "bad-text" : "muted"}`}>{sub}</div>
        </div>
        {u.version && <button className="btn sm ghost" onClick={() => openUrl(`${u.releasesUrl}/tag/v${u.version}`)}>What's new<ArrowSquareOut size={14} /></button>}
        {u.phase === "ready" && <button className="btn sm lava" onClick={() => restart(toast)}><ArrowClockwise size={15} weight="bold" />Restart to update</button>}
        {(u.phase === "available" || (u.phase === "error" && u.version)) && (u.canInstall
          ? <button className="btn sm lava" disabled={busy} onClick={() => api.appUpdateDownload().catch((e) => toast(errText(e), true))}><CloudArrowDown size={15} />Download</button>
          : <button className="btn sm" onClick={() => openUrl(u.releasesUrl)}>Open releases<ArrowSquareOut size={14} /></button>)}
        {(u.phase === "idle" || u.phase === "upToDate" || u.phase === "checking" || (u.phase === "error" && !u.version)) && (
          <button className="btn sm" disabled={busy} onClick={check}>
            {busy ? <span className="spinner" /> : <ArrowClockwise size={15} />}{u.phase === "error" ? "Try again" : "Check now"}
          </button>
        )}
      </div>
      {u.phase === "downloading" && <div className="upd-bar"><i style={{ width: `${pct}%` }} /></div>}
      {u.notes && (u.phase === "available" || u.phase === "ready" || u.phase === "downloading") && <p className="upd-notes">{u.notes}</p>}
    </div>
  );
}
