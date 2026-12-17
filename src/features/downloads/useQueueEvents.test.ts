import { expect, it } from "vitest";
import { mergeJobs } from "./useQueueEvents";
import type { DownloadJob } from "./useDownloadJobs";

const job = (id: number, status: DownloadJob["status"] = "queued"): DownloadJob => ({
  asset_id: String(id), creator_id: "creator", file_name: "example.jpg", status,
  bytes_total: null, bytes_done: 0, error: null, error_kind: null,
});

it("replays newer events over a late snapshot and preserves immutable state", () => {
  const seed = { jobs: [job(1), job(2)], paused: false };
  const changes = new Map<string, DownloadJob | null>([["1", null], ["2", job(2, "done")], ["3", job(3)]]);
  const first = mergeJobs({}, { jobs: changes }, seed);
  expect(Object.values(first)).toEqual([job(2, "done"), job(3)]);
  expect(seed.jobs[1].status).toBe("queued");
  const second = mergeJobs(first, { jobs: new Map([["3", null]]) });
  expect(first["3"]).toBeDefined();
  expect(second["3"]).toBeUndefined();
});

it("accepts 10,000 queued jobs without truncation and drops a whole batch", () => {
  const jobs = new Map<string, DownloadJob | null>();
  for (let i = 0; i < 10000; i++) jobs.set(String(i), job(i));
  const queued = mergeJobs({}, { jobs });
  expect(Object.keys(queued)).toHaveLength(10000);
  for (const id of jobs.keys()) jobs.set(id, null);
  expect(mergeJobs(queued, { jobs })).toEqual({});
});
