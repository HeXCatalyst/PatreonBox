import { expect, it, vi } from "vitest";
import type { Asset } from "../../types/db";
import { createAssetLoader } from "./postAssets";

it("keeps B when a slow A finishes last and ignores an older refresh for B", async () => {
  let complete!: (rows: Asset[]) => void;
  const pending = new Promise<Asset[]>(resolve => { complete = resolve; });
  const b = [{ id: "latest", post_id: "b" }] as Asset[];
  const read = vi.fn().mockReturnValueOnce(pending).mockReturnValueOnce(pending).mockResolvedValue(b);
  const publish = vi.fn();
  const loader = createAssetLoader(read, () => [], publish);
  const a = loader.load("a", false);
  const slowB = loader.load("b", false);
  await loader.load("b", false);
  complete([]);
  await Promise.all([a, slowB]);
  expect(publish).toHaveBeenCalledTimes(1);
  expect(publish).toHaveBeenCalledWith({ postId: "b", demo: false, rows: b });
});

it("clearing the selection invalidates in-flight reads even when a demo has the same ID", async () => {
  const publish = vi.fn();
  const loader = createAssetLoader(async () => [], () => [], publish);
  const old = loader.load("a", false);
  loader.invalidate();
  await old;
  expect(publish).not.toHaveBeenCalled();
  await loader.load("a", true);
  expect(publish).toHaveBeenCalledWith({ postId: "a", demo: true, rows: [] });
});
