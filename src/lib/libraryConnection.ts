import { invoke } from "@tauri-apps/api/core";
import type { SqlExec } from "./schemaHeal";

// Only the native library manager chooses a slot and grants write access.
export default class Database implements SqlExec {
  static get() { return new Database(); }
  select<T>(sql: string, values: unknown[] = []): Promise<T> {
    return invoke<T>("library_query", { sql, values, write: false });
  }
  execute(sql: string, values: unknown[] = []): Promise<unknown> {
    return invoke("library_query", { sql, values, write: true });
  }
}
