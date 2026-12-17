export interface Creator {
  pending_count?: number;
  id: string;
  source_key: string;
  external_id: string | null;
  name: string;
  profile_url: string | null;
  avatar_path: string | null;
  /** Not selected by list queries (no readers in the UI) — present only on rows
   * that carry the full creator record. */
  description?: string | null;
  last_synced_at: string | null;
  created_at: string;
  updated_at: string;
  subscription_type: 'free' | 'paid' | null;
  is_subscribed: number;
  is_pinned: number;
  pin_order: number;
}

export interface Post {
  id: string;
  creator_id: string;
  source_key: string;
  external_id: string | null;
  title: string;
  excerpt: string | null;
  content_raw: string | null;
  content_rendered_html: string | null;
  content_format: string | null;
  source_url: string | null;
  published_at: string | null;
  archived_at: string | null;
  has_assets: number;
  reading_hint?: string | null;
  read_state: 'unread' | 'read' | 'archived';
  is_starred: number;
  created_at: string;
  updated_at: string;
  min_cents_pledged_to_view?: number | null;
  // joined fields
  creator_name?: string;
  creator_avatar_path?: string;
}

export interface Asset {
  id: string;
  post_id: string;
  /** Not selected by list queries — the UI renders from `local_path`. Present
   * only on rows fetched whole. */
  source_url?: string | null;
  local_path: string;
  file_name: string;
  mime_type: string | null;
  media_type: string | null;
  byte_size: number | null;
  /** Not selected by list queries (nothing verifies checksums in the UI). */
  checksum_sha256?: string | null;
  created_at: string;
  updated_at: string;
  downloaded_at: string | null;
  download_error: string | null;
  /** When this image was favourited; NULL = not a favourite. */
  favorited_at?: string | null;
  // The creator's original publish time for this asset's post. Populated only by
  // queries that join `posts` (media grid, reading view) — absent on plain asset
  // rows, hence optional.
  published_at?: string | null;
}

/** A favourited image joined with the creator/post it belongs to. */
export interface FavoriteAsset extends Asset {
  creator_id: string;
  creator_name: string;
  post_title: string | null;
}

export interface Comment {
  id: string;
  post_id: string;
  parent_id: string | null;
  author_name: string | null;
  author_id: string | null;
  body: string | null;
  published_at: string | null;
  reply_count: number;
  fetched_at: string | null;
  /** 1 when the comment was written by the post's creator. */
  is_author: number;
  /** The commenter's public Patreon profile, when the API supplied one. */
  author_url: string | null;
}

export interface SyncRun {
  id: string;
  source_key: string;
  status: 'running' | 'success' | 'failed';
  started_at: string;
  finished_at: string | null;
  creators_scanned: number;
  posts_imported: number;
  assets_downloaded: number;
  error_message: string | null;
}

export interface PostTag {
  post_id: string;
  tag: string;
}

export interface SyncCheckpoint {
  creator_id: string;
  cursor: string;
  posts_done: number;
  mode: 'normal' | 'full';
}
