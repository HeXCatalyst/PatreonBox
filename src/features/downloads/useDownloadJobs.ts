import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTauriEvents } from "../library/hooks/useTauriEvents";
import type { DownloadJobStatus, DownloadStatus } from "./downloadSummary";

// Re-exported so existing importers keep working; the canonical definitions live
// in ./downloadSummary, which is the pure, tested derivation shared with
// useDownloadSummary (the app-shell's lightweight view of the queue).
export type { DownloadStatus };

export interface DownloadJob {
  asset_id: string;
  creator_id: string;
  file_name: string;
  status: DownloadJobStatus;
  bytes_done: number;
  bytes_total: number | null;
  error: string | null;
  /**
   * Stable failure category from the backend (`transient`, `permanent`,
   * `registration_failed`, `registration_missing`, `file_missing`), or null for
   * rows recorded before the field existed. The Downloads page picks its copy
   * from this value — never from the `error` text (see downloadFailure.ts).
   */
  error_kind: string | null;
}

export interface DownloadState {
  jobs: DownloadJob[];
  paused: boolean;
}

/**
 * One job as `get_download_summary` reports it (P1-6): identity + status. The
 * seed for `useDownloadSummary`, which only ever derives a count and an icon
 * state from the queue — file names, byte counters and error strings would be
 * shipped over IPC to be immediately discarded.
 */
export interface DownloadJobLite {
  asset_id: string;
  status: DownloadJobStatus;
}

export interface DownloadSummaryState {
  active: DownloadJobLite[];
  paused: boolean;
}

/**
 * Live view of the global download queue. Seeds from `get_download_state` and
 * applies incremental events: `download-job-update` (per-job upsert),
 * `download-job-removed` (per-job delete) and `download-paused` (queue-wide).
 *
 * A separate removal event is needed because `download-job-update` can only ever
 * add or modify a row — there's no way to say "this one is gone" through it.
 * `refresh()` is still available and still correct, but it's now a safety net
 * rather than a requirement after cancelling.
 */
export function useDownloadJobs() {
  const [jobs, setJobs] = useState<Record<string, DownloadJob>>({});
  const [paused, setPaused] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const state = await invoke<DownloadState>("get_download_state");
      const map: Record<string, DownloadJob> = {};
      for (const j of state.jobs) map[j.asset_id] = j;
      setJobs(map);
      setPaused(state.paused);
    } catch (e) {
      console.error("get_download_state failed", e);
    }
  }, []);

  useEffect(() => { refresh(); }, [refresh]);

  useTauriEvents({
    "download-job-update": (job: DownloadJob) => {
      setJobs(prev => ({ ...prev, [job.asset_id]: job }));
    },
    "download-job-removed": (assetId: string) => {
      setJobs(prev => {
        if (!(assetId in prev)) return prev;
        const next = { ...prev };
        delete next[assetId];
        return next;
      });
    },
    "download-paused": (p: boolean) => setPaused(p),
  });

  const list = useMemo(() => Object.values(jobs), [jobs]);
  // "paused" counts as outstanding work: the file is half-downloaded and still
  // waiting on the user, so the sidebar badge shouldn't read as empty.
  const activeCount = useMemo(
    () => list.filter(j => j.status === "downloading" || j.status === "queued" || j.status === "paused").length,
    [list],
  );

  // downloading wins over paused: if a worker is still finishing an in-flight file
  // it should read as active. paused only shows once nothing is actually running.
  const status: DownloadStatus = useMemo(() => {
    if (list.some(j => j.status === "downloading")) return "downloading";
    if (paused && list.some(j => j.status === "queued" || j.status === "paused")) return "paused";
    return "idle";
  }, [list, paused]);

  return { jobs: list, activeCount, status, paused, refresh };
}
