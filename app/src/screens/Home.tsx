import { useEffect, useState } from "react";
import { ArrowClockwise, ChatsCircle, Lightning, Play, Plugs, Stop } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, fileName, fmtCtx } from "../api";
import { JobView, useJob } from "../job";
import { LavaField, type LavaMode } from "../lava";
import { CopyField, Pips, Spark } from "../ui";

const PEAK = 450; // tok/s that reads as full heat; an RTX 5080 decodes Qwen4 at about 250–450.

export default function Home({ ov, live, history, go, toast }: Shared) {
  const { job, start } = useJob();
  const st = live?.server ?? ov.server;
  const s = ov.settings!;
  const act = st.activity;
  const busy = !!act?.busy;
  const rate = busy ? act!.tokPerS ?? 0 : 0;
  // Keep the last reply's speed on screen for a while after it ends, instead of dropping to nothing mid-glance.
  const [recent, setRecent] = useState<{ rate: number; generated: number; at: number } | null>(null);
  useEffect(() => {
    if (busy && act?.tokPerS) setRecent({ rate: act.tokPerS, generated: act.generated, at: Date.now() });
  }, [busy, act?.tokPerS, act?.generated]);
  const lastRate = recent && Date.now() - recent.at < 60000 ? recent : null;

  const starting = job.running && (job.name === "start" || job.name === "settings");
  const loading = !st.ready && (st.running || starting);
  const mode: LavaMode = st.ready ? (busy ? "busy" : "idle") : loading ? "loading" : "off";
  const gpu = live?.gpus[0];

  return (
    <div className="page home">
      <div className="home-head">
        <div style={{ minWidth: 0 }}>
          <h1 className="model-title">{s.alias}</h1>
          <div className="chips">
            <span className="chip">{ov.caps?.family ?? fileName(s.model)}</span>
            <span className="chip">{fmtCtx(s.maxContext)} context</span>
            <span className="chip">KV {s.kv ?? ov.caps?.kvDefault ?? "default"}</span>
            {s.vision && s.vision !== "off" && <span className="chip">Images</span>}
            <span className="chip">Basalt {ov.version}</span>
          </div>
        </div>
      </div>

      <section className="hero" aria-label="Server activity">
        <LavaField mode={mode} heat={Math.min(1, rate / PEAK)} progress={(st.loadPercent ?? 3) / 100} />
        <div className="hero-body">
          <div className="hero-state">
            <span className={`pulse ${st.ready ? (busy ? "busy" : "live") : loading ? "warm" : ""}`} />
            {st.ready ? (busy ? (act!.phase === "thinking" ? "Thinking" : "Generating") : "Ready") : loading ? "Loading the model" : "Stopped"}
          </div>
          {st.ready ? (
            busy || lastRate ? (
              <>
                <div className="hero-num">{Math.round(busy ? rate : lastRate!.rate)}<small>tok/s</small></div>
                <div className="hero-sub">{busy ? `${act!.generated.toLocaleString()} tokens so far` : `Last reply: ${lastRate!.generated.toLocaleString()} tokens`}</div>
              </>
            ) : (
              <>
                <div className="hero-num">Ready</div>
                <div className="hero-sub">Waiting for a request. Try it in the Playground, or connect an app.</div>
              </>
            )
          ) : loading ? (
            <>
              <div className="hero-num">{st.loadPercent != null ? <>{Math.round(st.loadPercent)}<small>%</small></> : "Starting"}</div>
              <div className="hero-sub">Loading weights into GPU memory and RAM. This takes about 20 seconds.</div>
            </>
          ) : (
            <>
              <div className="hero-num" style={{ color: "#6c717a" }}>Off</div>
              <div className="hero-sub">Start the server to load {s.alias}. Other apps can use it while Lavalight is in the tray.</div>
            </>
          )}
        </div>

        {st.ready && (
          <div className="hero-actions">
            <button className="btn sm" onClick={() => start("start", api.restartServer)} disabled={job.running}><ArrowClockwise size={15} />Restart</button>
            <button className="btn sm" onClick={() => api.stopServer().catch((e) => toast(errText(e), true))}><Stop size={15} weight="fill" />Stop</button>
          </div>
        )}
        {st.ready && history.length > 1 && <Spark values={history} peak={PEAK} />}
        {st.ready && history.length <= 1 && (
          <div className="hero-cta"><button className="btn lava lg" onClick={() => go("play")}><ChatsCircle size={19} weight="duotone" />Open Playground</button></div>
        )}
        {!st.ready && !loading && (
          <div className="hero-cta"><button className="btn lava lg" onClick={() => start("start", api.startServer)} disabled={job.running}><Play size={17} weight="fill" />Start server</button></div>
        )}
      </section>

      {job.name === "start" && job.error && <div className="card" style={{ marginTop: 12 }}><JobView /></div>}

      <div className="meters">
        <Meter label="GPU memory" value={gpu ? (gpu.usedMib / 1024).toFixed(1) : "—"} unit={gpu ? `/ ${(gpu.vramMib / 1024).toFixed(0)} GB` : ""} frac={gpu ? gpu.usedMib / gpu.vramMib : 0} />
        <Meter label={gpu ? `GPU load · ${gpu.name.replace("NVIDIA GeForce ", "")}` : "GPU load"} value={gpu ? `${gpu.utilPct}` : "—"} unit="%" frac={(gpu?.utilPct ?? 0) / 100} heat />
        <Meter label="System memory" value={live ? (live.ramTotalGib - live.ramAvailGib).toFixed(0) : "—"} unit={live ? `/ ${live.ramTotalGib.toFixed(0)} GB` : ""} frac={live ? 1 - live.ramAvailGib / live.ramTotalGib : 0} />
      </div>

      <h2 className="section-title">Use it from your apps</h2>
      <div className="card">
        <div className="endpoint-grid">
          <CopyField text={`${st.url}/v1`} onCopied={() => toast("Endpoint copied")} />
          <button className="btn" onClick={() => go("connect")}><Plugs size={17} />Connect an app</button>
          <div className="kv" style={{ gridColumn: "1 / -1" }}>
            <span>Model <b>{s.alias}</b></span>
            <span>API key <b>any value</b></span>
            <span><Lightning size={13} weight="fill" style={{ verticalAlign: "-2px", color: "var(--ember)" }} /> OpenAI and Anthropic compatible</span>
          </div>
        </div>
      </div>
    </div>
  );
}

function Meter({ label, value, unit, frac, heat }: { label: string; value: string; unit: string; frac: number; heat?: boolean }) {
  return (
    <div className="card meter">
      <div className="label">{label}</div>
      <div className="meter-top"><span className="meter-val">{value}<small>{unit}</small></span></div>
      <Pips frac={frac} heat={heat} />
    </div>
  );
}
