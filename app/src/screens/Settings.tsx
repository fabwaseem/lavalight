import { useEffect, useState, type ReactNode } from "react";
import { disable as autostartOff, enable as autostartOn, isEnabled as autostartIsOn } from "@tauri-apps/plugin-autostart";
import { ArrowCounterClockwise, CheckCircle, SealCheck, WarningCircle } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, fileName, fmtCtx, type Prefs, type Settings } from "../api";
import { JobView, useJob } from "../job";
import { Seg, Slider, Switch } from "../ui";

const KV_HELP: Record<string, string> = {
  fp16: "Full precision. Uses the most memory per token.",
  int8: "Half the memory of fp16 with near-identical answers. A good default.",
  nvfp4: "A quarter of fp16's memory, so the longest contexts fit. Slightly less exact.",
  fp8: "Half the memory of fp16.",
  f32: "Highest precision and the most memory.",
};

const CTX_STEPS = [8192, 16384, 32768, 65536, 131072, 262144, 524288, 1048576];

function Setting({ title, help, children }: { title: string; help: ReactNode; children: ReactNode }) {
  return (
    <div className="setting">
      <div><div className="setting-title">{title}</div><div className="setting-help">{help}</div></div>
      <div className="setting-ctl">{children}</div>
    </div>
  );
}

export default function SettingsScreen({ ov, live, toast }: Shared) {
  const { job, start } = useJob();
  const [s, setS] = useState<Settings>(ov.settings!);
  const [check, setCheck] = useState<[boolean, string] | null>(null);
  const [prefs, setPrefs] = useState<Prefs | null>(null);
  const [autostart, setAutostart] = useState(false);
  const caps = ov.caps;
  const dirty = JSON.stringify(s) !== JSON.stringify(ov.settings);
  const running = (live?.server ?? ov.server).running;
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => { setS((x) => ({ ...x, [k]: v })); setCheck(null); };

  useEffect(() => { setS(ov.settings!); }, [ov.settings]);
  useEffect(() => {
    api.getPrefs().then(setPrefs);
    autostartIsOn().then(setAutostart).catch(() => {});
  }, []);

  const savePrefs = async (p: Prefs) => { setPrefs(p); try { await api.setPrefs(p); } catch (e) { toast(errText(e), true); } };
  const steps = CTX_STEPS.filter((c) => c <= (caps?.maxContext ?? 262144));
  const ctxIdx = Math.max(0, steps.findIndex((c) => c >= s.maxContext));
  const kv = s.kv ?? caps?.kvDefault ?? "";

  const save = async () => { if (await start("settings", () => api.saveSettings(s))) toast(running ? "Saved. The server is restarting with the new settings." : "Saved"); };
  const runCheck = async () => { try { setCheck(await api.checkSettings(s)); } catch (e) { setCheck([false, errText(e)]); } };

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Settings</h1>
          <p>How {fileName(s.model)} runs. Basalt checks every change before it is saved{running ? ", then the server restarts to apply it" : ""}.</p>
        </div>
      </div>

      <h2 className="section-title" style={{ marginTop: 0 }}>Model</h2>
      <div className="card rows">
        <Setting title="Context length" help="The longest conversation the model can hold. Memory is only used as a conversation grows, so a long window costs nothing on short chats.">
          <div style={{ width: "100%" }}>
            <div style={{ textAlign: "right", fontFamily: "var(--f-display)", fontWeight: 760, fontSize: 20, fontStretch: "112%", marginBottom: 2 }}>{fmtCtx(s.maxContext)}</div>
            <Slider label="Context length" min={0} max={steps.length - 1} value={ctxIdx} onChange={(i) => set("maxContext", steps[i])} ticks={steps.map(fmtCtx)} />
          </div>
        </Setting>
        {caps && caps.kv.length > 0 && (
          <Setting title="Context memory" help={<>The KV cache format. {KV_HELP[kv] ?? ""}</>}>
            <Seg label="Context memory" value={kv} options={caps.kv.map((k) => ({ v: k, label: k }))} onChange={(v) => set("kv", v === caps.kvDefault ? null : v)} />
          </Setting>
        )}
        {caps?.ngram && (
          <Setting title="N-gram table" help="In RAM is faster and uses about 11 GB of memory. From disk reads it from the SSD as needed and leaves that RAM free.">
            <Seg label="N-gram table" value={s.pleIo ?? "direct"} options={[{ v: "ram", label: "In RAM" }, { v: "direct", label: "From disk" }]} onChange={(v) => set("pleIo", v === "direct" ? null : v)} />
          </Setting>
        )}
        {caps?.vision && (
          <Setting title="Images" help="Lets the model read images. It borrows GPU memory only while it reads one.">
            <Switch label="Images" on={!!s.vision && s.vision !== "off"} onChange={(on) => set("vision", on ? "dynamic" : null)} />
          </Setting>
        )}
        <Setting title="Free the GPU when idle" help="Unloads the model when nobody has used it for a while, so games and other apps get the GPU back. The next request loads it again.">
          {s.idleUnload != null && (
            <span className="row" style={{ gap: 6 }}>
              <input type="number" min={1} aria-label="Minutes" value={Math.round(s.idleUnload / 60)} style={{ width: 70 }} onChange={(e) => set("idleUnload", Math.max(1, Number(e.target.value)) * 60)} />
              <span className="muted small">min</span>
            </span>
          )}
          <Switch label="Free the GPU when idle" on={s.idleUnload != null} onChange={(on) => set("idleUnload", on ? 900 : null)} />
        </Setting>
      </div>

      <h2 className="section-title">Server</h2>
      <div className="card rows">
        <Setting title="Model name" help="The name apps use to ask for this model.">
          <input type="text" value={s.alias} onChange={(e) => set("alias", e.target.value.trim())} style={{ width: 240 }} />
        </Setting>
        <Setting title="Port" help="The server listens on 127.0.0.1, so only this computer can reach it.">
          <input type="number" min={1024} max={65535} value={s.port} onChange={(e) => set("port", Number(e.target.value))} style={{ width: 110 }} />
        </Setting>
      </div>

      {job.name === "settings" && (job.running || job.error) && <div className="card" style={{ marginTop: 12 }}><JobView /></div>}

      {dirty && (
        <div className="savebar" role="region" aria-label="Unsaved changes">
          {check ? (
            check[0] ? <span className="row small" style={{ color: "var(--ok)", gap: 7 }}><SealCheck size={17} weight="fill" />Basalt accepts these settings</span>
              : <span className="row small" style={{ color: "var(--bad)", gap: 7 }}><WarningCircle size={17} weight="fill" />{check[1]}</span>
          ) : <span className="small muted">You have unsaved changes</span>}
          <span className="spacer" />
          <button className="btn sm ghost" onClick={() => { setS(ov.settings!); setCheck(null); }}><ArrowCounterClockwise size={15} />Undo</button>
          <button className="btn sm" disabled={job.running} onClick={runCheck}><CheckCircle size={15} />Check</button>
          <button className="btn sm primary" disabled={job.running} onClick={save}>{running ? "Save and restart" : "Save"}</button>
        </div>
      )}

      <h2 className="section-title">App</h2>
      {prefs && (
        <div className="card rows">
          <Toggle title="Open Lavalight when I sign in" help="It starts quietly in the tray." on={autostart} onChange={async (on) => {
            try { on ? await autostartOn() : await autostartOff(); setAutostart(await autostartIsOn()); } catch (err) { toast(errText(err), true); }
          }} />
          <Toggle title="Start the server when the app opens" on={prefs.startOnLaunch} onChange={(v) => savePrefs({ ...prefs, startOnLaunch: v })} />
          <Toggle title="Keep running in the tray when the window closes" on={prefs.closeToTray} onChange={(v) => savePrefs({ ...prefs, closeToTray: v })} />
          <Toggle title="Keep Lavalight up to date" help="Checks GitHub every few hours and downloads signed updates in the background. They install when you restart or quit." on={prefs.autoUpdate} onChange={(v) => savePrefs({ ...prefs, autoUpdate: v })} />
          <Toggle title="Stop the server when I quit" help="Frees the GPU. Turn it off to keep serving other apps after quitting." on={prefs.stopOnQuit} onChange={(v) => savePrefs({ ...prefs, stopOnQuit: v })} />
        </div>
      )}
    </div>
  );
}

function Toggle({ title, help, on, onChange }: { title: string; help?: string; on: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="toggle-row" onClick={() => onChange(!on)}>
      <div style={{ flex: 1 }}><div className="setting-title">{title}</div>{help && <div className="setting-help">{help}</div>}</div>
      <Switch label={title} on={on} onChange={onChange} />
    </div>
  );
}
