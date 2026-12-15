// Long jobs (install, downloads, updates, restarts) run in Rust and report here; any screen can show them.
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText, fmtBytes, onJob, onJobEnd } from "./api";
import { CaretDown, CheckCircle, XCircle } from "@phosphor-icons/react";

/** `base` is the byte count at time `t`, the start of the current rate window. */
interface Dl { done: number; total: number; rate: number; t: number; base: number }
export interface JobState {
  name: string | null;
  steps: string[];
  lines: string[];
  warnings: string[];
  downloads: Record<string, Dl>;
  running: boolean;
  error: string | null;
  /** Increments each time a job finishes, so screens can refresh. */
  endCount: number;
}

const empty: JobState = { name: null, steps: [], lines: [], warnings: [], downloads: {}, running: false, error: null, endCount: 0 };

interface Ctx { job: JobState; start: (name: string, call: () => Promise<void>) => Promise<boolean>; clear: () => void }
const JobCtx = createContext<Ctx>({ job: empty, start: async () => false, clear: () => {} });
export const useJob = () => useContext(JobCtx);

export function JobProvider({ children }: { children: ReactNode }) {
  const [job, setJob] = useState<JobState>(empty);
  const ref = useRef(job);
  ref.current = job;

  useEffect(() => {
    const subs = [
      onJob(({ job: name, event: e }) =>
        setJob((j) => {
          const n = { ...j, name, running: true };
          if (e.kind === "step") n.steps = [...j.steps, e.text];
          else if (e.kind === "info") n.lines = [...j.lines.slice(-300), e.text];
          else if (e.kind === "warn") { n.warnings = [...j.warnings, e.text]; n.lines = [...j.lines, "! " + e.text]; }
          else if (e.kind === "download") {
            const prev = j.downloads[e.label];
            const now = performance.now();
            // Rate over windows of at least 400 ms, measured from the window's own start, then smoothed.
            // A resumed download jumps back to its offset: start a fresh window instead of counting the jump.
            if (!prev || e.done < prev.base) {
              n.downloads = { ...j.downloads, [e.label]: { done: e.done, total: e.total, rate: prev?.rate ?? 0, t: now, base: e.done } };
            } else if (now - prev.t < 400) {
              n.downloads = { ...j.downloads, [e.label]: { ...prev, done: e.done, total: e.total } };
            } else {
              const sample = ((e.done - prev.base) / (now - prev.t)) * 1000;
              const rate = prev.rate > 0 ? prev.rate * 0.6 + sample * 0.4 : sample;
              n.downloads = { ...j.downloads, [e.label]: { done: e.done, total: e.total, rate, t: now, base: e.done } };
            }
          } else if (e.kind === "downloadDone") {
            const d = { ...j.downloads };
            delete d[e.label];
            n.downloads = d;
          }
          return n;
        }),
      ),
      onJobEnd((e) => setJob((j) => ({ ...j, name: e.job, running: false, error: e.ok ? null : e.error, downloads: {}, endCount: j.endCount + 1 }))),
    ];
    // A job may already be running when the window opens (e.g. started from the tray).
    api.currentJob().then((name) => name && setJob((j) => ({ ...j, name, running: true })));
    return () => subs.forEach((s) => s.then((u) => u()));
  }, []);

  const start = async (name: string, call: () => Promise<void>) => {
    setJob((j) => ({ ...empty, endCount: j.endCount, name, running: true }));
    try {
      await call();
      return true;
    } catch (e) {
      setJob((j) => ({ ...j, running: false, error: errText(e) }));
      return false;
    }
  };
  const clear = () => setJob((j) => ({ ...empty, endCount: j.endCount }));
  return <JobCtx.Provider value={{ job, start, clear }}>{children}</JobCtx.Provider>;
}

function eta(d: Dl): string {
  if (!d.total || d.rate <= 0) return "";
  const s = (d.total - d.done) / d.rate;
  if (s < 90) return `${Math.max(1, Math.round(s))} s left`;
  if (s < 5400) return `${Math.round(s / 60)} min left`;
  return `${(s / 3600).toFixed(1)} h left`;
}

/** The steps of the current job, its downloads and the tail of its output. */
export function JobView({ expected, before = [], showLog = true }: {
  expected?: string[];
  /** Steps finished by earlier jobs in a chain (install → use model → start), shown done above this job's. */
  before?: string[];
  showLog?: boolean;
}) {
  const { job } = useJob();
  const done = job.steps.filter((s) => s !== "Done" && !before.includes(s));
  // Steps seen so far, then the expected ones still to come (matched by name, so extra steps never shift them).
  const rows = [
    ...before.map((label) => ({ label, state: "done" })),
    ...done.map((label, i) => ({
      label,
      state: i < done.length - 1 ? "done" : job.running ? "now" : job.error ? "fail" : "done",
    })),
  ];
  for (const label of expected ?? []) if (!rows.some((r) => r.label === label)) rows.push({ label, state: "todo" });
  const logRef = useRef<HTMLDivElement>(null);
  const [details, setDetails] = useState(false);
  useEffect(() => { logRef.current?.scrollTo(0, logRef.current.scrollHeight); }, [job.lines.length, details]);
  // The newest "retrying / kept going" note, shown quietly under a download so a slow link doesn't look frozen.
  const hint = job.running && Object.keys(job.downloads).length > 0 ? job.warnings[job.warnings.length - 1] : undefined;

  return (
    <div className="job" aria-live="polite">
      {rows.map((r) => (
        <div key={r.label}>
          <div className={`job-step ${r.state}`}>
            <span className="tick">{r.state === "done" ? <CheckCircle size={19} weight="fill" /> : r.state === "now" ? <span className="spinner" /> : r.state === "fail" ? <XCircle size={19} weight="fill" /> : <span className="todo-dot" />}</span>
            {r.label}
          </div>
          {r.state === "now" && Object.entries(job.downloads).map(([label, d]) => (
            <div className="dl" key={label}>
              <div className="row"><span>{label}</span><span className="spacer" /><span className="muted mono" style={{ fontSize: 11.5 }}>{fmtBytes(d.done)}{d.total ? ` of ${fmtBytes(d.total)}` : ""} · {fmtBytes(d.rate)}/s {eta(d) && `· ${eta(d)}`}</span></div>
              <div className="progress"><i style={{ width: d.total ? `${(100 * d.done) / d.total}%` : "0%" }} /></div>
            </div>
          ))}
        </div>
      ))}
      {hint && <div className="job-hint">{hint.replace(/^[^:]+: /, "")}</div>}
      {job.error && <div className="notice bad job-err"><XCircle size={17} weight="fill" />{job.error}</div>}
      {showLog && job.lines.length > 0 && (
        <>
          <button className={`details-toggle ${details ? "open" : ""}`} onClick={() => setDetails(!details)} aria-expanded={details}>
            <CaretDown size={13} weight="bold" />{details ? "Hide details" : "Show details"}
          </button>
          {details && <div className="joblog" ref={logRef}>{job.lines.slice(-60).join("\n")}</div>}
        </>
      )}
    </div>
  );
}
