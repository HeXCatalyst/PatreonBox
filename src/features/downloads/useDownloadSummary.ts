import { useCallback, useRef, useState } from "react";
import { useQueueEvents, type Changes } from "./useQueueEvents";
import {
  deriveDownloadSummary,
  sameDownloadSummary,
  type DownloadJobStatus,
  type DownloadSummary,
} from "./downloadSummary";
import type { DownloadSummaryState } from "./useDownloadJobs";

/**
 * The app shell's (LibraryView's) lightweight view of the download queue.
 *
 * Under P0-3 the root no longer subscribes to the full per-job list: that list's
 * `download-job-update` events fire up to ~66×/sec at 10-way concurrency, and a
 * `setJobs` per event re-rendered the entire app tree even when the Downloads
 * page wasn't open. Instead the root keeps the job map in a *ref* (mutable, no
 * re-render) and derives only `{ activeCount, status }` into state — and only
 * commits that state when it actually changes (sameDownloadSummary). A progress
 * tick changes bytes_done but not status, so it is absorbed without a re-render.
 * The full reactive list lives in DownloadsView via useDownloadJobs, mounted only
 * while that page is open.
 *
 * Seeds from `get_download_summary` (P1-6), which returns only the jobs that can
 * affect the badge or the icon — the full state's done/failed history is not
 * fetched, parsed and thrown away on every launch any more. Because this map
 * exists to *count* outstanding work, a job that finishes is deleted from it
 * rather than kept: keeping done rows would mean carrying the whole session's
 * history in the ref for no derivable difference.
 */
export function useDownloadSummary(): DownloadSummary {
  const [summary, setSummary] = useState<DownloadSummary>({ activeCount: 0, status: "idle" });
  const jobsRef = useRef<Record<string, { status: DownloadJobStatus }>>({});
  const pausedRef = useRef(false);

  const apply = useCallback((batch: Changes, seed?: DownloadSummaryState) => {
    if (seed) {
      jobsRef.current = Object.create(null);
      for (const j of seed.active) jobsRef.current[j.asset_id] = { status: j.status };
      pausedRef.current = seed.paused;
    }
    let changed = !!seed || batch.paused !== undefined;
    pausedRef.current = batch.paused ?? pausedRef.current;
    for (const [id, job] of batch.jobs) {
      const active = job && ["paused", "queued", "downloading"].includes(job.status);
      if (jobsRef.current[id]?.status === (active ? job.status : undefined)) continue;
      if (active) jobsRef.current[id] = { status: job.status };
      else delete jobsRef.current[id];
      changed = true;
    }
    if (changed) {
      const next = deriveDownloadSummary(jobsRef.current, pausedRef.current);
      setSummary(prev => sameDownloadSummary(prev, next) ? prev : next);
    }
  }, []);
  useQueueEvents("get_download_summary", apply);
  return summary;
}
