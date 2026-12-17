import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DatabaseSync, type SQLInputValue } from 'node:sqlite';
import { readFileSync } from 'node:fs';

const bridge = vi.hoisted(() => ({ get: vi.fn() }));
vi.mock('./libraryConnection', () => ({ default: { get: bridge.get } }));

describe('library queries with real SQLite', () => {
  let sqlite: DatabaseSync;
  let db: typeof import('./db');

  beforeEach(async () => {
    vi.resetModules();
    sqlite = new DatabaseSync(':memory:');
    sqlite.exec(readFileSync('src-tauri/migrations/00001_init.sql', 'utf8'));
    sqlite.exec(readFileSync('src-tauri/migrations/00016_comment_fetch_state.sql', 'utf8'));
    sqlite.exec(`
      ALTER TABLE creators ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0;
      CREATE TABLE comments (id TEXT PRIMARY KEY, post_id TEXT NOT NULL);
      INSERT INTO creators (id, source_key, name, created_at, updated_at)
        VALUES ('c1', 'patreon', 'Example Creator', 'test', 'test'),
               ('c2', 'patreon', 'Another Creator', 'test', 'test');
    `);
    // Only the Tauri transport is replaced. Production getDb and both query
    // functions execute their actual SQL on SQLite, including schema healing.
    bridge.get.mockReturnValue({
      select: async (sql: string, params: SQLInputValue[] = []) => sqlite.prepare(sql).all(...params),
      execute: async (sql: string, params: SQLInputValue[] = []) => sqlite.prepare(sql).run(...params),
    });
    db = await import('./db');
  });

  afterEach(() => sqlite.close());

  function post(id: string, creator = 'c1', fetchedAt: string | null = null) {
    sqlite.prepare(`INSERT INTO posts
      (id, creator_id, source_key, title, created_at, updated_at, comments_fetched_at)
      VALUES (?, ?, 'patreon', 'Example post', 'test', 'test', ?)`)
      .run(id, creator, fetchedAt);
  }

  it('does not requeue hundreds of successfully checked zero-comment posts', async () => {
    for (let i = 0; i < 300; i++) post(String(1000 + i), 'c1', 'test-success');
    post('2001'); // New or failed: no success marker, no cache.
    post('2002', 'c2');
    post('2003'); // Legacy non-empty caches are retained without refetching.
    sqlite.exec("INSERT INTO comments VALUES ('1', '2003')");
    expect(await db.getPostIdsForComments('c1')).toEqual(['2001']);
    expect((await db.getAllPostIdsMissingComments()).sort()).toEqual(['2001', '2002']);

    sqlite.exec("UPDATE posts SET title='Updated example' WHERE creator_id='c1'");
    expect(await db.getPostIdsForComments('c1')).toEqual(['2001']);
    // Explicit forced refresh can still select posts with a cached empty result.
    expect(await db.getPostIdsForComments('c1', false)).toHaveLength(302);
  });

  it('selects historical unmarked empty posts once, then skips their recorded success', async () => {
    post('101');
    expect(await db.getPostIdsForComments('c1')).toEqual(['101']);
    sqlite.exec("UPDATE posts SET comments_fetched_at='test-success' WHERE id='101'");
    expect(await db.getPostIdsForComments('c1')).toEqual([]);
    expect(await db.getAllPostIdsMissingComments()).toEqual([]);
  });
  it('pages a filtered wall deterministically across ties and counts the whole timeline', async () => {
    post('1');
    sqlite.exec(`
      ALTER TABLE assets ADD COLUMN downloaded_at TEXT;
      ALTER TABLE assets ADD COLUMN download_error TEXT;
      ALTER TABLE assets ADD COLUMN download_error_kind TEXT;
      ALTER TABLE assets ADD COLUMN favorited_at TEXT;
      UPDATE posts SET published_at='2025-10-10';
    `);
    const insert = sqlite.prepare(`INSERT INTO assets
      (id,post_id,local_path,file_name,media_type,created_at,updated_at,downloaded_at)
      VALUES (?,'1','images/example',?,'audio','test','test',?)`);
    for (let i = 500; i >= 0; --i) insert.run(String(i), 'a.JPG', 'test');
    insert.run('x', 'a.pdf', 'test');
    insert.run('y', 'b.jpg', null);
    insert.run('z', 'd.avi', 'test');
    const timeline = await db.getMediaTimeline('c1', 'desc', ['image']);
    expect(timeline).toEqual([{ month: '2025-10', count: 501 }]);
    const pages = await Promise.all([0, 200, 400].map(offset => db.getCreatorMedia('c1', 'desc', ['image'], offset)));
    expect(pages.map(rows => rows.length)).toEqual([200, 200, 101]);
    expect(new Set(pages.flat().map(row => row.id)).size).toBe(501);
    expect((await db.getCreatorMedia('c1','asc',['video'],0)).map(row => row.id)).toEqual(['z']);
  });
});
