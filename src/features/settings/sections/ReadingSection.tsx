import { useState } from "react";
import { Switch } from "@/components/ui/switch";
import { Button } from "@/components/ui/button";
import { useSettings } from "../SettingsContext";
import { useTranslation } from "../../../lib/i18n";
import type { ReadingSettings } from "../../../types/settings";
import { readOnly, useTransfer } from "../../../lib/libraryTransfer";
import { ConfirmEdit } from "../../reading/ReadingControls";
import { updateReading } from "../../reading/reading";

export function ReadingSection() {
  const { settings, updateSettings, refreshSettings } = useSettings();
  const t = useTranslation().reading;
  const prefs = settings.reading;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [clear, setClear] = useState(false);
  useTransfer();
  async function change(partial: Partial<ReadingSettings>) {
    if (busy || readOnly()) return;
    setBusy(true);
    setError("");
    try {
      await updateSettings({ reading: { ...prefs, ...partial } });
      if (partial.retention_days !== undefined && !settings.demo_mode) {
        await updateReading({ kind: "prune" }).catch(() => setError(t.failed));
      }
    } catch {
      setError(t.settingsError);
      await refreshSettings();
    } finally {
      setBusy(false);
    }
  }
  async function erase() {
    setBusy(true);
    setError("");
    try {
      await updateReading({ kind: "clear" });
    } catch {
      setError(t.failed);
    } finally {
      setBusy(false);
      setClear(false);
    }
  }
  function toggle(
    key: Exclude<keyof ReadingSettings, "delay_seconds" | "retention_days">,
    label: string,
    detail: string,
  ) {
    return (
      <div className="flex items-center justify-between gap-8 py-4">
        <div>
          <h3 className="font-medium text-sm">{label}</h3>
          <p className="text-xs text-muted-foreground mt-1">{detail}</p>
        </div>
        <Switch
          aria-label={label}
          checked={prefs[key]}
          disabled={busy || readOnly()}
          onCheckedChange={(v) => change({ [key]: v })}
        />
      </div>
    );
  }
  function choice(
    key: "delay_seconds" | "retention_days",
    label: string,
    detail: string,
    values: number[],
    unit: (n: number) => string,
  ) {
    return (
      <div className="flex items-center justify-between gap-8 py-4">
        <div>
          <h3 className="font-medium text-sm">{label}</h3>
          <p className="text-xs text-muted-foreground mt-1">{detail}</p>
        </div>
        <select
          aria-label={label}
          className="border rounded px-2 py-1 text-sm bg-background"
          value={prefs[key]}
          disabled={busy || readOnly()}
          onChange={(e) => change({ [key]: Number(e.target.value) })}
        >
          {values.map((n) => (
            <option key={n} value={n}>
              {n ? unit(n) : t.forever}
            </option>
          ))}
        </select>
      </div>
    );
  }
  return (
    <section>
      <h2 className="text-xl font-semibold mb-3">{t.heading}</h2>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="divide-y">
        {toggle("private_mode", t.private, t.privateHint)}
        {toggle("auto_mark", t.auto, t.autoHint)}
        {choice("delay_seconds", t.delay, t.delayHint, [3, 5, 10, 15, 30], t.seconds)}
        {toggle("record_history", t.record, t.recordHint)}
        {toggle("save_position", t.save, t.saveHint)}
        {choice("retention_days", t.keep, t.keepHint, [7, 30, 90, 180, 365, 0], t.days)}
        {toggle("include_in_backup", t.backup, t.backupHint)}
      </div>
      <Button
        className="mt-4"
        variant="outline"
        onClick={() => setClear(true)}
        disabled={busy || readOnly() || settings.demo_mode}
      >
        {t.clear}
      </Button>
      {clear && (
        <ConfirmEdit text={t.confirmClear} busy={busy} confirm={erase} cancel={() => setClear(false)} />
      )}
    </section>
  );
}
