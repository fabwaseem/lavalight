// Typed bindings to the Rust commands in src-tauri/src/lib.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type CheckStatus = "ok" | "note" | "fail";
export interface Check { id: string; title: string; status: CheckStatus; detail: string; fix: string | null }
export interface Gpu {
  index: number; name: string; computeCap: string; driver: string;
  vramMib: number; freeMib: number; usedMib: number; utilPct: number;
}
export interface Report { checks: Check[]; gpus: Gpu[]; ramTotalGib: number; ramAvailGib: number; diskFreeGib: number | null }

export interface Settings {
  model: string; alias: string; kv: string | null; maxContext: number; pleIo: string | null;
  vision: string | null; idleUnload: number | null; gpu: string | null; host: string; port: number;
}
export interface Caps { family: string; kv: string[]; kvDefault: string; ngram: boolean; vision: boolean; maxContext: number }
export interface ServerStatus {
  running: boolean; ready: boolean; loading: boolean; loadPercent: number | null; loadMessage: string | null;
  pids: number[]; url: string; port: number; model: string | null;
  activity: { busy: boolean; phase: string | null; generated: number; promptTokens: number; tokPerS: number | null } | null;
}
export interface Overview {
  root: string; version: string | null; previous: string | null; settings: Settings | null; caps: Caps | null;
  server: ServerStatus; installedModels: string[]; appVersion: string;
}
export interface Live { gpus: Gpu[]; ramTotalGib: number; ramAvailGib: number; server: ServerStatus }
export interface Model {
  id: string; name: string; type: string; maxContext: number; input: string[]; expertsInRam: boolean; pack: string | null;
}
export interface PackInfo { file: string; size: number; downloaded: boolean; partial: number }
export interface Integration {
  id: string; name: string; blurb: string; automatic: boolean; connected: boolean;
  snippet: string; snippetLang: string; where: string;
}
export interface UpdateInfo { current: string | null; previous: string | null; latest: string; available: boolean; notesUrl: string }
export interface Prefs { startOnLaunch: boolean; stopOnQuit: boolean; closeToTray: boolean; autoUpdate: boolean }
export type AppUpdatePhase = "idle" | "checking" | "upToDate" | "available" | "downloading" | "ready" | "installing" | "error";
export interface AppUpdate {
  phase: AppUpdatePhase; current: string; version: string | null; notes: string | null; date: string | null;
  downloaded: number; total: number | null; error: string | null; checkedAt: number | null; canInstall: boolean; releasesUrl: string;
}
export interface ChatStats {
  promptTokens: number; completionTokens: number; ttftMs: number; totalMs: number; tokPerS: number;
  stopped: boolean; finishReason: string | null;
}
export interface BenchResult { name: string; tokPerS: number; ttftMs: number; tokens: number }
export type Delta = { kind: "content"; text: string } | { kind: "reasoning"; text: string };
export type ChatMessage = { role: "system" | "user" | "assistant"; content: unknown };
export interface ChatRequest { messages: ChatMessage[]; temperature?: number | null; maxTokens?: number | null; reasoningEffort?: string | null }
export interface InstallOptions { version?: string | null; model?: string | null; video: boolean }

export type JobEventBody =
  | { kind: "step"; text: string }
  | { kind: "info"; text: string }
  | { kind: "warn"; text: string }
  | { kind: "download"; label: string; done: number; total: number }
  | { kind: "downloadDone"; label: string };
export interface JobEvent { job: string; event: JobEventBody }
export interface JobEnd { job: string; ok: boolean; error: string | null }

export const api = {
  overview: () => invoke<Overview>("overview"),
  doctor: () => invoke<Report>("run_doctor"),
  live: () => invoke<Live>("live"),
  currentJob: () => invoke<string | null>("current_job"),
  install: (opts: InstallOptions) => invoke<void>("start_install", { opts }),
  catalog: () => invoke<Model[]>("catalog"),
  packInfo: (id: string) => invoke<PackInfo>("pack_info", { id }),
  pull: (id: string) => invoke<void>("start_pull", { id }),
  useModel: (file: string) => invoke<void>("start_use_model", { file }),
  deleteModel: (file: string) => invoke<void>("delete_model", { file }),
  startServer: () => invoke<void>("start_server"),
  stopServer: () => invoke<void>("stop_server"),
  restartServer: () => invoke<void>("restart_server"),
  serverLog: (lines: number) => invoke<string>("server_log", { lines }),
  checkSettings: (settings: Settings) => invoke<[boolean, string]>("check_settings", { settings }),
  saveSettings: (settings: Settings) => invoke<void>("start_save_settings", { settings }),
  getPrefs: () => invoke<Prefs>("get_prefs"),
  setPrefs: (prefs: Prefs) => invoke<void>("set_prefs", { prefs }),
  chat: (id: string, req: ChatRequest) => invoke<ChatStats>("chat_send", { id, req }),
  chatStop: () => invoke<void>("chat_stop"),
  bench: () => invoke<BenchResult[]>("bench"),
  integrations: () => invoke<Integration[]>("integrations"),
  connect: (id: string, makeDefault: boolean) => invoke<string>("connect_apply", { id, makeDefault }),
  updateCheck: () => invoke<UpdateInfo>("update_check"),
  update: () => invoke<void>("start_update"),
  rollback: () => invoke<void>("start_rollback"),
  appUpdateStatus: () => invoke<AppUpdate>("app_update_status"),
  appUpdateCheck: () => invoke<AppUpdate>("app_update_check"),
  appUpdateDownload: () => invoke<AppUpdate>("app_update_download"),
  appUpdateInstall: () => invoke<void>("app_update_install"),
  openFolder: (which: "root" | "models" | "logs") => invoke<void>("open_folder", { which }),
  quit: () => invoke<void>("quit"),
};

export const onAppUpdate = (f: (u: AppUpdate) => void): Promise<UnlistenFn> => listen<AppUpdate>("app-update", (e) => f(e.payload));
export const onJob = (f: (e: JobEvent) => void): Promise<UnlistenFn> => listen<JobEvent>("job", (e) => f(e.payload));
export const onJobEnd = (f: (e: JobEnd) => void): Promise<UnlistenFn> => listen<JobEnd>("job-end", (e) => f(e.payload));
export const onChat = (f: (e: { id: string; delta: Delta }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; delta: Delta }>("chat", (e) => f(e.payload));

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

export function fmtBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)} MB`;
  return `${(n / 1e3).toFixed(0)} KB`;
}

export function fmtCtx(n: number): string {
  return n >= 1024 * 1024 ? `${n / (1024 * 1024)}M` : `${Math.round(n / 1024)}K`;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
