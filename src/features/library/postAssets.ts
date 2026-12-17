import type { Asset } from "../../types/db";

export interface PostAssets { postId: string; demo: boolean; rows: Asset[] }

// Both selection changes and same-post refreshes (e.g. a download completing)
// compete for this result. A stale failure must not clear a newer success.
export function createAssetLoader(
  read: (postId: string) => Promise<Asset[]>,
  demoAssets: (postId: string) => Asset[],
  publish: (result: PostAssets | null) => void,
) {
  let generation = 0;
  return {
    invalidate() { generation++; },
    async load(postId: string, demo: boolean) {
      const request = ++generation;
      try {
        const rows = demo ? demoAssets(postId) : await read(postId);
        if (request === generation) publish({ postId, demo, rows });
      } catch (error) {
        if (request !== generation) return;
        publish(null);
        console.error("Failed to load post attachments", error);
      }
    },
  };
}
