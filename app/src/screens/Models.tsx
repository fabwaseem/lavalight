import { useEffect, useState } from "react";
import { CheckCircle, CloudArrowDown, FolderOpen, Trash } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, fileName, fmtBytes, fmtCtx, type Model, type PackInfo } from "../api";
import { JobView, useJob } from "../job";

/** Two letters for the model's hexagon: "Qwen4-35B-A3B" → "Q4", "Gemma-4-12B" → "G4". */
function mono(name: string) {
  const m = name.match(/^([A-Za-z])[A-Za-z]*[-\s]?(\d)/);
  return m ? `${m[1].toUpperCase()}${m[2]}` : name.slice(0, 2).toUpperCase();
}

export default function Models({ ov, toast, refresh }: Shared) {
  const { job, start } = useJob();
  const [models, setModels] = useState<Model[] | null>(null);
  const [info, setInfo] = useState<Record<string, PackInfo | string>>({});
  const [err, setErr] = useState<string | null>(null);
  const current = ov.settings?.model ?? "";

  useEffect(() => { api.catalog().then(setModels).catch((e) => setErr(errText(e))); }, []);
  useEffect(() => {
    if (!models) return;
    for (const m of models.filter((m) => m.pack)) {
      api.packInfo(m.id).then((p) => setInfo((i) => ({ ...i, [m.id]: p }))).catch((e) => setInfo((i) => ({ ...i, [m.id]: errText(e) })));
    }
  }, [models, job.endCount]);

  const same = (a: string, b: string) => a.replace(/\\/g, "/").toLowerCase() === b.replace(/\\/g, "/").toLowerCase();
  const known = (f: string) => Object.values(info).some((p) => typeof p === "object" && same(p.file, f));
  const others = [...ov.installedModels, ...(current && !ov.installedModels.some((f) => same(f, current)) ? [current] : [])].filter((f) => !known(f));
  const showJob = job.name === "pull" || job.name === "use-model";

  const del = async (file: string) => {
    if (!confirm(`Delete ${fileName(file)}? You can download it again later.`)) return;
    try { await api.deleteModel(file); toast("Deleted"); refresh(); setInfo({}); setModels((m) => (m ? [...m] : m)); }
    catch (e) { toast(errText(e), true); }
  };

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Models</h1>
          <p>The models Basalt runs on this computer. Downloads resume where they stopped and are checked against Hugging Face's checksums.</p>
        </div>
        <span className="spacer" />
        <button className="btn sm" onClick={() => api.openFolder("models")}><FolderOpen size={16} />Models folder</button>
      </div>
      {showJob && (job.running || job.error) && <div className="card" style={{ marginBottom: 14 }}><JobView /></div>}
      {err && <p className="notice bad">{err}</p>}

      {others.length > 0 && (
        <>
          <div className="label" style={{ margin: "0 0 10px" }}>On this computer</div>
          <div className="mlist" style={{ marginBottom: 26 }}>
            {others.map((f) => {
              const inUse = same(f, current);
              return (
                <div key={f} className={`mrow ${inUse ? "current" : ""}`} style={{ gridTemplateColumns: "40px minmax(0,1fr) 180px" }}>
                  <div className="hexmono">{mono(fileName(f))}</div>
                  <div style={{ minWidth: 0 }}>
                    <div className="name">{fileName(f).replace(/\.basalt$/, "")}</div>
                    <div className="faint small mono" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11.5 }}>{f}</div>
                  </div>
                  <div className="actions">
                    {inUse ? <span className="chip hot"><CheckCircle size={14} weight="fill" />In use</span>
                      : <button className="btn sm" disabled={job.running} onClick={() => start("use-model", () => api.useModel(f))}>Use</button>}
                  </div>
                </div>
              );
            })}
          </div>
        </>
      )}

      <div className="label" style={{ margin: "0 0 10px" }}>Catalog</div>
      <div className="mlist">
        <div className="mrow head"><span /><span>Model</span><span>Context</span><span>Input</span><span>Size</span><span /></div>
        {!models && !err && <div className="card faint small">Loading the catalog…</div>}
        {models?.map((m) => {
          const p = info[m.id];
          const pi = typeof p === "object" ? p : null;
          const inUse = !!pi && same(pi.file, current);
          return (
            <div key={m.id} className={`mrow ${inUse ? "current" : ""}`}>
              <div className="hexmono">{mono(m.name)}</div>
              <div style={{ minWidth: 0 }}>
                <div className="name">{m.name}</div>
                <div className="faint small">{m.type === "moe" ? "Mixture of experts" : "Dense"}{m.expertsInRam ? ", experts in RAM" : ""}</div>
              </div>
              <div className="ctx">{fmtCtx(m.maxContext)}</div>
              <div className="tags">{m.input.map((i) => <span key={i} className="chip xs">{i}</span>)}</div>
              <div className="muted small">{!m.pack ? "Not published" : pi ? fmtBytes(pi.size) : typeof p === "string" ? "Unavailable" : <span className="spinner" style={{ display: "inline-block" }} />}</div>
              <div className="actions">
                {inUse ? <span className="chip hot"><CheckCircle size={14} weight="fill" />In use</span> :
                  pi?.downloaded ? (
                    <>
                      <button className="btn sm ghost icon danger" aria-label={`Delete ${m.name}`} title="Delete" onClick={() => del(pi.file)}><Trash size={16} /></button>
                      <button className="btn sm" disabled={job.running} onClick={() => start("use-model", () => api.useModel(pi.file))}>Use</button>
                    </>
                  ) : pi ? (
                    <button className="btn sm" disabled={job.running} onClick={() => start("pull", () => api.pull(m.id))}>
                      <CloudArrowDown size={16} />{pi.partial > 0 ? `Resume ${Math.round((100 * pi.partial) / pi.size)}%` : "Download"}
                    </button>
                  ) : null}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
