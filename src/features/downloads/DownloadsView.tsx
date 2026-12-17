import { libraryStorageKey } from "../../lib/libraryTransfer";
import { invoke } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronDown, ChevronRight, Pause, Play, RotateCcw, X, XCircle, AlertTriangle } from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useDownloadJobs, type DownloadJob } from "./useDownloadJobs";
import { partitionJobs } from "./downloadSummary";
import {
  failureCopy,
  retryOutcomeNotice,
  shouldShowRetryAll,
  canRetry,
  canRetryAll,
  commandErrorMessage,
  type RetryAllOutcome,
} from "./downloadFailure";
import { useThroughput, STALL_SAMPLES, type ThroughputSample } from "./useThroughput";
import { ThroughputChart } from "./ThroughputChart";
import { useTranslation, type Translations } from "../../lib/i18n";
import { Button } from "@/components/ui/button";

interface DownloadsViewProps {
  onClose: () => void;
  creatorName: (id: string) => string;
}

const MONITOR_KEY = "patreonbox-downloads-monitor-open";

/**
 * How many rows the Queued section renders. A "download everything" run can
 * enqueue thousands of jobs at once; rendering one DOM subtree each made the
 * page crawl exactly when the queue was most interesting. The count in the
 * section header stays exact, and the remainder is reported in one line.
 */
const QUEUED_RENDER_CAP = 100;

function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}

/** Split so the unit can be set smaller than the figure without a second call. */
function fmtRate(bps: number): { value: string; unit: string } {
  if (bps < 1000 * 1024) return { value: String(Math.max(0, Math.round(bps / 1024))), unit: "KB/s" };
  return { value: (bps / (1024 * 1024)).toFixed(1), unit: "MB/s" };
}

/**
 * Time remaining at the current smoothed rate. Returns null below a floor rate,
 * because dividing by a near-zero speed yields hours-long estimates that flicker
 * wildly and tell the user nothing.
 */
function fmtEta(remaining: number, bps: number): string | null {
  if (bps < 1024 || remaining <= 0) return null;
  const secs = Math.round(remaining / bps);
  if (secs < 60) return `${secs}s`;
  const m = Math.floor(secs / 60);
  return `${m}m ${String(secs % 60).padStart(2, "0")}s`;
}

/**
 * The throughput band: network as a filled area, disk write as a hairline over
 * it, with the current figure for each. Collapsible, because it costs ~110px of
 * vertical space that matters once the queue is long; the choice persists.
 */
function ThroughputMonitor({
  samples, net, disk, stalled, open, onToggle,
}: {
  samples: ThroughputSample[];
  net: number;
  disk: number;
  stalled: boolean;
  open: boolean;
  onToggle: () => void;
}) {
  const t = useTranslation();
  const netR = fmtRate(net);
  const diskR = fmtRate(disk);

  return (
    <div className="border-b bg-muted/20">
      <div className="flex items-stretch gap-4 px-4 py-3">
        {open && (
          <div className="relative flex-1 min-w-0">
            <ThroughputChart samples={samples} />
            <span className="absolute bottom-0 right-0 text-[10px] font-mono text-muted-foreground pointer-events-none">
              {t.downloads.window}
            </span>
          </div>
        )}

        {/* Readouts stay visible when collapsed — the numbers are the point; the
            chart is the history behind them. */}
        <div className={`flex flex-shrink-0 gap-5 ${open ? "flex-col justify-center min-w-[9rem]" : "flex-1 items-center"}`}>
          <div className="flex items-baseline gap-2">
            <span className="h-2 w-2 rounded-[2px] bg-primary flex-shrink-0" />
            <span className="text-[10px] uppercase tracking-wider text-muted-foreground flex-1">
              {t.downloads.network}
            </span>
            <span className="font-mono text-sm font-semibold tabular-nums text-primary">
              {netR.value}<span className="ml-0.5 text-[10px] font-normal text-muted-foreground">{netR.unit}</span>
            </span>
          </div>

          <div className="flex items-baseline gap-2">
            <span className="h-2 w-2 rounded-[2px] border-[1.5px] flex-shrink-0" style={{ borderColor: "var(--link)" }} />
            <span className="text-[10px] uppercase tracking-wider text-muted-foreground flex-1">
              {t.downloads.diskWrite}
            </span>
            <span className="font-mono text-sm font-semibold tabular-nums" style={{ color: "var(--link)" }}>
              {diskR.value}<span className="ml-0.5 text-[10px] font-normal text-muted-foreground">{diskR.unit}</span>
            </span>
          </div>

          {stalled && (
            <div className="flex items-center gap-1.5 text-[10px] uppercase tracking-wide text-destructive">
              <AlertTriangle className="h-3 w-3 flex-shrink-0" />
              {t.downloads.stalled(STALL_SAMPLES)}
            </div>
          )}
        </div>

        <button
          onClick={onToggle}
          title={open ? t.downloads.collapseMonitor : t.downloads.expandMonitor}
          aria-expanded={open}
          className="flex-shrink-0 self-start h-6 w-6 grid place-items-center rounded text-muted-foreground hover:text-foreground hover:bg-muted/50 transition-colors"
        >
          {open ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
        </button>
      </div>
    </div>
  );
}

/**
 * One queue row. Extracted and memoised because a download's progress events
 * arrive at up to ~66/sec per active job: the parent re-renders on each one (its
 * job map changed), and without this every *other* row in a long queue was
 * re-rendered too. Props are primitives or referentially stable —
 * `job` identity only changes for the job that actually updated, `speed` is a
 * number, `creatorName` is memoised by the caller, and `t` is the module-level
 * translations object.
 */
const DownloadsRow = memo(function DownloadsRow({
  job, speed, creatorName, t, onRetry, onRemove, retryDisabled,
}: {
  job: DownloadJob;
  speed: number;
  creatorName: (id: string) => string;
  t: Translations["downloads"];
  onRetry: (assetId: string) => void;
  onRemove: (assetId: string) => void;
  /** True while this row's retry is already running (see `canRetry`). */
  retryDisabled: boolean;
}) {
  const pct = job.bytes_total && job.bytes_total > 0 ? Math.min(100, (job.bytes_done / job.bytes_total) * 100) : null;
  const isPaused = job.status === "paused";
  const rate = fmtRate(speed);
  const eta = job.bytes_total ? fmtEta(job.bytes_total - job.bytes_done, speed) : null;
  // Which copy this failure shows is decided by `error_kind`, not by the message
  // text: "file saved, registration failed" must never be confused with "the
  // download failed".
  const failure = failureCopy(job, t);

  return (
    <div className="flex items-center gap-3 px-3 py-2 rounded-lg border bg-background">
      <div className="min-w-0 flex-1">
        <div className="text-sm font-mono truncate">{job.file_name}</div>
        <div className="text-xs text-muted-foreground truncate">
          {creatorName(job.creator_id)}
          {job.status === "failed" && failure.label ? (
            <span className="text-destructive">
              {" · "}{failure.label}
              {failure.detail ? <span className="opacity-70"> · {failure.detail}</span> : null}
            </span>
          ) : null}
        </div>
        {job.status === "failed" && failure.retryHint ? (
          <div className="text-[11px] text-muted-foreground/80 truncate">{failure.retryHint}</div>
        ) : null}
        {/* Paused rows keep the bar: the whole point is that the file is
            part-downloaded and will continue from where it stopped. */}
        {(job.status === "downloading" || job.status === "paused") && (
          <div className="mt-1.5 flex items-center gap-3">
            <div className="flex-1 min-w-[3rem] h-1.5 rounded-full bg-muted overflow-hidden">
              {pct !== null
                ? <div className={`h-full rounded-full ${isPaused ? "bg-muted-foreground/50" : "bg-primary"}`} style={{ width: `${pct}%` }} />
                : <div className="h-full w-1/3 bg-primary/70 rounded-full animate-pulse" />}
            </div>
            {/* Fixed-width tabular slots so digits don't shift the row as they
                tick, and nowrap so a long "13.1 MB / 26.4 MB" can't fold onto
                a second line and change the row's height. */}
            <div className="flex items-baseline gap-3 flex-shrink-0 font-mono text-xs tabular-nums whitespace-nowrap">
              <span className={`font-semibold text-right w-[5.5rem] ${isPaused ? "text-muted-foreground" : "text-primary"}`}>
                {isPaused ? t.pausedLabel : `${rate.value} ${rate.unit}`}
              </span>
              <span className="text-muted-foreground text-right w-[9.5rem]">
                {pct !== null
                  ? `${fmtBytes(job.bytes_done)} / ${fmtBytes(job.bytes_total!)}`
                  : fmtBytes(job.bytes_done)}
              </span>
              <span className="text-muted-foreground/70 text-right w-[6.5rem]">
                {!isPaused && eta ? t.etaLeft(eta) : ""}
              </span>
            </div>
          </div>
        )}
      </div>
      <div className="flex items-center gap-1 flex-shrink-0">
        {job.status === "failed" && (
          <button
            className="w-8 h-8 rounded-md text-muted-foreground hover:text-foreground hover:bg-muted flex items-center justify-center disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent"
            title={failure.retryHint ? `${t.retry} — ${failure.retryHint}` : t.retry}
            disabled={retryDisabled}
            onClick={() => onRetry(job.asset_id)}>
            <RotateCcw className="h-4 w-4" />
          </button>
        )}
        {job.status !== "done" && (
          <button className="w-8 h-8 rounded-md text-muted-foreground hover:text-destructive hover:bg-muted flex items-center justify-center"
            title={t.remove} onClick={() => onRemove(job.asset_id)}>
            <X className="h-4 w-4" />
          </button>
        )}
      </div>
    </div>
  );
});

export function DownloadsView({ onClose, creatorName }: DownloadsViewProps) {
  const t = useTranslation();
  // Owns the full reactive job list. Mounted only while this page is open, so
  // its per-event setJobs (the ~66/sec progress storm) re-renders only this
  // view, not the app shell — the P0-3 fix. The shell keeps just {activeCount,
  // status} via useDownloadSummary.
  const { jobs, paused, refresh } = useDownloadJobs();
  const [showCompleted, setShowCompleted] = useState(false);
  const [monitorOpen, setMonitorOpen] = useState(
    () => localStorage.getItem(libraryStorageKey(MONITOR_KEY)) !== "0",
  );

  // One pass instead of five filtered copies (P2-10): this runs per progress
  // event, and each filter walked the entire queue. The split itself is pure and
  // tested (downloadSummary.partitionJobs) — including the rule that a
  // registration failure stays in `failed` and never reaches `completed`.
  const { downloading, pausedJobs, queued, failed, completed } = useMemo(() => partitionJobs(jobs), [jobs]);

  // Sampling runs for as long as this page is mounted, so the chart keeps
  // filling while you watch a queue drain — including the flat tail after the
  // last file lands, which is itself informative.
  const { samples, speeds, stalled, net, disk } = useThroughput(jobs);

  const toggleMonitor = () => {
    setMonitorOpen(open => {
      localStorage.setItem(libraryStorageKey(MONITOR_KEY), open ? "0" : "1");
      return !open;
    });
  };

  // The only feedback the user gets for a retry that did not fully work: a
  // rejected command (database unavailable, asset record gone, nothing left to
  // re-queue) *or* a run that recovered some assets but not all. Both have to be
  // visible on this page, not just in the console — a failure recorded only in
  // the database has no queue row to emit an event for.
  const [actionMessage, setActionMessage] = useState<
    { severity: "error" | "notice"; text: string; detail: string | null } | null
  >(null);

  // Failures recorded in the library. The queue starts empty every launch, so
  // this is the only way the page can offer "retry all failed" for a failure
  // left by a previous run — and therefore the only way the structured result of
  // that command can reach the user in that case (`shouldShowRetryAll`).
  const [recordedFailed, setRecordedFailed] = useState(0);
  const refreshRecordedFailures = useCallback(async () => {
    try {
      setRecordedFailed(await invoke<number>("count_recorded_failures", { creatorId: null }));
    } catch (e) {
      // A database that can't be read is reported by the actions themselves; the
      // count just keeps its last known value rather than flashing to zero.
      console.error("count_recorded_failures failed", e);
    }
  }, []);

  useEffect(() => { void refreshRecordedFailures(); }, [refreshRecordedFailures]);

  // One retry per asset, one bulk run at a time: a second click would reach the
  // backend, be refused as "already running", and show up as an error banner
  // while the first attempt is in fact succeeding. The ref is the guard (state
  // alone is too late within a single tick); the state drives the disabled look.
  const retryingRef = useRef<Set<string>>(new Set());
  const [retryingIds, setRetryingIds] = useState<ReadonlySet<string>>(new Set());
  const retryAllRunningRef = useRef(false);
  const [retryAllRunning, setRetryAllRunning] = useState(false);

  // Returns the command's value so callers can act on a structured result (the
  // partial-retry case), or undefined when it rejected — the banner then already
  // shows why.
  const act = useCallback(async <T,>(p: Promise<T>): Promise<T | undefined> => {
    try {
      const value = await p;
      setActionMessage(null);
      return value;
    } catch (e) {
      console.error(e);
      setActionMessage({
        severity: "error",
        text: t.downloads.actionError,
        detail: commandErrorMessage(e),
      });
      return undefined;
    } finally {
      refresh();
      void refreshRecordedFailures();
    }
  }, [refresh, refreshRecordedFailures, t.downloads]);

  // Stable row callbacks — an inline arrow here would defeat DownloadsRow's memo
  // on every parent render.
  const handleRetry = useCallback(async (assetId: string) => {
    if (!canRetry(assetId, retryingRef.current)) return;
    retryingRef.current.add(assetId);
    setRetryingIds(new Set(retryingRef.current));
    try {
      await act(invoke("retry_download", { assetId }));
    } finally {
      retryingRef.current.delete(assetId);
      setRetryingIds(new Set(retryingRef.current));
    }
  }, [act]);
  const handleRemove = useCallback(
    (assetId: string) => { void act(invoke("cancel_download", { assetId })); },
    [act],
  );

  // "Retry all failed" answers with what it managed to do. A partial run is not
  // an error, but silently dropping its failure list would leave the user
  // believing everything recovered — and for a failure that exists only in the
  // database there is no row anywhere to say otherwise. The distinction is made
  // on structured fields (`recovered`, `failed[].reason`), never by matching
  // message text.
  const handleRetryAll = useCallback(async () => {
    if (!canRetryAll(retryAllRunningRef.current)) return;
    retryAllRunningRef.current = true;
    setRetryAllRunning(true);
    try {
      const outcome = await act(invoke<RetryAllOutcome>("retry_all_failed", { creatorId: null }));
      if (!outcome) return; // rejected: the banner already shows the reason
      const notice = retryOutcomeNotice(outcome, t.downloads);
      if (notice) setActionMessage({ severity: "notice", text: notice.text, detail: notice.detail });
    } finally {
      retryAllRunningRef.current = false;
      setRetryAllRunning(false);
    }
  }, [act, t.downloads]);

  // No optimistic local flip: the backend emits download-paused, which
  // useDownloadJobs applies, so the button follows the actual queue state.
  const togglePause = async () => {
    await act(invoke(paused ? "resume_downloads" : "pause_downloads"));
  };

  // The entry stays reachable when the only failures are records from a previous
  // run: the resident queue has no row for those, so gating on it alone would
  // hide the entry — and the feedback it carries — from the user entirely.
  const showRetryAll = shouldShowRetryAll({ residentFailed: failed.length, recordedFailed });

  const renderRow = (j: DownloadJob) => (
    <DownloadsRow
      key={j.asset_id}
      job={j}
      speed={speeds[j.asset_id] ?? 0}
      creatorName={creatorName}
      t={t.downloads}
      onRetry={handleRetry}
      onRemove={handleRemove}
      retryDisabled={!canRetry(j.asset_id, retryingIds)}
    />
  );

  const section = (title: string, items: DownloadJob[], cap = Infinity) => {
    if (items.length === 0) return null;
    const shown = cap === Infinity ? items : items.slice(0, cap);
    const hidden = items.length - shown.length;
    return (
      <section className="mt-5">
        <div className="flex items-center gap-2 mb-2">
          <span className="text-xs font-bold uppercase tracking-wider text-muted-foreground">{title}</span>
          <span className="text-xs text-muted-foreground tabular-nums">{items.length}</span>
        </div>
        <div className="space-y-1.5">{shown.map(renderRow)}</div>
        {hidden > 0 && (
          <div className="mt-1.5 text-xs text-muted-foreground">{t.downloads.moreQueued(hidden)}</div>
        )}
      </section>
    );
  };

  const nothing = jobs.length === 0;

  return (
    <div className="flex-1 flex flex-col h-full bg-background overflow-hidden">
      <div className="p-4 border-b flex items-center gap-3 flex-wrap">
        <button className="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground" onClick={onClose}>
          <ChevronLeft className="h-4 w-4" /> {t.downloads.backToLibrary}
        </button>
        <h1 className="text-lg font-semibold ml-1">{t.downloads.heading}</h1>
        <div className="text-xs text-muted-foreground flex gap-3 ml-1">
          <span>{t.downloads.countDownloading(downloading.length)}</span>
          <span>{t.downloads.countQueued(queued.length)}</span>
          {pausedJobs.length > 0 && <span>{t.downloads.countPaused(pausedJobs.length)}</span>}
          {failed.length > 0
            ? <span className="text-destructive">{t.downloads.countFailed(failed.length)}</span>
            : recordedFailed > 0 && <span className="text-destructive">{t.downloads.recordedFailures(recordedFailed)}</span>}
        </div>
        <div className="ml-auto flex items-center gap-2">
          <Button variant="outline" size="sm" onClick={togglePause}>
            {paused ? <><Play /> {t.downloads.resumeAll}</> : <><Pause /> {t.downloads.pauseAll}</>}
          </Button>
          {showRetryAll && (
            <Button variant="outline" size="sm" onClick={handleRetryAll} disabled={!canRetryAll(retryAllRunning)}>
              <RotateCcw /> {t.downloads.retryAllFailed}
            </Button>
          )}
          {(downloading.length + pausedJobs.length + queued.length + failed.length) > 0 && (
            <Button variant="destructive" size="sm" onClick={() => act(invoke("cancel_all_downloads"))}>
              <XCircle /> {t.downloads.cancelAll}
            </Button>
          )}
        </div>
      </div>

      <ThroughputMonitor
        samples={samples}
        net={net}
        disk={disk}
        stalled={stalled}
        open={monitorOpen}
        onToggle={toggleMonitor}
      />

      <div className="flex-1 overflow-y-auto px-4 pb-6">
        {actionMessage && (
          <div className={`mt-4 flex items-start gap-2 rounded-lg border px-3 py-2 ${
            actionMessage.severity === "error" ? "border-destructive/40 bg-destructive/5" : "bg-muted/30"
          }`}>
            <AlertTriangle className={`h-4 w-4 mt-0.5 flex-shrink-0 ${
              actionMessage.severity === "error" ? "text-destructive" : "text-muted-foreground"
            }`} />
            <div className="min-w-0 flex-1">
              <div className={`text-sm font-medium ${actionMessage.severity === "error" ? "text-destructive" : ""}`}>
                {actionMessage.text}
              </div>
              {actionMessage.detail && (
                <div className="text-xs text-muted-foreground break-words">{actionMessage.detail}</div>
              )}
            </div>
            <button
              className="flex-shrink-0 text-muted-foreground hover:text-foreground"
              title={t.downloads.dismissError}
              onClick={() => setActionMessage(null)}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        )}
        {nothing ? (
          <div className="p-10 text-center text-sm text-muted-foreground">
            {t.downloads.empty}
          </div>
        ) : (
          <>
            {section(t.downloads.sectionDownloading, downloading)}
            {section(t.downloads.sectionPaused, pausedJobs)}
            {section(t.downloads.sectionQueued, queued, QUEUED_RENDER_CAP)}
            {section(t.downloads.sectionFailed, failed)}

            {completed.length > 0 && (
              <section className="mt-5 opacity-60">
                <div className="flex items-center gap-2 mb-2">
                  <button className="flex items-center gap-1 text-xs font-bold uppercase tracking-wider text-muted-foreground hover:text-foreground"
                    onClick={() => setShowCompleted(v => !v)}>
                    {showCompleted ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                    {t.downloads.sectionCompleted}
                  </button>
                  <span className="text-xs text-muted-foreground tabular-nums">{completed.length}</span>
                  <button className="ml-2 text-xs text-muted-foreground hover:text-foreground"
                    onClick={() => act(invoke("clear_completed_downloads"))}>
                    {t.downloads.clearCompleted}
                  </button>
                </div>
                {showCompleted && <div className="space-y-1.5">{completed.map(renderRow)}</div>}
              </section>
            )}
          </>
        )}
      </div>
    </div>
  );
}
