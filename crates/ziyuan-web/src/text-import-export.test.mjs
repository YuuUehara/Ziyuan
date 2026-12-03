import test from "node:test";
import assert from "node:assert/strict";

import { buildExportQuery, sourceInlineHtml } from "./text-import-export.mjs";

test("sourceInlineHtml safely escapes text and renders ruby and emphasis tags only", () => {
  const html = sourceInlineHtml({
    text: "ignored",
    inlines: [
      { kind: "ruby", base: "東京", reading: "とうきょう" },
      { kind: "emphasis", text: "<script>x</script>" },
      { kind: "plain", text: " & ok" },
    ],
  });
  assert.match(html, /<ruby aria-label="東京（とうきょう）">東京<rp>（<\/rp><rt>とうきょう<\/rt><rp>）<\/rp><\/ruby>/);
  assert.match(html, /<em>&lt;script&gt;x&lt;\/script&gt;<\/em>/);
  assert.match(html, / &amp; ok$/);
});

test("buildExportQuery forces txt/chapters for originals and allows bilingual only on non-txt finished", () => {
  const orig = buildExportQuery(
    "original",
    { format: "html", layout: "book", bilingual: true, preview: { manifest: { snapshot_sha256: "abc" } } },
    ["c0001", "c0002"],
    true,
  );
  assert.equal(orig.get("format"), "txt");
  assert.equal(orig.get("layout"), "chapters");
  assert.equal(orig.get("bilingual"), null);
  assert.equal(orig.get("snapshot"), "abc");

  const fin = buildExportQuery(
    "finished",
    { format: "html", layout: "book", bilingual: true, preview: null },
    ["c0001"],
    false,
  );
  assert.equal(fin.get("format"), "html");
  assert.equal(fin.get("layout"), "book");
  assert.equal(fin.get("bilingual"), "true");
  assert.equal(fin.get("snapshot"), null);
});
