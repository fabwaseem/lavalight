// First run: check the machine, pick a model, install everything, start.
import { useEffect, useMemo, useState } from "react";
import { api, errText, fmtBytes, fmtCtx, type Model, type Overview, type PackInfo, type Report } from "../api";
import { ArrowRight, CheckCircle, FilmStrip, FolderOpen, HardDrives, Star } from "@phosphor-icons/react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Mark } from "../icons";
import { LavaField } from "../lava";
import { Switch } from "../ui";
import { JobView, useJob } from "../job";
import { CheckList } from "./System";

type Stage = "check" | "model" | "install";

function recommend(models: Model[], r: Report | null): string | null {
  const vram = (r?.gpus[0]?.vramMib ?? 0) / 1024;
  const ram = r?.ramTotalGib ?? 0;
  const ok = models.filter((m) => m.pack);
  // Single-GPU picks, measured on an RTX 5080 16 GB: Qwen4-35B-A3B fits with its experts split across VRAM and RAM.
  if (ram >= 40 && ok.some((m) => m.id === "Qwen4-35B-A3B")) return "Qwen4-35B-A3B";
  if (vram >= 24 && ok.some((m) => m.id === "Qwen3.8-27B")) return "Qwen3.8-27B";
  return ok.find((m) => m.type === "moe")?.id ?? ok[0]?.id ?? null;
}

export default function Setup({ ov, onDone }: { ov: Overview; onDone: () => Promise<void> }) {
  const { job, start } = useJob();
  const [stage, setStage] = useState<Stage>(ov.version ? "model" : "check");
  const [report, setReport] = useState<Report | null>(null);
  const [models, setModels] = useState<Model[]>([]);
  const [pick, setPick] = useState<string | null>(null);
  const [own, setOwn] = useState("");
  const [useOwn, setUseOwn] = useState(ov.installedModels.length > 0);
  const [info, setInfo] = useState<Record<string, PackInfo | string>>({});
  const [video, setVideo] = useState(true);
  const [phase, setPhase] = useState<"idle" | "install" | "use" | "start" | "done">("idle");
  const [err, setErr] = useState<string | null>(null);
  // Steps finished by the earlier jobs of the chain, so the list keeps its history.
  const [past, setPast] = useState<string[]>([]);
  const [opening, setOpening] = useState(false);

  useEffect(() => { api.doctor().then(setReport).catch((e) => setErr(errText(e))); }, []);
  useEffect(() => {
    api.catalog().then((m) => setModels(m.filter((x) => x.pack))).catch((e) => setErr(errText(e)));
  }, []);
  const rec = useMemo(() => recommend(models, report), [models, report]);
  useEffect(() => { if (!pick && rec) setPick(rec); }, [rec, pick]);
  useEffect(() => { if (ov.installedModels[0] && !own) setOwn(ov.installedModels[0]); }, [ov.installedModels, own]);
  useEffect(() => {
    if (!pick || info[pick]) return;
    api.packInfo(pick).then((p) => setInfo((i) => ({ ...i, [pick]: p }))).catch((e) => setInfo((i) => ({ ...i, [pick]: errText(e) })));
  }, [pick, info]);

  // Chain the jobs: install → (use own file) → start.
  useEffect(() => {
    if (job.running || job.error) return;
    const finished = () => setPast((p) => [...p, ...job.steps.filter((x) => x !== "Done" && !p.includes(x))]);
    if (phase === "install" && job.name === "install") {
      finished();
      if (useOwn) { setPhase("use"); start("use-model", () => api.useModel(own.trim())); }
      else { setPhase("start"); start("start", api.startServer); }
    } else if (phase === "use" && job.name === "use-model") {
      finished();
      // That job picked and checked the settings for the file; it reports no step of its own for it.
      setPast((p) => (p.includes("Choosing settings") ? p : [...p, "Choosing settings"]));
      setPhase("start"); start("start", api.startServer);
    } else if (phase === "start" && job.name === "start") {
      setPhase("done");
    }
  }, [job.running, job.error, job.name, job.steps, phase, useOwn, own, start]);

  const blockers = report?.checks.filter((c) => c.status === "fail" && ["gpu", "driver"].includes(c.id)) ?? [];
  const pi = pick ? info[pick] : undefined;

  const begin = () => {
    setErr(null);
    setPast([]);
    setStage("install");
    setPhase("install");
    start("install", () => api.install({ model: useOwn ? null : pick, video }));
  };

  const browse = async () => {
    const f = await openDialog({ title: "Choose a model file", multiple: false, directory: false, filters: [{ name: "Basalt model", extensions: ["basalt"] }] });
    if (typeof f === "string") setOwn(f);
  };

  const expected = ["Checking this computer", "Downloading Basalt", "Installing cuBLAS", "Setting up the Python server",
    ...(video ? ["Setting up video input"] : []), ...(useOwn ? [] : ["Downloading the model", "Choosing settings"])];

  return (
    <div className="setup">
      <div className="setup-bg"><LavaField mode={phase === "done" ? "busy" : stage === "install" ? "loading" : "idle"} heat={1}
        progress={Math.min(0.95, (past.length + job.steps.length + 1) / (expected.length + 3))} coreX={0.5} coreY={phase === "done" ? 1.02 : 0.5} size={22} /></div>
      <div className="setup-inner">
      <div className="setup-card">
        <div className="row" style={{ gap: 16 }}>
          <Mark size={40} />
          <span className="spacer" />
          <div className="stepper">
            {(["check", "model", "install"] as Stage[]).map((k, i) => {
              const order = ["check", "model", "install"].indexOf(stage);
              return (
                <span key={k} className="row" style={{ gap: 8 }}>
                  {i > 0 && <span className="line" />}
                  <span className={`s ${i === order ? "on" : i < order ? "done" : ""}`}>
                    <span className="n">{i < order ? <CheckCircle size={14} weight="bold" /> : i + 1}</span>
                    {["This PC", "Model", "Install"][i]}
                  </span>
                </span>
              );
            })}
          </div>
        </div>
        {stage === "check" && (
          <>
            <h1>Run AI models on your own GPU.</h1>
            <p className="lede">Lavalight installs the Basalt engine, picks settings for this computer and keeps it updated. First, a quick look at your hardware.</p>
            <div className="card">{report ? <CheckList checks={report.checks.filter((c) => !["engine", "model", "uv"].includes(c.id))} /> : <span className="muted row"><span className="spinner" />Checking your GPU, driver, memory and disk…</span>}</div>
            {blockers.length > 0 && <p className="notice bad">Basalt can't run on this computer until the problem above is fixed.</p>}
            <div className="row" style={{ marginTop: 22 }}>
              <button className="btn lava lg" disabled={!report || blockers.length > 0} onClick={() => setStage("model")}>Choose a model<ArrowRight size={17} weight="bold" /></button>
            </div>
          </>
        )}

        {stage === "model" && (
          <>
            <h1>Pick a model.</h1>
            <p className="lede">You can add or switch models later. Downloads resume if the connection drops.</p>
            <div className="choice" role="radiogroup">
              {models.map((m) => (
                <button key={m.id} className="choice-item" role="radio" aria-checked={!useOwn && pick === m.id} onClick={() => { setUseOwn(false); setPick(m.id); }}>
                  <span className="radio" />
                  <span>
                    <b>{m.name}</b>{m.id === rec && <span className="chip xs hot" style={{ marginLeft: 8 }}><Star size={11} weight="fill" />Best for this PC</span>}
                    <div className="muted small">
                      {m.type === "moe" ? "Mixture of experts" : "Dense"} · up to {fmtCtx(m.maxContext)} context · {m.input.join(", ")}
                    </div>
                  </span>
                  <span className="muted small">{pick === m.id && typeof pi === "object" ? fmtBytes(pi.size) : ""}</span>
                </button>
              ))}
              <button className="choice-item" role="radio" aria-checked={useOwn} onClick={() => setUseOwn(true)}>
                <span className="radio" />
                <span>
                  <b><HardDrives size={16} weight="duotone" style={{ verticalAlign: "-3px", marginRight: 6 }} />Use a model file I already have</b>
                  <div className="muted small">A .basalt file on this computer</div>
                  {useOwn && (
                    <span className="row" style={{ gap: 8, marginTop: 8 }} onClick={(e) => e.stopPropagation()}>
                      <input type="text" value={own} onChange={(e) => setOwn(e.target.value)} aria-label="Model file"
                        placeholder="Choose a .basalt file" style={{ flex: 1, minWidth: 0 }} />
                      <span role="button" tabIndex={0} className="btn" onClick={browse} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && browse()}>
                        <FolderOpen size={16} />Browse
                      </span>
                    </span>
                  )}
                </span>
                <span />
              </button>
            </div>
            <div className="toggle-line" onClick={() => setVideo(!video)}>
              <FilmStrip size={22} weight="duotone" style={{ color: "var(--ember)" }} />
              <span style={{ flex: 1 }}><b style={{ fontWeight: 620 }}>Video input</b><div className="muted small">Lets the model watch video clips. Adds FFmpeg, about 80 MB.</div></span>
              <Switch label="Video input" on={video} onChange={setVideo} />
            </div>
            {typeof pi === "string" && !useOwn && <p className="notice bad">{pi}</p>}
            <div className="row" style={{ marginTop: 22 }}>
              {!ov.version && <button className="btn ghost lg" onClick={() => setStage("check")}>Back</button>}
              <button className="btn lava lg" disabled={useOwn ? !own.trim().endsWith(".basalt") : !pick} onClick={begin}>
                Install{!useOwn && typeof pi === "object" && !pi.downloaded ? ` and download ${fmtBytes(pi.size)}` : ""}
              </button>
            </div>
          </>
        )}

        {stage === "install" && (
          <>
            <h1>{phase === "done" ? "Ready." : job.error ? "Install stopped." : "Setting up."}</h1>
            <p className="lede">
              {phase === "done" ? "The model is loaded and serving on this computer." :
                job.error ? "Nothing is lost: run it again and it continues where it stopped." :
                "Every download is checked against its published signature or checksum."}
            </p>
            <div className="card">
              <JobView before={past} expected={[...expected, ...(useOwn ? ["Choosing settings"] : []), "Loading the model"]} />
            </div>
            <div className="row" style={{ marginTop: 22 }}>
              {phase === "done" && (
                <button className="btn lava lg" disabled={opening} onClick={() => { setOpening(true); onDone().catch(() => setOpening(false)); }}>
                  {opening ? <><span className="spinner" />Opening…</> : <>Open Lavalight<ArrowRight size={17} weight="bold" /></>}
                </button>
              )}
              {job.error && <button className="btn primary lg" onClick={begin}>Try again</button>}
              {job.error && <button className="btn ghost lg" onClick={() => setStage("model")}>Change model</button>}
            </div>
          </>
        )}
        {err && <p className="notice bad">{err}</p>}
      </div>
      </div>
    </div>
  );
}
