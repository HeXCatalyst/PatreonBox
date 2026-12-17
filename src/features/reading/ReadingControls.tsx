import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { BookOpen, Glasses } from "lucide-react";
import { ContextMenuItem } from "@/components/ui/context-menu";
import { Dialog, DialogContent, DialogTitle, DialogDescription, DialogFooter } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { useTranslation } from "../../lib/i18n";
import { readOnly, useTransfer } from "../../lib/libraryTransfer";
import { useSettings } from "../settings/SettingsContext";
import type { ReadFilter } from "../../lib/db";
import type { Post } from "../../types/db";
import { statusFilters, updateReading, type ReadingTab } from "./reading";

export type Destination = { tab: ReadingTab; creator?: string };
interface Controls {
  open: (to: Destination) => void;
  filter: ReadFilter;
  setFilter: (value: ReadFilter) => void;
  bulk: (creator: string, read: boolean) => void;
}
export const ReadingNav = createContext<Controls | null>(null);
export function ReadingProvider({ children, ...nav }: Omit<Controls, "bulk"> & { children: ReactNode }) {
  const { settings } = useSettings();
  const t = useTranslation().reading;
  const [batch, setBatch] = useState<{ creator: string; read: boolean }>();
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);
  const { running, ready } = useTransfer();
  useEffect(() => {
    if (settings.demo_mode || running || ready) return;
    const prune = () => {
      if (!readOnly()) void updateReading({ kind: "prune" }).catch(() => setError(true));
    };
    prune();
    const timer = setInterval(prune, 86_400_000);
    return () => clearInterval(timer);
  }, [settings.demo_mode, running, ready]);
  async function confirm() {
    if (!batch || busy || settings.demo_mode) return;
    setBusy(true);
    try {
      await updateReading({ kind: "mark_creator", creator_id: batch.creator, read: batch.read });
      setBatch(undefined);
    } catch {
      setError(true);
    } finally {
      setBusy(false);
    }
  }
  return (
    <ReadingNav.Provider value={{ ...nav, bulk: (creator, read) => setBatch({ creator, read }) }}>
      {children}
      {batch && (
        <ConfirmEdit
          text={batch.read ? t.bulkRead : t.bulkUnread}
          busy={busy}
          cancel={() => setBatch(undefined)}
          confirm={confirm}
        />
      )}
      {error && (
        <button
          role="alert"
          className="fixed z-[90] bottom-6 left-6 p-3 bg-popover rounded-md border text-destructive"
          onClick={() => setError(false)}
        >
          {t.failed} ×
        </button>
      )}
    </ReadingNav.Provider>
  );
}
export function ConfirmEdit({
  text,
  busy,
  confirm,
  cancel,
}: {
  text: string;
  busy: boolean;
  confirm: () => void;
  cancel: () => void;
}) {
  const t = useTranslation();
  useTransfer();
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) cancel();
      }}
    >
      <DialogContent>
        <DialogTitle>{t.reading.history}</DialogTitle>
        <DialogDescription>{text}</DialogDescription>
        <DialogFooter>
          <Button variant="outline" disabled={busy} onClick={cancel}>
            {t.common.cancel}
          </Button>
          <Button disabled={busy || readOnly()} onClick={confirm}>
            {t.reading.confirm}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
export function ReadingFilter({
  value,
  onChange,
}: {
  value?: ReadFilter;
  onChange?: (v: ReadFilter) => void;
}) {
  const t = useTranslation().reading;
  const nav = useContext(ReadingNav)!;
  if (useSettings().settings.demo_mode) return null;
  return (
    <select
      className="text-xs border rounded px-1.5 h-7 bg-background max-w-28 shrink-0"
      title={t.filter}
      aria-label={t.filter}
      value={value ?? nav.filter}
      onChange={(e) => (onChange ?? nav.setFilter)(e.target.value as ReadFilter)}
    >
      {statusFilters.map((f) => (
        <option key={f} value={f}>
          {t[f]}
        </option>
      ))}
    </select>
  );
}
export function HistoryButton({ rail = false }: { rail?: boolean }) {
  const nav = useContext(ReadingNav)!;
  const { settings } = useSettings();
  const t = useTranslation().reading;
  if (settings.demo_mode) return null;
  return (
    <button
      type="button"
      title={settings.reading.private_mode ? t.disabled : t.history}
      aria-label={t.history}
      className={`flex items-center gap-2 rounded hover:bg-muted h-9 hover:text-foreground ${rail ? "w-9 justify-center text-muted-foreground" : "px-3 w-full text-sm"}`}
      onClick={() => nav.open({ tab: "history" })}
    >
      {settings.reading.private_mode ? (
        <Glasses className="w-4 h-4 text-primary" />
      ) : (
        <BookOpen className="w-4 h-4" />
      )}
      {!rail && t.history}
    </button>
  );
}
export function CreatorReadingMenu({ id }: { id: string }) {
  const nav = useContext(ReadingNav)!;
  const t = useTranslation().reading;
  if (useSettings().settings.demo_mode) return null;
  return (
    <>
      <ContextMenuItem onClick={() => nav.open({ creator: id, tab: "pending" })}>{t.pending}</ContextMenuItem>
      <ContextMenuItem onClick={() => nav.open({ creator: id, tab: "history" })}>{t.history}</ContextMenuItem>
      <ContextMenuItem onClick={() => nav.bulk(id, true)}>{t.markAll}</ContextMenuItem>
      <ContextMenuItem onClick={() => nav.bulk(id, false)}>{t.resetAll}</ContextMenuItem>
    </>
  );
}
export function ReadingBadge({
  post,
  overlay = false,
}: {
  post: { read_state?: Post["read_state"]; reading_hint?: string | null };
  overlay?: boolean;
}) {
  const t = useTranslation().reading;
  if (post.read_state !== "unread") return null;
  const hint = post.reading_hint;
  return (
    <span
      title={hint ? t.reading : t.unread}
      aria-label={hint ? t.reading : t.unread}
      className={`inline-flex items-center justify-center shrink-0 text-[10px] text-primary font-medium rounded ${overlay ? "absolute top-1 right-1 bg-background/90 p-1" : ""}`}
    >
      {hint === "0%" ? t.reading : hint || <span className="size-2 bg-primary rounded-full" />}
    </span>
  );
}
