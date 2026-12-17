import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

export type Mode = "backup" | "restore" | "rollback";
export interface TransferRequest {
  mode: Mode;
  source?: string;
  destination?: string;
  previous?: string;
  preferences: boolean;
  token?: string;
}
export interface Plan {
  token: string;
  source: string;
  target: string;
  date: string;
  counts: number[];
  files: number;
  bytes: number;
  available: number;
  local_bytes: number;
  local_available: number;
  missing: string[];
  unregistered: string[];
  enough: boolean;
}
interface Boot {
  history: { id: string; date: string }[];
  notice: string | null;
  restored: boolean;
  switching: boolean;
  ready: boolean;
  busy: boolean;
  slot: string;
  views: (number | null)[] | null;
}
type Stage = "prepare" | "inventory" | "records" | "verify" | "copy" | "finish";
export interface Progress { stage: Stage; done: number; total: number }
interface Transfer {
  running?: Mode;
  cancelling?: boolean;
  ready?: boolean;
  progress?: Progress;
  result?: Plan;
  error?: string;
  cancelled?: boolean;
  switched?: boolean;
}

let current: Transfer = {};
const listeners = new Set<() => void>();
function publish(next: Transfer) {
  current = next;
  listeners.forEach(fn => fn());
}
function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}
export function useTransfer() {
  return useSyncExternalStore(subscribe, () => current);
}
export let boot: Boot;
const views = [
  ["patreonbox-media-size", 80, 400],
  ["patreonbox-favorites-size", 80, 400],
  ["patreonbox-gallery-rowh", 120, 380],
  ["patreonbox-downloads-monitor-open", 0, 1],
] as const;

export function libraryStorageKey(key: string) {
  return boot?.restored ? key + "." + boot.slot : key;
}

function viewPreferences() {
  return views.map(([key, min, max]) => {
    const raw = localStorage.getItem(libraryStorageKey(key));
    const n = Number(raw);
    return raw !== null && Number.isInteger(n) && n >= min && n <= max ? n : null;
  });
}

export async function loadLibraryStatus() {
  boot = await invoke<Boot>("library_status");
  if (boot.views) views.forEach(([key, min, max], i) => {
    const n = boot.views?.[i];
    if (n != null && n >= min && n <= max) localStorage.setItem(libraryStorageKey(key), String(n));
  });
  if (boot.ready) publish({ ready: true });
  else if (boot.busy) publish({ running: "restore" });
  else if (boot.notice) publish({ error: boot.notice });
  else if (boot.switching) publish({ switched: true });
}
export const readOnly = () => !!(current.running || current.ready);
export function updateProgress(progress: Progress) {
  if (current.running) publish({ ...current, progress });
}
export async function transfer(request: TransferRequest) {
  if (readOnly()) return;
  publish({ running: request.mode });
  try {
    const result = await invoke<Plan>("run_library_transfer", { request: { ...request, view_preferences: viewPreferences() } });
    publish({ result, ready: request.mode !== "backup" });
  } catch (e) {
    publish(String(e) === "CANCELLED" ? { cancelled: true } : { error: String(e) });
  }
}
export function dismissTransfer() { if (!readOnly()) publish({}); }
export async function cancelTransfer() {
  if (!current.running) return;
  publish({ ...current, cancelling: true });
  await invoke("cancel_library_transfer");
}
export async function restartLibrary() {
  try { await invoke("restart_library"); }
  catch (e) { publish({ ...current, error: String(e) }); }
}
