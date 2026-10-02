import { describe, it, expect } from "vitest";
import {
  errorCopyKey,
  isRegistrationFailure,
  retryMode,
  failureCopy,
  retryOutcomeNotice,
  shouldShowRetryAll,
  canRetry,
  canRetryAll,
  commandErrorMessage,
  type DownloadErrorKind,
} from "./downloadFailure";
import { translations } from "../../lib/i18n";

// T9's node-testable half. The Downloads page is rendered by DownloadsView.tsx,
// which this suite cannot mount: vitest.config.ts runs `environment: "node"` and
// the repo has no jsdom/@testing-library dependency. So the *decisions* the page
// makes — which copy a failure kind shows, what the retry button will do, and
// whether the locale has that copy — live in downloadFailure.ts and are tested
// here; the JSX that consumes them is verified by code walkthrough, and the
// rendering layer is reported as not run.

const KINDS: DownloadErrorKind[] = [
  "transient",
  "permanent",
  "registration_failed",
  "registration_missing",
  "file_missing",
];

describe("errorCopyKey", () => {
  it("maps every backend failure kind to a copy key", () => {
    // Expected keys are the contract with the backend's `error_kind` module
    // (src-tauri/src/commands/download_manager.rs). A new backend kind that
    // isn't mapped here would silently fall back to a raw SQL-ish message.
    expect(KINDS.map(errorCopyKey)).toEqual([
      "errorNetwork",
      "errorNetwork",
      "errorRegistrationFailed",
      "errorRegistrationMissing",
      "errorFileMissing",
    ]);
  });

  it("returns null for a missing or unknown kind so the raw message is shown", () => {
    expect(errorCopyKey(null)).toBeNull();
    expect(errorCopyKey(undefined)).toBeNull();
    expect(errorCopyKey("")).toBeNull();
    expect(errorCopyKey("something_new_from_the_backend")).toBeNull();
  });
});

describe("isRegistrationFailure / retryMode", () => {
  it("treats a saved-but-unregistered file as a registration failure", () => {
    expect(isRegistrationFailure("registration_failed")).toBe(true);
    expect(isRegistrationFailure("registration_missing")).toBe(true);
    expect(isRegistrationFailure("transient")).toBe(false);
    expect(isRegistrationFailure("permanent")).toBe(false);
    expect(isRegistrationFailure(null)).toBe(false);
  });

  it("hints re-register only where retry really only re-registers", () => {
    // Mirrors the backend's retry_route: file_missing must go back through the
    // download path, so it must not claim "no download will happen".
    expect(KINDS.map(retryMode)).toEqual([
      "re-download",
      "re-download",
      "re-register",
      "re-register",
      "re-download",
    ]);
  });
});

describe("failureCopy", () => {
  it("shows the saved-file wording for a registration failure, in both locales", () => {
    const job = { error: "registration failed: disk I/O error", error_kind: "registration_failed" };

    const zh = failureCopy(job, translations.zh.downloads);
    expect(zh.label).toBe(translations.zh.downloads.errorRegistrationFailed);
    expect(zh.label).toContain("文件已保存");
    expect(zh.detail).toBe(job.error);
    expect(zh.retryHint).toBe(translations.zh.downloads.retryReRegisterHint);

    const en = failureCopy(job, translations.en.downloads);
    expect(en.label).toBe(translations.en.downloads.errorRegistrationFailed);
    expect(en.label).toContain("File saved");
    expect(en.retryHint).toBe(translations.en.downloads.retryReRegisterHint);
    // The two locales must not be the same string (CLAUDE.md: zh + en for every
    // user-facing string).
    expect(en.label).not.toBe(zh.label);
    expect(en.retryHint).not.toBe(zh.retryHint);
  });

  it("keeps the transfer-failure wording distinct from the registration one", () => {
    const network = failureCopy({ error: "HTTP 404", error_kind: "permanent" }, translations.zh.downloads);
    const registered = failureCopy({ error: "HTTP 404", error_kind: "registration_failed" }, translations.zh.downloads);
    expect(network.label).toBe(translations.zh.downloads.errorNetwork);
    expect(network.label).not.toBe(registered.label);
    // Nothing was saved here, so there is no re-register hint to give.
    expect(network.retryHint).toBeNull();
    expect(network.detail).toBe("HTTP 404");
  });

  it("explains a missing saved file on its own, and still offers retry", () => {
    const missing = failureCopy({ error: "saved file is missing or unreadable: …", error_kind: "file_missing" }, translations.en.downloads);
    expect(missing.label).toBe(translations.en.downloads.errorFileMissing);
    expect(missing.label).toContain("missing");
    expect(missing.retryHint).toBeNull(); // retry re-downloads here, not re-registers
  });

  it("falls back to the raw message for a row with no kind", () => {
    // Rows written before error_kind existed: never show an empty line.
    const legacy = failureCopy({ error: "HTTP 500", error_kind: null }, translations.en.downloads);
    expect(legacy).toEqual({ label: "HTTP 500", detail: null, retryHint: null });
    expect(failureCopy({ error: null, error_kind: null }, translations.en.downloads).label).toBe("");
  });

  it("has copy for every mapped key in both locales", () => {
    for (const lang of ["zh", "en"] as const) {
      for (const kind of KINDS) {
        const copy = failureCopy({ error: "detail", error_kind: kind }, translations[lang].downloads);
        expect(copy.label.trim(), `${lang} → ${kind}`).not.toBe("");
      }
      expect(translations[lang].downloads.actionError.trim()).not.toBe("");
      expect(translations[lang].downloads.dismissError.trim()).not.toBe("");
    }
  });
});

describe("commandErrorMessage", () => {
  it("surfaces what a rejected command actually said", () => {
    expect(commandErrorMessage("database unavailable: …")).toBe("database unavailable: …");
    expect(commandErrorMessage(new Error("asset record no longer exists"))).toBe("asset record no longer exists");
    expect(commandErrorMessage({ code: 1 })).toBe("[object Object]");
    expect(commandErrorMessage(null)).toBe("null");
  });
});

describe("retryOutcomeNotice (partial 'retry all failed')", () => {
  it("reports both counts when a run only partly recovered", () => {
    const outcome = { recovered: 2, failed: [{ asset_id: "a", reason: "registration failed: …" }] };

    const zh = retryOutcomeNotice(outcome, translations.zh.downloads)!;
    expect(zh.text).toBe(translations.zh.downloads.retryPartial(2, 1));
    expect(zh.text).toContain("2");
    expect(zh.text).toContain("1");
    expect(zh.detail).toBe("registration failed: …");

    const en = retryOutcomeNotice(outcome, translations.en.downloads)!;
    expect(en.text).toBe(translations.en.downloads.retryPartial(2, 1));
    expect(en.text).not.toBe(zh.text);
  });

  it("says nothing when everything recovered", () => {
    // A clean run must not show a notice — only a partial one is news.
    expect(retryOutcomeNotice({ recovered: 3, failed: [] }, translations.en.downloads)).toBeNull();
  });

  it("reports a run where nothing recovered, with the first reason", () => {
    const outcome = { recovered: 0, failed: [{ asset_id: "a", reason: "boom" }, { asset_id: "b", reason: "bang" }] };
    const notice = retryOutcomeNotice(outcome, translations.en.downloads)!;
    expect(notice.text).toBe(translations.en.downloads.retryPartial(0, 2));
    expect(notice.detail).toBe("boom");
  });
});

describe("shouldShowRetryAll (the entry must not depend on resident rows)", () => {
  it("offers the entry when only the database has failures", () => {
    // The case that was unreachable before: the in-memory queue is empty (a new
    // session), but a previous run left failure records. Without this, the
    // structured result of `retry_all_failed` can never be seen by the user.
    expect(shouldShowRetryAll({ residentFailed: 0, recordedFailed: 3 })).toBe(true);
  });

  it("offers it for resident failures, with or without records", () => {
    expect(shouldShowRetryAll({ residentFailed: 1, recordedFailed: 0 })).toBe(true);
    expect(shouldShowRetryAll({ residentFailed: 2, recordedFailed: 2 })).toBe(true);
  });

  it("hides it when nothing failed anywhere", () => {
    expect(shouldShowRetryAll({ residentFailed: 0, recordedFailed: 0 })).toBe(false);
  });
});

describe("canRetry / canRetryAll (one attempt per asset / one bulk run)", () => {
  it("refuses a second click on a row whose retry is in flight", () => {
    const inFlight = new Set(["asset-a"]);
    expect(canRetry("asset-a", inFlight)).toBe(false);
    expect(canRetry("asset-b", inFlight)).toBe(true);
    expect(canRetry("asset-a", new Set())).toBe(true);
  });

  it("refuses a second bulk run while one is running", () => {
    expect(canRetryAll(true)).toBe(false);
    expect(canRetryAll(false)).toBe(true);
  });
});
