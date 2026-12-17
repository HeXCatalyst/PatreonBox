-- Keep only comments that still have a post. Preserve reply IDs, badges and
-- the fetch marker on the parent post. The migration runs in a transaction.
CREATE TABLE comments_with_post (
    id TEXT PRIMARY KEY,
    post_id TEXT NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    parent_id TEXT,
    author_name TEXT,
    author_id TEXT,
    body TEXT,
    published_at TEXT,
    reply_count INTEGER NOT NULL DEFAULT 0,
    fetched_at TEXT,
    is_author INTEGER NOT NULL DEFAULT 0,
    author_url TEXT
);
INSERT INTO comments_with_post
    (id, post_id, parent_id, author_name, author_id, body, published_at,
     reply_count, fetched_at, is_author, author_url)
SELECT c.id, c.post_id, c.parent_id, c.author_name, c.author_id, c.body, c.published_at,
       c.reply_count, c.fetched_at, c.is_author, c.author_url
FROM comments c JOIN posts p ON p.id = c.post_id;
DROP TABLE comments;
ALTER TABLE comments_with_post RENAME TO comments;
CREATE INDEX idx_comments_post ON comments(post_id);
