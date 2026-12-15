import { useEffect, useMemo, useRef, useState } from "react";
import { Copy, FolderOpen } from "@phosphor-icons/react";
import type { Shared } from "../App";
import { api } from "../api";
import { Switch } from "../ui";

/** Tint a log line by what it says, so problems stand out in a long tail. */
function kind(line: string) {
  const l = line.toLowerCase();
  if (/\b(error|failed|fatal|panic|exception)\b/.test(l)) return "e";
  if (/\b(warn|warning)\b/.test(l)) return "w";
  if (/\b(ready|loaded|listening)\b/.test(l)) return "k";
  if (/^\s*(info|debug)\b/.test(l)) return "d";
  return "";
}

export default function Logs({ toast }: Shared) {
  const [text, setText] = useState("");
  const [follow, setFollow] = useState(true);
  const box = useRef<HTMLPreElement>(null);

  useEffect(() => {
    let alive = true;
    const tick = () => api.serverLog(400).then((t) => alive && setText(t)).catch(() => {});
    tick();
    const t = setInterval(tick, 1500);
    return () => { alive = false; clearInterval(t); };
  }, []);
  useEffect(() => { if (follow) box.current?.scrollTo(0, box.current.scrollHeight); }, [text, follow]);
  const lines = useMemo(() => text.split("\n"), [text]);

  return (
    <div className="page" style={{ maxWidth: "none", paddingBottom: 24 }}>
      <div className="page-head">
        <div><h1>Server log</h1><p>The last 400 lines from Basalt, live.</p></div>
        <span className="spacer" />
        <label className="row small" style={{ gap: 9, cursor: "pointer" }} onClick={() => setFollow(!follow)}><Switch label="Follow" on={follow} onChange={setFollow} />Follow</label>
        <button className="btn sm" onClick={() => navigator.clipboard.writeText(text).then(() => toast("Log copied"))}><Copy size={15} />Copy</button>
        <button className="btn sm" onClick={() => api.openFolder("logs")}><FolderOpen size={15} />Open folder</button>
      </div>
      <pre className="log" ref={box} onScroll={(e) => {
        const el = e.currentTarget;
        setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < 30);
      }}>
        {text ? lines.map((l, i) => <span key={i} className={kind(l)}>{l}{"\n"}</span>) : "Nothing yet. The log fills in when the server starts."}
      </pre>
    </div>
  );
}
