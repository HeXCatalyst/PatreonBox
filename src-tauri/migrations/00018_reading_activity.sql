-- History and resume can be disabled independently. The durable read flag
-- belongs to posts, so forgetting visits never loses explicit read marks.
CREATE TABLE reading_activity (
    post_id TEXT PRIMARY KEY NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    visited_at INTEGER CHECK (visited_at IS NULL OR (typeof(visited_at)='integer' AND visited_at>0)),
    progress_at INTEGER CHECK (progress_at IS NULL OR (typeof(progress_at)='integer' AND progress_at>0)),
    asset_id TEXT REFERENCES assets(id) ON DELETE SET NULL,
    image_number INTEGER NOT NULL DEFAULT 0 CHECK (image_number BETWEEN 0 AND image_count),
    image_count INTEGER NOT NULL DEFAULT 0 CHECK (image_count >= 0),
    scroll_percent INTEGER NOT NULL DEFAULT 0 CHECK (scroll_percent BETWEEN 0 AND 100),
    CHECK (visited_at IS NOT NULL OR progress_at IS NOT NULL)
);
CREATE INDEX idx_reading_recent ON reading_activity(visited_at DESC);
CREATE INDEX idx_reading_progress ON reading_activity(progress_at DESC);
CREATE INDEX idx_posts_creator_read ON posts(creator_id, read_state);
