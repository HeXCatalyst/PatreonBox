import { useEffect, useRef, useState } from "react";
import { useSettings } from "../SettingsContext";
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { Archive, FolderOpen, Loader2, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useTranslation } from "../../../lib/i18n";
import { useTauriEvents } from "../../library/hooks/useTauriEvents";
import {
  boot, cancelTransfer, dismissTransfer, restartLibrary, transfer, updateProgress, useTransfer,
  type Mode, type Plan, type TransferRequest,
} from "../../../lib/libraryTransfer";

function size(n: number) {
  if (!n) return "0 B";
  if (n < 1048576) return Math.ceil(n / 1024) + " KB";
  if (n < 1073741824) return (n / 1048576).toFixed(1) + " MB";
  return (n / 1073741824).toFixed(2) + " GB";
}

function Inventory({ plan }: { plan: Plan }) {
  const t = useTranslation().backup;
  const counts = [...plan.counts, plan.files];
  return <div className="space-y-3 rounded-lg border p-4 text-xs">
    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2 break-all">
      <dt>{t.created}</dt><dd>{new Date(plan.date).toLocaleString()}</dd>
      <dt>{t.source}</dt><dd>{plan.source}</dd>
      <dt>{t.target}</dt><dd>{plan.target}</dd>
      <dt>{t.space}</dt><dd>{size(plan.bytes)} / {size(plan.available)}</dd>
      {plan.local_bytes > 0 && <><dt>{t.local}</dt><dd>{size(plan.local_bytes)} / {size(plan.local_available)}</dd></>}
    </dl>
    <div className="flex flex-wrap gap-3 border-t pt-3">
      {t.counts.split(/、|, /).map((label, i) =>
        <span key={label}>{label} <strong>{counts[i]}</strong></span>)}
    </div>
    {!plan.enough && <p role="alert" className="text-destructive">{t.insufficient}</p>}
    {plan.missing.length > 0 && <p className="text-destructive">{t.partialHint}</p>}
    {[plan.missing, plan.unregistered].map((items, i) => <details key={i}>
      <summary className="cursor-pointer">{i ? t.unregistered : t.missing} · {items.length}</summary>
      <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-all">{items.join("\n")}</pre>
    </details>)}
  </div>;
}

export function BackupSection() {
  const {reading, backup:t} = useTranslation();
  const {settings} = useSettings();
  const status = useTransfer();
  const [request, setRequest] = useState<TransferRequest>({ mode: "backup", preferences: true });
  const [plan, setPlan] = useState<Plan>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const { mode } = request;
  const blocked = !!status.running || status.ready || loading;
  function change(next: TransferRequest) {
    setPlan(undefined);
    setError("");
    setRequest(next);
  }
  async function choose(field: "source" | "destination") {
    try {
      const folder = await open({ directory: true, multiple: false });
      if (folder) change({ ...request, [field]: folder });
    } catch (e) { setError(String(e)); }
  }
  async function preview() {
    setLoading(true);
    setError("");
    try { setPlan(await invoke<Plan>("preview_library_transfer", { request })); }
    catch (e) { setError(String(e)); }
    finally { setLoading(false); }
  }
  const valid = mode === "rollback" ? request.previous !== undefined :
    request.destination && (mode === "backup" || request.source);
  const modes: Mode[] = ["backup", "restore", "rollback"];
  return <section className="space-y-5 text-sm">
    <h2 className="text-xl font-semibold">{t.title}</h2>
    <div className="space-y-2 leading-relaxed text-muted-foreground"><p>{t.intro}</p><p>{t.privacy}</p></div>
    <div className="flex flex-wrap gap-2">
      {modes.map(key => <Button key={key} size="sm" variant={mode === key ? "default" : "outline"}
        disabled={blocked || (key === "rollback" && !boot.history.length)}
        onClick={() => change({ mode: key, preferences: true, previous: key === "rollback" ? boot.history[boot.history.length - 1]?.id : undefined })}>
        {key === "backup" ? <Archive /> : key === "restore" ? <FolderOpen /> : <RotateCcw />}{t[key]}
      </Button>)}
    </div>
    {mode === "backup" && <p className="text-sm text-muted-foreground">{settings.reading.include_in_backup ? reading.included : reading.excluded}</p>}
    <fieldset className="space-y-3" disabled={blocked}>
      {mode === "rollback" ? <select className="w-full rounded-md border bg-background p-2"
        value={request.previous} onChange={e => change({ ...request, previous: e.target.value })}>
        {[...boot.history].reverse().map(h => <option value={h.id} key={h.id}>{new Date(h.date).toLocaleString()}</option>)}
      </select> : <>
        {mode === "restore" && <>
          <Button variant="outline" onClick={() => choose("source")}><FolderOpen />{t.chooseBackup}</Button>
          <p className="break-all text-xs">{request.source}</p>
        </>}
        <Button variant="outline" onClick={() => choose("destination")}><FolderOpen />
          {mode === "backup" ? t.chooseTarget : t.chooseEmpty}</Button>
        <p className="break-all text-xs">{request.destination}</p>
        {mode === "restore" && <label className="flex items-center gap-2">
          <input type="checkbox" checked={request.preferences}
            onChange={e => change({ ...request, preferences: e.target.checked })} />{t.preferences}
        </label>}
      </>}
      {mode !== "backup" && <p className="text-muted-foreground">{t.warning}</p>}
      <Button variant="secondary" disabled={!valid} onClick={preview}>
        {loading && <Loader2 className="animate-spin" />}{t.preview}
      </Button>
      {error && <p className="break-all whitespace-pre-wrap text-destructive" role="alert">{error}</p>}
      {plan && <>
        <Inventory plan={plan} />
        <Button disabled={!plan.enough} onClick={() => {
          setPlan(undefined);
          void transfer({ ...request, token: plan.token });
        }}>{mode === "backup" ? t.backup : t.confirm}</Button>
      </>}
    </fieldset>
  </section>;
}

// This lives above navigation, so browsing away cannot lose cancellation
// controls or turn a partial backup into a generic success toast.
export function TransferConsole() {
  const lang = useTranslation();
  const t = lang.backup;
  const state = useTransfer();
  const { running, ready, progress, result, error, cancelled, switched } = state;
  useTauriEvents({ "library-progress": updateProgress });
  const modal = useRef<HTMLDialogElement>(null);
  const exclusive = !!ready || (!!running && running !== "backup");
  useEffect(() => {
    if (!exclusive) return;
    const dialog = modal.current!;
    dialog.showModal();
    const suppress = (event: KeyboardEvent) => {
      if (!dialog.contains(event.target as Node) || event.metaKey || event.ctrlKey) event.stopImmediatePropagation();
    };
    window.addEventListener("keydown", suppress, true);
    return () => { dialog.close(); window.removeEventListener("keydown", suppress, true); };
  }, [exclusive]);
  if (!running && !ready && !result && !error && !cancelled && !switched) return null;
  const message = ready ? t.restartHint : running ? t[progress?.stage ?? "prepare"] :
    error ? t.error : cancelled ? t.cancelled : switched ? t.switched :
    result?.missing.length ? t.partial : t.complete;
  const body = <div className="space-y-3" role="status">
    <div className="flex flex-wrap items-center gap-3">
      {running && <Loader2 className="size-4 animate-spin" />}
      <strong className={error || result?.missing.length ? "text-destructive" : ""}>{message}</strong>
      {running === "backup" && <span>{t.readonly}</span>}
      {!!progress?.total && <span>{progress.done} / {progress.total}</span>}
      {running && progress?.stage !== "finish" && <Button size="sm" variant="outline" className="ml-auto"
        disabled={state.cancelling} onClick={cancelTransfer}>{state.cancelling ? t.cancelling : lang.common.cancel}</Button>}
      {ready && <Button onClick={restartLibrary}>{t.restart}</Button>}
      {!running && !ready && <Button size="sm" variant="ghost" className="ml-auto" onClick={dismissTransfer}>{t.close}</Button>}
    </div>
    {error && <pre className="whitespace-pre-wrap break-all text-destructive">{error}</pre>}
    {result && <Inventory plan={result} />}
  </div>;
  if (exclusive) return <dialog ref={modal} onCancel={e => e.preventDefault()}
    className="m-auto w-full max-w-xl rounded-xl bg-background p-6 text-sm text-foreground backdrop:bg-background">{body}</dialog>;
  return <aside className="max-h-[45vh] shrink-0 overflow-y-auto border-b bg-secondary px-5 py-3 text-sm text-secondary-foreground">{body}</aside>;
}
