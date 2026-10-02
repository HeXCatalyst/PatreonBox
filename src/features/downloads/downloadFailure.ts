import type { Translations } from "../../lib/i18n";

/**
 * What the backend records in `assets.download_error_kind` and ships as
 * `DownloadJob.error_kind` — the stable vocabulary shared with
 * `error_kind` in src-tauri/src/commands/download_manager.rs.
 *
 * The UI switches on these values. It never infers the failure type from the
 * message text: messages are diagnostics ("HTTP 404", "registration failed: …")
 * and are free to change without breaking the interface.
 */
export type DownloadErrorKind =
  | "transient"
  | "permanent"
  | "registration_failed"
  | "registration_missing"
  | "file_missing";

/** The `downloads` copy keys a failure can resolve to. */
export type DownloadFailureCopyKey =
  | "errorNetwork"
  | "errorRegistrationFailed"
  | "errorRegistrationMissing"
  | "errorFileMissing";

/** How retrying a failed row recovers it. */
export type RetryMode = "re-register" | "re-download";

/**
 * The copy key for a failure kind, or `null` when the kind is missing or
 * unknown (a row recorded before `error_kind` existed). Callers fall back to the
 * raw `error` text in that case, which is the pre-existing behaviour.
 */
export function errorCopyKey(kind: string | null | undefined): DownloadFailureCopyKey | null {
  switch (kind) {
    case "transient":
    case "permanent":
      return "errorNetwork";
    case "registration_failed":
      return "errorRegistrationFailed";
    case "registration_missing":
      return "errorRegistrationMissing";
    case "file_missing":
      return "errorFileMissing";
    default:
      return null;
  }
}

/**
 * True when the bytes were saved and only the library registration is missing —
 * the case the user must not confuse with "the download failed".
 */
export function isRegistrationFailure(kind: string | null | undefined): boolean {
  return kind === "registration_failed" || kind === "registration_missing";
}

/**
 * Retrying a registration failure only re-registers the file already on disk;
 * every other failure goes back through the normal download path. Mirrors
 * `retry_route` on the backend, so the hinted behaviour is the real one.
 */
export function retryMode(kind: string | null | undefined): RetryMode {
  return isRegistrationFailure(kind) ? "re-register" : "re-download";
}

/** A failed row's user-visible text. */
export interface FailureCopy {
  /** Primary line: what actually went wrong, in the user's language. */
  label: string;
  /** Secondary diagnostic detail, or null when there is nothing to add. */
  detail: string | null;
  /** Extra line explaining what the retry button will do, or null. */
  retryHint: string | null;
}

/**
 * Turn a failed row into the text the Downloads page shows.
 *
 * Registration failures get their own wording ("file saved, registration
 * failed") so the user can tell them apart from a transfer failure, plus a hint
 * that retry re-registers rather than re-downloads. The backend's `error` string
 * rides along as secondary detail — useful for locating the problem, never
 * required to understand it.
 */
export function failureCopy(
  job: { error: string | null; error_kind: string | null },
  t: Translations["downloads"],
): FailureCopy {
  const key = errorCopyKey(job.error_kind);
  if (!key) {
    // Unknown/legacy kind: the message is all we have.
    return { label: job.error ?? "", detail: null, retryHint: null };
  }
  return {
    label: t[key],
    detail: job.error,
    retryHint: retryMode(job.error_kind) === "re-register" ? t.retryReRegisterHint : null,
  };
}

/**
 * The message to show when a command (retry, cancel, …) rejects. Tauri rejects
 * with a plain string; anything else is flattened so the Downloads page can
 * always display something instead of only logging to the console.
 */
export function commandErrorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/** One registration retry that is still failing after "retry all failed". */
export interface RetryFailure {
  asset_id: string;
  /** Backend diagnostic detail; rendered as the secondary line. */
  reason: string;
}

/**
 * `retry_all_failed`'s payload. It used to be a bare count, which could not
 * express "some recovered, some did not" — and a failure recorded only in the
 * database has no queue row to carry that news.
 */
export interface RetryAllOutcome {
  recovered: number;
  failed: RetryFailure[];
}

/**
 * The notice a partial "retry all failed" run should show, or null when
 * everything recovered (nothing to report). Keeping this here — rather than
 * inline in the JSX — is what makes "partial success is distinguishable from
 * success" testable without a DOM.
 */
export function retryOutcomeNotice(
  outcome: RetryAllOutcome,
  t: Translations["downloads"],
): { text: string; detail: string | null } | null {
  if (outcome.failed.length === 0) return null;
  return {
    text: t.retryPartial(outcome.recovered, outcome.failed.length),
    detail: outcome.failed[0].reason,
  };
}

/**
 * Whether the Downloads page offers "retry all failed".
 *
 * The gate deliberately ORs two independent sources. The in-memory queue starts
 * empty every launch, so a failure recorded by a previous run has no row — and a
 * gate that only looked at the resident list would hide the entry, leaving the
 * structured feedback `retry_all_failed` returns unreachable for exactly those
 * assets (the case the retry payload exists for). `recordedFailed` comes from
 * the database through `count_recorded_failures`.
 */
export function shouldShowRetryAll(counts: {
  residentFailed: number;
  recordedFailed: number;
}): boolean {
  return counts.residentFailed > 0 || counts.recordedFailed > 0;
}

/**
 * Whether a row's retry control accepts a click right now.
 *
 * A second click while the first retry is still running would reach the backend
 * and be refused ("a registration retry for this asset is already running"),
 * which would surface as an error banner even though the first retry is working.
 * The caller keeps the in-flight ids; this is the rule, testable on its own.
 */
export function canRetry(assetId: string, inFlight: ReadonlySet<string>): boolean {
  return !inFlight.has(assetId);
}

/** Same rule for the bulk entry: one run at a time. */
export function canRetryAll(running: boolean): boolean {
  return !running;
}
