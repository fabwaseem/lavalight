import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowCounterClockwise, ArrowSquareOut, GithubLogo, Globe, Heart, CheckCircle, CloudArrowDown, FolderOpen, Info, SealCheck, WarningCircle, XCircle } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api, errText, type Check, type Report, type UpdateInfo } from "../api";
import { JobView, useJob } from "../job";
import { CREDITS } from "../credits";
import { Mark } from "../icons";
import { AppUpdateCard } from "../appUpdate";

export function CheckList({ checks }: { checks: Check[] }) {
  return (
    <div className="checks">
      {checks.map((c, i) => (
        <div className="check-row" key={c.id + i}>
          <span className={`st-${c.status}`} aria-label={c.status}>
            {c.status === "ok" ? <CheckCircle size={19} weight="fill" /> : c.status === "fail" ? <XCircle size={19} weight="fill" /> : <WarningCircle size={19} weight="fill" />}
          </span>
          <strong style={{ fontWeight: 620 }}>{c.title}</strong>
          <span className="muted">{c.detail}</span>
          {c.fix && c.status !== "ok" && <span className="fix">{c.fix}</span>}
        </div>
      ))}
    </div>
  );
}

export default function System({ ov, toast }: Shared) {
  const { job, start } = useJob();
  const [report, setReport] = useState<Report | null>(null);
  const [upd, setUpd] = useState<UpdateInfo | null>(null);
  const [updErr, setUpdErr] = useState<string | null>(null);

  const checkUpdates = () => { setUpdErr(null); api.updateCheck().then(setUpd).catch((e) => setUpdErr(errText(e))); };
  useEffect(() => { api.doctor().then(setReport); checkUpdates(); }, [job.endCount]);

  return (
    <div className="page">
      <div className="page-head">
        <div><h1>System & updates</h1><p>Basalt {ov.version} · Lavalight {ov.appVersion}</p></div>
      </div>

      <AppUpdateCard toast={toast} />

      <div className="card" style={{ marginTop: 14 }}>
        <div className="row" style={{ gap: 18, alignItems: "center" }}>
          <div style={{ width: 52, height: 52, borderRadius: 14, display: "grid", placeItems: "center", background: upd?.available ? "var(--lava)" : "var(--surface-3)", color: upd?.available ? "#1a0d06" : "var(--ok)" }}>
            {upd?.available ? <CloudArrowDown size={26} weight="duotone" /> : <SealCheck size={26} weight="duotone" />}
          </div>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontFamily: "var(--f-display)", fontWeight: 740, fontSize: 21, fontStretch: "110%", letterSpacing: "-0.015em" }}>
              {upd ? (upd.available ? `Basalt ${upd.latest} is available` : `Basalt ${upd.current ?? ""} is up to date`) : updErr ? "Couldn't check for updates" : "Checking for updates…"}
            </div>
            <div className="muted small">
              {upd ? <>Installed {upd.current ?? "none"}{upd.previous ? ` · ${upd.previous} kept for rollback` : ""}</> : updErr}
            </div>
          </div>
          {upd && <button className="btn sm ghost" onClick={() => openUrl(upd.notesUrl)}>Release notes<ArrowSquareOut size={14} /></button>}
          {upd?.previous && <button className="btn sm" disabled={job.running} onClick={() => start("update", api.rollback)}><ArrowCounterClockwise size={15} />Go back to {upd.previous}</button>}
          {upd?.available && <button className="btn sm lava" disabled={job.running} onClick={() => start("update", api.update)}>Update now</button>}
          {updErr && <button className="btn sm" onClick={checkUpdates}>Try again</button>}
        </div>
        <div className="notice" style={{ marginTop: 16 }}>
          <Info size={17} weight="duotone" />
          Updates install beside the current version and switch over only after Basalt's own checks pass. If the new version fails to start, the old one comes back.
        </div>
        {job.name === "update" && (job.running || job.error || job.steps.length > 0) && <div style={{ marginTop: 14 }}><JobView /></div>}
      </div>

      <h2 className="section-title">This computer</h2>
      <div className="card">{report ? <CheckList checks={report.checks} /> : <span className="muted"><span className="spinner" style={{ display: "inline-block", marginRight: 10, verticalAlign: "-3px" }} />Checking…</span>}</div>

      <h2 className="section-title">Files</h2>
      <div className="card row">
        <span className="mono small muted" style={{ userSelect: "text" }}>{ov.root}</span>
        <span className="spacer" />
        <button className="btn sm" onClick={() => api.openFolder("root").catch((e) => toast(errText(e), true))}><FolderOpen size={15} />Open folder</button>
      </div>

      {/* Required attribution: keep in every copy and fork. See NOTICE and AGENTS.md. */}
      <h2 className="section-title">About</h2>
      <div className="card credits">
        <div className="credits-main">
          <Mark size={44} glow />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="credits-name">Lavalight <span>{ov.appVersion}</span></div>
            <div className="muted small">
              Made by{" "}
              <a href={CREDITS.authorUrl} onClick={(e) => { e.preventDefault(); openUrl(CREDITS.authorUrl); }}>{CREDITS.author}</a>
            </div>
          </div>
          <button className="btn sm ghost" onClick={() => openUrl(CREDITS.authorUrl)}><Globe size={15} />fabwaseem.com</button>
          <button className="btn sm ghost" onClick={() => openUrl(CREDITS.repoUrl)}><GithubLogo size={15} />Source</button>
        </div>
        <button className="sponsor" onClick={() => openUrl(CREDITS.sponsorUrl)}>
          <Heart size={18} weight="fill" className="sponsor-heart" />
          <span style={{ flex: 1, minWidth: 0 }}>
            <span className="sponsor-label">Sponsored by <b>{CREDITS.sponsor}</b></span>
            <span className="muted small">{CREDITS.sponsorBlurb}</span>
          </span>
          <span className="sponsor-link">reelspan.com<ArrowSquareOut size={14} /></span>
        </button>
      </div>

      <p className="faint small" style={{ marginTop: 18, maxWidth: "70ch" }}>
        Lavalight is an unofficial companion app and is not affiliated with the Basalt authors. Basalt is MIT licensed:{" "}
        <a href="#" onClick={(e) => { e.preventDefault(); openUrl("https://github.com/jesdga95/basalt"); }}>github.com/jesdga95/basalt</a>
      </p>
    </div>
  );
}
