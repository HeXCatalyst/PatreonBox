import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { getDb, readingCondition, type ReadFilter } from "../../lib/db";
import { readOnly } from "../../lib/libraryTransfer";
import type { Post } from "../../types/db";

export type ReadingTab = "history" | "reading" | "read" | "pending" | "unread";
export interface Position {
  asset_id: string | null;
  image_number: number;
  image_count: number;
  scroll_percent: number;
}
export interface ReadingRow extends Position {
  id: string;
  creator_id: string;
  creator_name: string;
  title: string;
  visited_at: number | null;
  progress_at: number | null;
  read_state: Post["read_state"];
}
export const PAGE = 40;
export const noPosition: Position = { asset_id: null, image_number: 0, image_count: 0, scroll_percent: 0 };
export const statusOf = (row: Pick<ReadingRow, "read_state" | "progress_at">) =>
  row.read_state !== "unread" ? "read" : row.progress_at ? "reading" : "unread";
export const hint = (p: Position) =>
  p.asset_id ? `${p.image_number}/${p.image_count}` : `${p.scroll_percent}%`;
export const statusFilters: ReadFilter[] = ["all", "pending", "unread", "reading", "read"];

type Action =
  | ({ kind: "visit"; post_id: string; finished: boolean } & Position)
  | { kind: "mark"; post_id: string; read: boolean }
  | { kind: "mark_creator"; creator_id: string; read: boolean }
  | { kind: "clear" | "prune" }
  | { kind: "forget"; post_id: string };

// Serialize visits, manual changes and deletion. Opening history waits for
// already-dispatched visits even if the reader was unmounted in the meantime.
let writes = Promise.resolve();
const listeners = new Set<() => void>();
let revision = 0;
function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
export const useReadingRevision = () => useSyncExternalStore(subscribe, () => revision);
const manualBatches = new Set<(creator: string) => void>();
export function listenForBulkMark(fn: (creator: string) => void) {
  manualBatches.add(fn);
  return () => {
    manualBatches.delete(fn);
  };
}
export function refreshAfterWrites() {
  void writes.then(refreshReading);
}
function refreshReading() {
  revision++;
  listeners.forEach((fn) => fn());
}
export function updateReading(action: Action, refresh = true) {
  const next = writes.then(async () => {
    if (readOnly()) throw new Error("Library read-only");
    await invoke("update_reading", { action });
    if (action.kind === "mark_creator") manualBatches.forEach((fn) => fn(action.creator_id));
    if (refresh) refreshReading();
  });
  writes = next.catch(() => {});
  return next;
}

const sources = ` FROM posts p JOIN creators c ON c.id=p.creator_id LEFT JOIN reading_activity r ON r.post_id=p.id`;
const projection =
  `SELECT p.id,p.creator_id,p.title,p.read_state,c.name AS creator_name,
  r.visited_at,r.progress_at,r.asset_id,COALESCE(r.image_number,0) AS image_number,
  COALESCE(r.image_count,0) AS image_count,COALESCE(r.scroll_percent,0) AS scroll_percent` + sources;

export async function readingFor(id: string) {
  await writes;
  const db = await getDb();
  return (await db.select<ReadingRow[]>(projection + " WHERE p.id=?", [id]))[0];
}
function readingScope(creator: string, search: string) {
  const args: string[] = [];
  let sql = " WHERE 1=1";
  if (creator) {
    sql += " AND p.creator_id=?";
    args.push(creator);
  }
  if (search.trim()) {
    sql += " AND (instr(lower(p.title),lower(?)) OR instr(lower(c.name),lower(?)))";
    args.push(search.trim(), search.trim());
  }
  return { sql, args };
}

export type ReadingCounts = Record<ReadingTab, number>;

// Count across all matches, independent of the active tab and loaded page.
export async function getReadingCounts(creator: string, search: string) {
  await writes;
  const db = await getDb();
  const { sql, args } = readingScope(creator, search);
  const [counts] = await db.select<ReadingCounts[]>(
    `SELECT COUNT(r.visited_at) AS history,
       COUNT(CASE WHEN p.read_state='read' THEN 1 END) AS read,
       COUNT(CASE WHEN p.read_state='unread' THEN 1 END) AS pending,
       COUNT(CASE WHEN p.read_state='unread' AND r.progress_at IS NULL THEN 1 END) AS unread,
       COUNT(CASE WHEN p.read_state='unread' AND r.progress_at IS NOT NULL THEN 1 END) AS reading` +
      sources +
      sql,
    args,
  );
  return counts;
}

export async function getReadingPage(tab: ReadingTab, creator: string, search: string, limit: number) {
  await writes;
  const db = await getDb();
  const scope = readingScope(creator, search);
  const sql =
    projection + scope.sql + (tab === "history" ? " AND r.visited_at IS NOT NULL" : readingCondition(tab));
  const sort = tab === "history" ? "r.visited_at" : tab === "reading" ? "r.progress_at" : "p.published_at";
  return db.select<ReadingRow[]>(sql + ` ORDER BY ${sort} DESC,p.id DESC LIMIT ?`, [
    ...scope.args,
    limit + 1,
  ]);
}

// The gallery's numbering includes unavailable files. Never resume into a
// different image just because it now occupies the same ordinal.
export function resumeIndex(images: { id: string }[], saved: Position) {
  return images.findIndex((a) => a.id === saved.asset_id);
}
export function textPosition(viewportBottom: number, scrollTop: number, contentEnd: number, height: number) {
  const extent = Math.max(0, contentEnd - height);
  return {
    finished: contentEnd > 0 && viewportBottom >= contentEnd - 3,
    percent: extent ? Math.min(100, Math.max(0, Math.round((100 * scrollTop) / extent))) : 0,
  };
}
export function foregroundDelay(ms: number, ready: () => void) {
  let remaining = ms,
    since = 0,
    done = false,
    timer: ReturnType<typeof setTimeout> | undefined;
  return (active: boolean) => {
    if (done) return;
    if (!active && timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
      remaining = Math.max(0, remaining - (performance.now() - since));
    } else if (active && timer === undefined) {
      since = performance.now();
      timer = setTimeout(() => {
        done = true;
        ready();
      }, remaining);
    }
  };
}
