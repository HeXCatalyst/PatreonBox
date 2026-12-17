import { afterEach, describe, expect, it, vi } from "vitest";
import { foregroundDelay, noPosition, resumeIndex, statusOf, textPosition } from "./reading";

describe("reading sessions", () => {
  afterEach(() => vi.useRealTimers());
  it("counts foreground time only and finishes once", () => {
    vi.useFakeTimers();
    const record = vi.fn();
    const focus = foregroundDelay(5000, record);
    focus(true);
    vi.advanceTimersByTime(2200);
    focus(false);
    vi.advanceTimersByTime(30000);
    expect(record).not.toHaveBeenCalled();
    focus(true);
    focus(true);
    vi.advanceTimersByTime(2799);
    expect(record).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    focus(false);
    focus(true);
    vi.advanceTimersByTime(9000);
    expect(record).toHaveBeenCalledTimes(1);
  });
  it("discards short previews on selection change", () => {
    vi.useFakeTimers();
    const record = vi.fn();
    const focus = foregroundDelay(5000, record);
    focus(true);
    vi.advanceTimersByTime(4000);
    focus(false);
    vi.runAllTimers();
    expect(record).not.toHaveBeenCalled();
  });
  it("resumes by attachment identity, never by stale index", () => {
    const pos = { ...noPosition, asset_id: "target", image_number: 2, image_count: 3 };
    expect(resumeIndex([{ id: "target" }, { id: "new" }], pos)).toBe(0);
    expect(resumeIndex([{ id: "first" }, { id: "new" }], pos)).toBe(-1);
  });
  it("excludes comments from text progress and clamps overscroll", () => {
    expect(textPosition(700, 300, 1000, 400)).toEqual({ percent: 50, finished: false });
    expect(textPosition(1850, 1450, 1000, 400)).toEqual({ percent: 100, finished: true });
    expect(textPosition(400, 0, 240, 400).finished).toBe(true);
    expect(textPosition(400, 0, 0, 400).finished).toBe(false);
  });
  it("read marks take precedence over positions and visits", () => {
    expect(statusOf({ read_state: "read", progress_at: 10 })).toBe("read");
    expect(statusOf({ read_state: "unread", progress_at: 10 })).toBe("reading");
    expect(statusOf({ read_state: "unread", progress_at: null })).toBe("unread");
  });
});
