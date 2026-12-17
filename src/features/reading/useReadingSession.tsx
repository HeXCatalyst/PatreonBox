import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { BookOpen, Check, Glasses, RotateCcw } from "lucide-react";
import { useSettings } from "../settings/SettingsContext";
import { useTranslation } from "../../lib/i18n";
import { readOnly, useTransfer } from "../../lib/libraryTransfer";
import type { Post, Asset } from "../../types/db";
import {
  foregroundDelay,
  hint,
  noPosition,
  readingFor,
  refreshAfterWrites,
  listenForBulkMark,
  resumeIndex,
  statusOf,
  textPosition,
  updateReading,
  useReadingRevision,
  type Position,
  type ReadingRow,
} from "./reading";

// Mounted once per post. Never derive the active image from a previous post's
// array index. A loaded image and the post both have to belong to this visit.
export function useReadingSession(
  post: Post | null,
  images: Asset[],
  downloaded: Asset[],
  ready: boolean,
  open: (index: number) => void,
) {
  const { settings } = useSettings();
  const prefs = settings.reading;
  const t = useTranslation().reading;
  const revision = useReadingRevision();
  const { running, ready: switching } = useTransfer();
  const scroll = useRef<HTMLDivElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const id = post?.id;
  const enabled = !!id && !settings.demo_mode && !id.startsWith("__demo_");
  const [row, setRow] = useState<ReadingRow>();
  const [error, setError] = useState("");
  const [prompt, setPrompt] = useState<ReadingRow>();
  const [manual, setManual] = useState(false);
  const [busy, setBusy] = useState(false);
  const initial = useRef(true);
  const active = useRef(false);
  const paused = useRef(false);
  const touched = useRef(false);
  const lastImage = useRef<string | null>(null);
  const inlineScroll = useRef(false);
  const lastSaved = useRef("");
  // A creator-wide explicit mark must win over a pending dwell timer.
  useEffect(
    () =>
      listenForBulkMark((creator) => {
        if (creator === post?.creator_id) {
          paused.current = true;
          setManual(true);
        }
      }),
    [post?.creator_id],
  );
  const refreshOnExit = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  useEffect(() => {
    if (!enabled || !id) return;
    let live = true;
    readingFor(id)
      .then((result) => {
        if (!live || !result) return;
        setRow(result);
        if (initial.current) {
          if (result.progress_at && (result.asset_id || result.scroll_percent > 0) && !touched.current)
            setPrompt(result);
          initial.current = false;
        }
        if (!result.progress_at) setPrompt(undefined);
      })
      .catch(() => {
        if (live) setError(t.loadError);
      });
    return () => {
      live = false;
    };
  }, [id, enabled, revision, t]);

  const capture = useRef<() => void>(() => {});
  capture.current = () => {
    if (
      !enabled ||
      !id ||
      !row ||
      !ready ||
      paused.current ||
      !active.current ||
      prefs.private_mode ||
      readOnly() ||
      document.hidden ||
      !document.hasFocus()
    )
      return;
    const viewport = scroll.current,
      marker = end.current;
    if (!viewport || !marker) return;
    const height = viewport.clientHeight;
    const bottom = viewport.scrollTop + height;
    const contentEnd =
      marker.getBoundingClientRect().top - viewport.getBoundingClientRect().top + viewport.scrollTop;
    const text = textPosition(bottom, viewport.scrollTop, contentEnd, height);
    // When reading inline, remember a loaded thumbnail at the leading edge.
    // At the end prefer the last visible thumbnail. Lightbox selection wins.
    if (inlineScroll.current && !document.body.hasAttribute("data-lightbox-open")) {
      inlineScroll.current = false;
      const bounds = viewport.getBoundingClientRect();
      const thumbnails = viewport.querySelectorAll<HTMLImageElement>("img[data-reading-asset]");
      for (let i = 0; i < thumbnails.length; i++) {
        const thumb = thumbnails[text.finished ? thumbnails.length - 1 - i : i];
        if (!thumb.naturalWidth) continue;
        const rect = thumb.getBoundingClientRect();
        if (rect.top < bounds.bottom && rect.bottom > bounds.top) {
          lastImage.current = thumb.dataset.readingAsset ?? null;
          break;
        }
      }
    }
    const imageIndex = images.findIndex((a) => a.id === lastImage.current);
    const viewed = imageIndex >= 0 && images[imageIndex].downloaded_at !== null;
    // While a resume choice is pending, opening the post must never replace a
    // saved position with the top of the page or silently finish the gallery.
    const preserve = !touched.current && !!row.progress_at && !!(row.asset_id || row.scroll_percent > 0);
    // A missing or undownloaded original must not block recording a visit.
    const previousImage = downloaded.some((img) => img.id === row.asset_id);
    const position: Position = preserve
      ? {
          asset_id: previousImage ? row.asset_id : null,
          image_number: previousImage ? row.image_number : 0,
          image_count: previousImage ? row.image_count : 0,
          scroll_percent: row.scroll_percent,
        }
      : {
          ...noPosition,
          scroll_percent: text.percent,
          ...(viewed
            ? { asset_id: images[imageIndex].id, image_number: imageIndex + 1, image_count: images.length }
            : {}),
        };
    const atEnd =
      images.length > 0
        ? viewed && imageIndex === images.length - 1 && downloaded.length === images.length
        : !post?.has_assets && text.finished;
    const finished = prefs.auto_mark && !preserve && atEnd && row.read_state === "unread";
    if (!prefs.record_history && !prefs.save_position && !finished) return;
    const signature = JSON.stringify([position, finished]);
    if (lastSaved.current === signature) return;
    const first = !lastSaved.current;
    lastSaved.current = signature;
    refreshOnExit.current = !first && !finished;
    void updateReading({ kind: "visit", post_id: id, ...position, finished }, first || finished)
      .then(() => setError(""))
      .catch(() => {
        lastSaved.current = "";
        if (!readOnly()) setError(t.failed);
      });
  };

  const track = enabled && !!row && ready && !running && !switching && !manual && !prefs.private_mode;
  useEffect(() => {
    if (!track) return;
    const tick = foregroundDelay(Math.max(1, prefs.delay_seconds) * 1000, () => {
      active.current = true;
      capture.current();
    });
    const focus = () => {
      const visible = document.hasFocus() && !document.hidden;
      tick(visible);
      if (visible && active.current) capture.current();
    };
    focus();
    window.addEventListener("blur", focus);
    window.addEventListener("focus", focus);
    document.addEventListener("visibilitychange", focus);
    return () => {
      tick(false);
      active.current = false;
      window.removeEventListener("blur", focus);
      window.removeEventListener("focus", focus);
      document.removeEventListener("visibilitychange", focus);
    };
  }, [track, prefs.delay_seconds]);

  // Flush the last scroll while the old DOM is still attached. Never write
  // from a timeout after a manual reset or after a different post has mounted.
  useLayoutEffect(
    () => () => {
      if (timer.current !== undefined) {
        clearTimeout(timer.current);
        capture.current();
      }
      if (refreshOnExit.current) refreshAfterWrites();
    },
    [],
  );
  function onScroll() {
    if (!track || document.hidden || !document.hasFocus()) return;
    inlineScroll.current = true;
    touched.current = true;
    setPrompt(undefined);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      timer.current = undefined;
      capture.current();
    }, 180);
  }
  const imageLoaded = useCallback(
    (asset: Asset) => {
      if (asset.post_id !== id) return;
      inlineScroll.current = false;
      touched.current = true;
      lastImage.current = asset.id;
      setPrompt(undefined);
      capture.current();
    },
    [id],
  );
  function flush() {
    if (!refreshOnExit.current) return;
    refreshOnExit.current = false;
    // Read after the last queued lightbox write, including rapid key presses.
    refreshAfterWrites();
  }
  async function mark(read: boolean) {
    if (!id || busy || readOnly()) return;
    paused.current = true;
    setBusy(true);
    clearTimeout(timer.current);
    try {
      await updateReading({ kind: "mark", post_id: id, read });
      setManual(true);
      if (!read) {
        setPrompt(undefined);
        lastImage.current = null;
      }
      setError("");
    } catch {
      paused.current = false;
      setError(t.failed);
    } finally {
      setBusy(false);
    }
  }
  function resume(fromStart: boolean) {
    if (!prompt || !scroll.current || !end.current) return;
    touched.current = true;
    setPrompt(undefined);
    const viewport = scroll.current;
    if (!fromStart && prompt.asset_id) {
      const index = resumeIndex(downloaded, prompt);
      if (index >= 0) open(index);
      return;
    }
    lastImage.current = null;
    // Measure after the resume banner leaves the document flow.
    requestAnimationFrame(() => {
      if (!end.current || scroll.current !== viewport) return;
      const extent =
        end.current.getBoundingClientRect().top -
        viewport.getBoundingClientRect().top +
        viewport.scrollTop -
        viewport.clientHeight;
      viewport.scrollTop = fromStart ? 0 : (Math.max(0, extent) * prompt.scroll_percent) / 100;
      capture.current();
    });
  }
  const current = row ? statusOf(row) : "unread";
  const canResume = prompt && (!prompt.asset_id || resumeIndex(downloaded, prompt) >= 0);
  const controls = enabled && (
    <div className="flex flex-wrap items-center gap-3 mt-3 text-xs text-muted-foreground">
      {prefs.private_mode && (
        <span title={t.disabled} className="text-primary inline-flex gap-1 items-center">
          <Glasses size={15} />
          {t.private}
        </span>
      )}
      {row && (
        <>
          <span className={current === "read" ? "" : "text-primary"}>{t[current]}</span>
          {current !== "read" && (
            <button
              disabled={busy || readOnly()}
              className="inline-flex items-center gap-1 hover:text-foreground"
              onClick={() => mark(true)}
            >
              <Check size={14} />
              {t.markRead}
            </button>
          )}
          {current !== "unread" && (
            <button
              disabled={busy || readOnly()}
              className="inline-flex items-center gap-1 hover:text-foreground"
              onClick={() => mark(false)}
            >
              <RotateCcw size={13} />
              {t.markUnread}
            </button>
          )}
        </>
      )}
      {error && (
        <span role="alert" className="text-destructive">
          {error}
        </span>
      )}
      {prompt && ready && prefs.save_position && (
        <div className="w-full flex items-center gap-3 flex-wrap rounded-md bg-muted px-3 py-2">
          {canResume ? (
            <button className="text-primary inline-flex items-center gap-2" onClick={() => resume(false)}>
              <BookOpen size={14} />
              {prompt.asset_id ? t.fromImage : t.resume}{" "}
              {prompt.asset_id
                ? `${images.findIndex((a) => a.id === prompt.asset_id) + 1}/${images.length}`
                : hint(prompt)}
            </button>
          ) : (
            t.noImage
          )}
          <button className="hover:text-foreground" onClick={() => resume(true)}>
            {t.restart}
          </button>
        </div>
      )}
    </div>
  );
  return { scroll, end, onScroll, imageLoaded, controls, flush };
}
