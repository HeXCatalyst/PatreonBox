import { expect, it, vi } from "vitest";
const mock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: mock, convertFileSrc: (path: string) => path }));
import { assetUrl, getImagesDir, invalidateImagesDir } from "./assetUrl";

it("discards a pre-migration resolution that completed after the new directory", async () => {
  let finish!: (s: string) => void;
  mock.mockImplementationOnce(() => new Promise<string>(resolve => { finish = resolve; }))
    .mockResolvedValueOnce("/new");
  const stale = getImagesDir();
  invalidateImagesDir();
  expect(await getImagesDir()).toBe("/new");
  finish("/old");
  expect(await stale).toBe("/new");
  const asset = { local_path: "images/creator/high_res/a.jpg", downloaded_at: "yesterday" };
  expect(assetUrl("", asset, "thumb")).toBeNull();
  expect(assetUrl(await getImagesDir(), asset, "thumb")).toBe("/new/creator/thumb/a.webp?v=yesterday");
  expect(assetUrl("/new", { ...asset, downloaded_at: "today" })).toBe("/new/creator/high_res/a.jpg?v=today");
});
