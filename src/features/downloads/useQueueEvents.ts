import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef } from "react";
import type { DownloadJob, DownloadState, DownloadSummaryState } from "./useDownloadJobs";

export type Changes = { jobs: Map<string, DownloadJob | null>; paused?: boolean };
function empty(): Changes { return { jobs: new Map() }; }

// Subscribe before taking a snapshot. Fold in-flight updates into the seed,
// then deliver at most one immutable React update per animation frame.
export function useQueueEvents<T extends DownloadState | DownloadSummaryState>(
  command: string, apply: (batch: Changes, seed?: T) => void,
) {
  const reload = useRef<() => Promise<void>>(async () => {});
  useEffect(() => {
    let disposed = false;
    let changes = empty();
    let frame = 0;
    let loading = true;
    let revision = 0;
    function flush(seed?: T) {
      if (disposed || loading) return;
      const batch = changes;
      changes = empty();
      if (seed || batch.jobs.size || batch.paused !== undefined) apply(batch, seed);
    }
    function schedule() {
      if (!frame && !loading && !disposed) frame = requestAnimationFrame(() => { frame = 0; flush(); });
    }
    function update(jobs: DownloadJob[]) {
      for (const job of jobs) changes.jobs.set(job.asset_id, job);
      schedule();
    }
    function remove(ids: string[]) {
      for (const id of ids) changes.jobs.set(id, null);
      schedule();
    }
    const subscriptions = [
      listen<DownloadJob[]>("download-jobs-update", e => update(e.payload)),
      listen<string[]>("download-jobs-removed", e => remove(e.payload)),
      listen<DownloadJob>("download-job-update", e => update([e.payload])),
      listen<string>("download-job-removed", e => remove([e.payload])),
      listen<boolean>("download-paused", e => { changes.paused = e.payload; schedule(); }),
    ];
    const refresh = async () => {
      const id = ++revision;
      loading = true;
      let seed: T | undefined;
      try {
        await Promise.all(subscriptions);
        if (disposed || id !== revision) return;
        // The next snapshot already includes events from before this call.
        seed = await invoke<T>(command);
      } catch (e) { console.error(command, e); }
      if (id === revision) { loading = false; flush(seed); }
    };
    reload.current = refresh;
    void refresh();
    return () => {
      disposed = true;
      if (frame) cancelAnimationFrame(frame);
      for (const listener of subscriptions) void listener.then(stop => stop()).catch(console.error);
    };
  }, [command, apply]);
  return useCallback(() => reload.current(), []);
}

export function mergeJobs(previous: Record<string, DownloadJob>, batch: Changes, seed?: DownloadState) {
  const next: Record<string, DownloadJob> = seed ? Object.create(null) : { ...previous };
  if (seed) for (const job of seed.jobs) next[job.asset_id] = job;
  for (const [id, job] of batch.jobs) {
    if (job) next[id] = job;
    else delete next[id];
  }
  return next;
}
