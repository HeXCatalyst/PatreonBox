import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DatabaseSync, type SQLInputValue } from "node:sqlite";
import { readFileSync } from "node:fs";
const mock = vi.hoisted(() => ({ get: vi.fn() }));
vi.mock("../../lib/libraryConnection", () => ({ default: { get: mock.get } }));

describe("reading on SQLite", () => {
  let db: DatabaseSync;
  beforeEach(() => {
    vi.resetModules();
    db = new DatabaseSync(":memory:");
    for (const file of ["00001_init", "00018_reading_activity"])
      db.exec(readFileSync("src-tauri/migrations/" + file + ".sql", "utf8"));
    db.exec(`PRAGMA foreign_keys=ON;
     ALTER TABLE creators ADD COLUMN is_pinned INTEGER DEFAULT 0;
     ALTER TABLE creators ADD COLUMN pin_order INTEGER DEFAULT 0;
     ALTER TABLE creators ADD COLUMN is_subscribed INTEGER DEFAULT 1;
     ALTER TABLE creators ADD COLUMN subscription_type TEXT;
     INSERT INTO creators(id,name,created_at,updated_at,source_key) VALUES
       ('c','Sample Studio','a','a','demo'),('d','Another Studio','a','b','demo');
     INSERT INTO posts(id,title,creator_id,read_state,created_at,updated_at,source_key) VALUES
       ('1','Old','c','read','a','b','s'),('2','Gallery','c','unread','b','b','s'),
       ('3','Unopened','c','unread','c','c','s'),('4','Progress only','d','unread','d','d','s');
     INSERT INTO assets(id,post_id,local_path,file_name,created_at,updated_at) VALUES ('a','2','images/a.jpg','a.jpg','a','b');
     INSERT INTO reading_activity VALUES ('1',5,NULL,NULL,0,0,0),('2',10,10,'a',2,5,25),('4',NULL,20,NULL,0,0,50);`);
    mock.get.mockReturnValue({
      select: async (sql: string, args: SQLInputValue[] = []) => db.prepare(sql).all(...args),
      execute: async (sql: string, args: SQLInputValue[] = []) => db.prepare(sql).run(...args),
    });
  });
  afterEach(() => db.close());
  it("keeps the filmstrip, classic paging totals and timeline consistent", async () => {
    const { getCreators, getPostsPage, getPostIndex, getAllPostsChrono } = await import("../../lib/db");
    expect((await getCreators()).find((c) => c.id === "c")?.pending_count).toBe(2);
    for (const [reading, ids] of [
      ["all", ["3", "2", "1"]],
      ["reading", ["2"]],
      ["pending", ["3", "2"]],
      ["read", ["1"]],
      ["unread", ["3"]],
    ] as const) {
      const filter = { creatorId: "c", reading };
      const page = await getPostsPage(filter, 0, 1);
      expect(page.total).toBe(ids.length);
      expect(page.posts[0].id).toBe(ids[0]);
      expect((await getPostIndex(filter)).map((p) => p.id)).toEqual(ids);
      expect(
        (await getAllPostsChrono(300, reading)).filter((p) => p.creator_id === "c").map((p) => p.id),
      ).toEqual(ids);
    }
    expect((await getPostIndex({ creatorId: "c", reading: "reading" }))[0].reading_hint).toBe("2/5");
  });
  it("counts all matching states, with in-progress posts included in pending", async () => {
    const { getReadingCounts } = await import("./reading");
    expect(await getReadingCounts("", "")).toEqual({
      history: 2,
      pending: 3,
      unread: 1,
      reading: 2,
      read: 1,
    });
    expect(await getReadingCounts("c", "gallery")).toEqual({
      history: 1,
      pending: 1,
      unread: 0,
      reading: 1,
      read: 0,
    });
    expect(await getReadingCounts("d", "old")).toEqual({
      history: 0,
      pending: 0,
      unread: 0,
      reading: 0,
      read: 0,
    });
  });
  it("orders by recent activity, filters by creator and keeps progress-only rows out of visits", async () => {
    const { getReadingPage, readingFor } = await import("./reading");
    expect((await getReadingPage("history", "", "", 40)).map((p) => p.id)).toEqual(["2", "1"]);
    expect((await getReadingPage("reading", "", "", 40)).map((p) => p.id)).toEqual(["4", "2"]);
    expect((await getReadingPage("history", "c", "GALL", 40)).map((p) => p.id)).toEqual(["2"]);
    expect(await getReadingPage("history", "d", "", 40)).toHaveLength(0);
    expect(await getReadingPage("history", "", "%", 40)).toHaveLength(0);
    expect((await readingFor("2")).asset_id).toBe("a");
    db.exec("DELETE FROM posts WHERE id='2'");
    expect(await readingFor("2")).toBeUndefined();
    expect(await getReadingPage("history", "", "", 40)).toHaveLength(1);
  });
});
