import test from "node:test";
import assert from "node:assert/strict";
import { blank, clone, display, valueAt } from "./materials-editor-fields.mjs";

test("materials-editor-fields blanks default to tentative and helpers resolve nested paths", () => {
  const term = blank.terms();
  assert.equal(term.status, "tentative");
  assert.equal(term.scope.kind, "project");
  const person = blank.persons();
  assert.equal(person.status, "tentative");
  assert.equal(valueAt(person, ["voice", "description"]), "");
  assert.equal(display(undefined), "（缺失）");
  assert.equal(display(""), "（空）");
  const copy = clone(term);
  copy.source = "changed";
  assert.equal(term.source, "");
});
