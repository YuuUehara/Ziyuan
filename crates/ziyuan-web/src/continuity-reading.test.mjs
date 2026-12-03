import test from "node:test";
import assert from "node:assert/strict";

import { summarizeReadingStats } from "./continuity-reading.mjs";

test("summarizeReadingStats counts translated and pending paragraphs accurately", () => {
  assert.deepEqual(
    summarizeReadingStats([
      { paragraph: "c0001-p0001", translation: "第一段译文" },
      { paragraph: "c0001-p0002", translation: null },
      { paragraph: "c0001-p0003", translation: "" },
    ]),
    { total: 3, translated: 2, pending: 1 },
  );
  assert.deepEqual(summarizeReadingStats([]), { total: 0, translated: 0, pending: 0 });
});
