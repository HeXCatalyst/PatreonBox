import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getDb } from "./lib/db";
import { boot, loadLibraryStatus } from "./lib/libraryTransfer";
import { setNotificationLibrary } from "./features/notifications/persist";
import App from "./App";
import "./index.css";

async function start() {
  await loadLibraryStatus();
  setNotificationLibrary(boot.slot);
  if (!boot.busy) {
    await getDb();
    if (boot.switching) {
      await invoke("confirm_library");
      const status = await invoke<typeof boot>("library_status");
      boot.history = status.history;
    }
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode><App /></React.StrictMode>,
  );
}

start().catch(error => {
  // Never mount against an unverified or half-initialised slot.
  document.getElementById("root")!.textContent = String(error);
});
