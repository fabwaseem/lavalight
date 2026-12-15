import { useEffect, useState } from "react";
import { CheckCircle, Lightning } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, type Integration } from "../api";
import { CopyButton, Switch } from "../ui";

const GLYPH: Record<string, string> = { opencode: "OC", "claude-code": "CC", openhands: "OH", continue: "Co", aider: "Ai", openwebui: "OW", python: "Py" };

export default function Connect({ toast }: Shared) {
  const [list, setList] = useState<Integration[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [makeDefault, setMakeDefault] = useState(true);
  const [busy, setBusy] = useState(false);
  const load = () => api.integrations().then(setList).catch((e) => setErr(errText(e)));
  useEffect(() => { load(); }, []);

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Connect apps</h1>
          <p>Point coding agents and chat apps at the model on this computer. Requests never leave your machine.</p>
        </div>
      </div>
      {err && <p className="notice bad">{err}</p>}
      <div className="integ-grid">
        {list?.map((i) => (
          <section key={i.id} className={`card integ ${i.automatic ? "wide" : ""}`}>
            <div className="integ-head">
              <div className="hexmono" style={i.automatic ? { background: "var(--lava)", color: "#1a0d06" } : undefined}>{GLYPH[i.id] ?? i.name.slice(0, 2)}</div>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div className="row" style={{ gap: 8 }}>
                  <h3>{i.name}</h3>
                  {i.connected && <span className="chip xs ok"><CheckCircle size={12} weight="fill" />Connected</span>}
                  {i.automatic && <span className="chip xs hot"><Lightning size={12} weight="fill" />One click</span>}
                </div>
                <div className="muted small">{i.blurb} {i.automatic ? "Your config is backed up first." : <>Paste into <span className="mono" style={{ fontSize: 12 }}>{i.where}</span>.</>}</div>
              </div>
            </div>
            {i.automatic && (
              <div className="row" style={{ gap: 14 }}>
                <label className="row small" style={{ gap: 10, cursor: "pointer" }} onClick={() => setMakeDefault(!makeDefault)}>
                  <Switch label="Make it the default model" on={makeDefault} onChange={setMakeDefault} />Make it the default model
                </label>
                <span className="spacer" />
                <button className="btn primary" disabled={busy} onClick={async () => {
                  setBusy(true);
                  try { toast(await api.connect(i.id, makeDefault)); load(); } catch (e) { toast(errText(e), true); } finally { setBusy(false); }
                }}>{i.connected ? `Update ${i.name}` : `Set up ${i.name}`}</button>
              </div>
            )}
            <div className="snippet">
              <pre><code>{i.snippet}</code></pre>
              <CopyButton text={i.snippet} onCopied={() => toast("Copied")} />
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
