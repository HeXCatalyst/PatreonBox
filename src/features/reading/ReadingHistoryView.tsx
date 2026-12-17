import { useEffect, useState } from "react";
import { BookOpen, ChevronLeft, Clock3, Trash2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useTranslation } from "../../lib/i18n";
import { useDebouncedValue } from "../../lib/useDebouncedValue";
import { readOnly, useTransfer } from "../../lib/libraryTransfer";
import { useSettings } from "../settings/SettingsContext";
import type { Creator } from "../../types/db";
import { ConfirmEdit, type Destination } from "./ReadingControls";
import {
  getReadingPage,
  getReadingCounts,
  type ReadingCounts,
  hint,
  PAGE,
  statusOf,
  updateReading,
  useReadingRevision,
  type ReadingRow,
  type ReadingTab,
} from "./reading";

const tabs: ReadingTab[] = ["history", "reading", "pending", "unread", "read"];
export function ReadingHistoryView({
  initial,
  creators,
  close,
  openPost,
}: {
  initial: Destination;
  creators: Creator[];
  close: () => void;
  openPost: (creator: string, id: string) => void;
}) {
  const { settings } = useSettings();
  const { reading: t, settingsNav } = useTranslation();
  const [counts, setCounts] = useState<ReadingCounts>();
  const [tab, setTab] = useState(initial.tab);
  const [creator, setCreator] = useState(initial.creator ?? "");
  const [query, setQuery] = useState("");
  const term = useDebouncedValue(query, 180);
  const [limit, setLimit] = useState(PAGE);
  const [rows, setRows] = useState<ReadingRow[]>([]);
  const [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  const revision = useReadingRevision();
  useTransfer();
  useEffect(() => {
    if (settings.demo_mode) return;
    let live = true;
    setCounts(undefined);
    getReadingCounts(creator, term)
      .then((c) => {
        if (live) setCounts(c);
      })
      .catch(() => {
        if (live) setCounts(undefined);
      });
    return () => {
      live = false;
    };
  }, [creator, term, revision, settings.demo_mode]);
  useEffect(() => {
    setLimit(PAGE);
  }, [tab, creator, term]);
  useEffect(() => {
    if (settings.demo_mode) return;
    let live = true;
    setLoading(true);
    getReadingPage(tab, creator, term, limit)
      .then((data) => {
        if (live) {
          setRows(data);
          setError("");
        }
      })
      .catch(() => {
        if (live) {
          setRows([]);
          setError(t.loadError);
        }
      })
      .finally(() => {
        if (live) setLoading(false);
      });
    return () => {
      live = false;
    };
  }, [tab, creator, term, limit, revision, settings.demo_mode, t]);
  async function remove(id?: string) {
    setBusy(true);
    try {
      await updateReading(id ? { kind: "forget", post_id: id } : { kind: "clear" });
    } catch {
      setError(t.failed);
    } finally {
      setBusy(false);
      setConfirm(false);
    }
  }
  return (
    <section className="flex flex-1 flex-col overflow-hidden">
      <div className="border-b p-4 space-y-3">
        <div className="flex items-center gap-3 flex-wrap">
          <Button variant="ghost" size="sm" onClick={close}>
            <ChevronLeft />
            {settingsNav.backToLibrary}
          </Button>
          <h2 className="text-base font-semibold">{t.history}</h2>
          <Input
            className="flex-1 min-w-36 max-w-md"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.search}
            aria-label={t.search}
          />
          <select
            className="bg-background border rounded px-2 max-w-48 h-8 text-sm"
            value={creator}
            aria-label={t.anyCreator}
            onChange={(e) => setCreator(e.target.value)}
          >
            <option value="">{t.anyCreator}</option>
            {creators.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
          <Button
            size="sm"
            variant="outline"
            className="ml-auto"
            disabled={readOnly() || busy || settings.demo_mode}
            onClick={() => setConfirm(true)}
          >
            <Trash2 />
            {t.clear}
          </Button>
        </div>
        <div className="flex gap-2 flex-wrap">
          {tabs.map((k) => (
            <Button
              key={k}
              size="sm"
              variant={tab === k ? "secondary" : "ghost"}
              aria-pressed={tab === k}
              onClick={() => setTab(k)}
            >
              {k === "reading" ? t.resume : t[k]}
              {counts && <span className="tabular-nums text-xs text-muted-foreground">{counts[k]}</span>}
            </Button>
          ))}
        </div>
        {settings.reading.private_mode ? (
          <p className="text-sm text-primary">{t.disabled}</p>
        ) : (
          !settings.reading.record_history && (
            <p className="text-sm text-muted-foreground">{t.disabledHistory}</p>
          )
        )}
        {error && (
          <p role="alert" className="text-destructive text-sm">
            {error}
          </p>
        )}
      </div>
      <div className="overflow-y-auto flex-1" key={tab + creator + term}>
        <div className="max-w-4xl mx-auto p-4 divide-y">
          {settings.demo_mode ? (
            <p>{t.demo}</p>
          ) : (
            <>
              {!loading && !rows.length && !error && (
                <p className="text-center text-muted-foreground py-16 text-sm">
                  {tab === "history" &&
                  !creator &&
                  !term &&
                  !settings.reading.private_mode &&
                  settings.reading.record_history
                    ? t.emptyHistory
                    : t.empty}
                </p>
              )}
              {rows.slice(0, limit).map((row) => {
                const time = tab === "reading" ? row.progress_at : row.visited_at;
                return (
                  <div key={row.id} className="flex items-center gap-3 hover:bg-muted/40 px-2 rounded">
                    <button
                      onClick={() => openPost(row.creator_id, row.id)}
                      className="flex-1 flex gap-4 items-center text-left min-w-0 py-4"
                    >
                      <span className="size-10 rounded-full bg-secondary text-muted-foreground grid place-items-center shrink-0">
                        {statusOf(row) === "reading" ? <BookOpen size={18} /> : <Clock3 size={18} />}
                      </span>
                      <div className="flex-1 min-w-0">
                        <div className="font-medium truncate">{row.title}</div>
                        <div className="text-xs text-muted-foreground truncate mt-1">
                          {row.creator_name}
                          {time ? " · " + new Date(time).toLocaleString() : ""}
                        </div>
                      </div>
                      <div className="text-right text-xs text-muted-foreground">
                        {t[statusOf(row)]}
                        {!!row.progress_at && (row.asset_id || row.scroll_percent > 0) && (
                          <div className="text-primary mt-1 tabular-nums">{hint(row)}</div>
                        )}
                      </div>
                    </button>
                    {(!!row.visited_at || !!row.progress_at) && (
                      <Button
                        variant="ghost"
                        size="icon"
                        aria-label={t.forget}
                        title={t.forget}
                        disabled={busy || readOnly()}
                        onClick={() => remove(row.id)}
                      >
                        <X />
                      </Button>
                    )}
                  </div>
                );
              })}
              {rows.length > limit && (
                <Button
                  variant="ghost"
                  className="w-full"
                  disabled={loading}
                  onClick={() => setLimit((n) => n + PAGE)}
                >
                  {t.more}
                </Button>
              )}
            </>
          )}
        </div>
      </div>
      {confirm && (
        <ConfirmEdit
          text={t.confirmClear}
          busy={busy}
          cancel={() => setConfirm(false)}
          confirm={() => remove()}
        />
      )}
    </section>
  );
}
