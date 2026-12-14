// Pure-DOM field & form builders for the structured materials editor (资料编辑器纯 DOM 表单控件构建器).
// Shared between `/assets/materials-editor-fields.mjs` and `node --test`.

export const NESTED_PAGE_SIZE = 10;
export const GROUPS = {
  terms: { label: "术语", id: "term_id", name: "source" },
  persons: { label: "人物", id: "person_id", name: "name" },
};
export const CATEGORY = [
  ["person_name", "人名"],
  ["place", "地名"],
  ["organization", "组织"],
  ["title", "称谓"],
  ["culture", "文化"],
  ["common", "通用"],
];
export const STATUS = [["tentative", "暂定"], ["confirmed", "已确认"]];
export const STANCE = [
  ["project_fact", "项目事实"],
  ["character_belief", "角色认知"],
  ["narration", "叙述"],
];
export const SPEAKER = [["person", "人物"], ["narration", "旁白"], ["unknown", "未知"]];
export const SCOPE = [["project", "全项目"], ["range", "章节范围"]];

export const clone = (value) => JSON.parse(JSON.stringify(value));
export const valueAt = (root, path) => path.reduce((value, part) => value?.[part], root);
export const display = (value) => (value === undefined ? "（缺失）" : value === "" ? "（空）" : String(value));

// New values start tentative: this editor never confirms or approves material.
export const blank = {
  terms: () => ({
    term_id: "",
    source: "",
    category: "common",
    allowed: [],
    scope: { kind: "project" },
    evidence: [],
    status: "tentative",
  }),
  persons: () => ({
    person_id: "",
    name: "",
    aliases: [],
    terms: [],
    address_rules: [],
    voice: { description: "" },
    evidence: [],
    status: "tentative",
  }),
  evidence: () => ({
    paragraph: "",
    quote: "",
    explanation: "",
    stance: "project_fact",
    status: "tentative",
  }),
  rule: () => ({
    target: "",
    speaker: { kind: "unknown" },
    scope: { kind: "project" },
    term: "",
    evidence: [],
  }),
  position: () => ({ chapter: "" }),
};

export function createMaterialFieldBuilders({
  make,
  button,
  on,
  register,
  current,
  entries,
  state,
  write,
  editable,
  confirm,
  location,
  shiftMemory,
  rebuildForm,
  getForm,
  getComposing,
  setComposing,
  finishComposition,
  applyDeferred,
}) {
  function labelled(text, controlNode) {
    const label = make("label");
    label.append(make("span", { textContent: text }), controlNode);
    return label;
  }

  function fieldset(legend) {
    const node = make("fieldset");
    node.dataset.legend = legend;
    node.append(make("legend", { textContent: legend }));
    return node;
  }

  function textField(box, label, rel, multiline = false) {
    const input = make(multiline ? "textarea" : "input");
    if (!multiline) input.type = "text";
    const stored = () => String(valueAt(current(), rel) ?? "");
    input.value = stored();
    register(input, "field", rel);
    const commit = () => {
      if (!write(rel, input.value)) input.value = stored();
    };
    on(input, "compositionstart", () => {
      setComposing({ input, commit });
    });
    on(input, "input", (event) => {
      if (getComposing()?.input === input || event.isComposing) return;
      commit();
    });
    on(input, "compositionend", () => {
      if (getComposing()?.input === input) setComposing(null);
      commit();
      applyDeferred();
    });
    box.append(labelled(label, input));
    return input;
  }

  function option(value, textContent, isRetained = false) {
    const node = make("option", { value: String(value ?? ""), textContent });
    if (isRetained) node.dataset.retained = "";
    return node;
  }

  function selectField(box, label, rel, choices, missingLabel, choose) {
    const select = make("select");
    const value = valueAt(current(), rel);
    const known = choices.some(([choice]) => choice === value);
    if (!known) select.append(option(value, `${display(value)}（${missingLabel}）`, true));
    for (const [choice, text] of choices) select.append(option(choice, text));
    select.value = String(value ?? "");
    register(select, "field", rel);
    on(select, "change", () => {
      const before = valueAt(current(), rel);
      if (!known && select.value === String(before ?? "")) return;
      if (!(choose ? choose(select.value) : write(rel, select.value))) {
        select.value = String(before ?? "");
      }
    });
    box.append(labelled(label, select));
    return select;
  }

  const choiceField = (box, label, rel, choices, choose) =>
    selectField(box, label, rel, choices, "未知值", choose);

  function referenceField(box, label, rel, group) {
    const seen = new Set();
    const choices = [];
    for (const entry of entries(group)) {
      const id = entry?.[GROUPS[group].id];
      if (typeof id !== "string" || seen.has(id)) continue;
      seen.add(id);
      choices.push([id, `${id === "" ? "（空 ID）" : id} · ${entry[GROUPS[group].name] || "（未命名）"}`]);
    }
    return selectField(box, label, rel, choices, "引用不存在");
  }

  function optional(box, label, rel, makeDefault, build) {
    const value = valueAt(current(), rel);
    const present = value !== undefined && value !== null;
    const toggle = register(make("input", { type: "checkbox", checked: present }), "toggle", rel);
    on(toggle, "change", () => {
      const memory = state().hidden;
      const id = rel.join(".");
      if (toggle.checked) {
        if (!write(rel, memory.has(id) ? memory.get(id) : makeDefault())) toggle.checked = false;
      } else {
        const prior = valueAt(current(), rel);
        if (write(rel, undefined)) {
          if (prior !== undefined && prior !== null) memory.set(id, clone(prior));
        } else {
          toggle.checked = true;
        }
      }
      rebuildForm();
    });
    box.append(labelled(label, toggle));
    if (present) {
      const inner = make("div", { className: "material-optional" });
      build(inner, rel);
      box.append(inner);
    }
  }

  // Switching a tagged union keeps the abandoned variant so switching back restores it.
  function variant(rel, keep, next) {
    const memory = state().hidden;
    const id = rel.join(".");
    const prior = valueAt(current(), rel);
    if (prior?.kind === keep) memory.set(id, clone(prior));
    const ok = write(rel, next(memory.get(id)));
    rebuildForm();
    return ok;
  }

  function positionField(box, label, rel) {
    const wrap = fieldset(label);
    textField(wrap, "章节", [...rel, "chapter"]);
    optional(wrap, "指定段落", [...rel, "paragraph"], () => "", (inner, path) =>
      textField(inner, "段落", path),
    );
    box.append(wrap);
  }

  function scopeField(box, label, rel) {
    const wrap = fieldset(label);
    choiceField(wrap, "类型", [...rel, "kind"], SCOPE, (kind) =>
      variant(rel, "range", (kept) =>
        kind === "range"
          ? kept ?? { kind: "range", from: blank.position(), to: blank.position() }
          : { kind },
      ),
    );
    if (valueAt(current(), rel)?.kind === "range") {
      positionField(wrap, "起点", [...rel, "from"]);
      positionField(wrap, "终点", [...rel, "to"]);
    }
    box.append(wrap);
  }

  function speakerField(box, rel) {
    const wrap = fieldset("说话人");
    choiceField(wrap, "类型", [...rel, "kind"], SPEAKER, (kind) =>
      variant(rel, "person", (kept) =>
        kind === "person" ? kept ?? { kind: "person", person_id: "" } : { kind },
      ),
    );
    if (valueAt(current(), rel)?.kind === "person") {
      referenceField(wrap, "说话人物", [...rel, "person_id"], "persons");
    }
    box.append(wrap);
  }

  function arrayField(box, label, rel, makeNew, buildItem) {
    const wrap = fieldset(label);
    const values = valueAt(current(), rel);
    box.append(wrap);
    if (!Array.isArray(values)) {
      wrap.append(
        make("p", { className: "hint", textContent: "（这份资料的格式无法在此编辑，请检查导入文件）" }),
      );
      return;
    }
    const pageState = state().pages;
    const id = rel.join(".");
    const pageCount = Math.max(1, Math.ceil(values.length / NESTED_PAGE_SIZE));
    const page = Math.min(pageState.get(id) ?? 0, pageCount - 1);
    const start = page * NESTED_PAGE_SIZE;
    for (let index = start; index < Math.min(values.length, start + NESTED_PAGE_SIZE); index++) {
      const row = make("div", { className: "material-item" });
      buildItem(row, [...rel, index], index);
      const remove = register(button("移除"), "remove", [...rel, index]);
      on(remove, "click", () => {
        if (!editable() || !getForm()) return;
        finishComposition();
        const latest = valueAt(current(), rel);
        if (!Array.isArray(latest) || index >= latest.length) return;
        const item = latest[index];
        const prompt = [
          `移除 ${location([...rel, index])}？`,
          typeof item === "string" ? `内容：${display(item)}` : "",
          "其他条目中的引用不会随之修改。",
        ]
          .filter(Boolean)
          .join("\n");
        if (typeof confirm !== "function" || !confirm(prompt)) return;
        if (!write(rel, latest.filter((_, i) => i !== index))) return;
        shiftMemory(rel, index);
        rebuildForm();
      });
      row.append(remove);
      wrap.append(row);
    }
    if (values.length > NESTED_PAGE_SIZE) {
      const nav = make("div", { className: "actions" });
      const prev = register(button("上一页"), "prev", rel);
      const next = register(button("下一页"), "next", rel);
      prev.disabled = page === 0;
      next.disabled = page >= pageCount - 1;
      on(prev, "click", () => {
        pageState.set(id, page - 1);
        rebuildForm();
      });
      on(next, "click", () => {
        pageState.set(id, page + 1);
        rebuildForm();
      });
      nav.append(prev, make("span", { textContent: `${page + 1}/${pageCount} 页 · 共 ${values.length} 项` }), next);
      wrap.append(nav);
    }
    const addItem = register(button("添加"), "add", rel);
    on(addItem, "click", () => {
      const latest = valueAt(current(), rel);
      if (!write(rel, [...latest, makeNew()])) return;
      pageState.set(id, Math.floor(latest.length / NESTED_PAGE_SIZE));
      rebuildForm();
    });
    wrap.append(addItem);
  }

  const stringList = (box, label, rel, itemLabel, multiline = false) =>
    arrayField(box, label, rel, () => "", (row, path, index) =>
      textField(row, `${itemLabel} #${index + 1}`, path, multiline),
    );

  function evidenceItem(box, rel) {
    textField(box, "段落", [...rel, "paragraph"]);
    textField(box, "引文", [...rel, "quote"], true);
    textField(box, "说明", [...rel, "explanation"], true);
    choiceField(box, "立场", [...rel, "stance"], STANCE);
    choiceField(box, "状态", [...rel, "status"], STATUS);
  }

  const evidenceList = (box, rel) => arrayField(box, "出处", rel, blank.evidence, evidenceItem);

  function ruleItem(box, rel) {
    referenceField(box, "称呼对象", [...rel, "target"], "persons");
    speakerField(box, [...rel, "speaker"]);
    scopeField(box, "适用范围", [...rel, "scope"]);
    referenceField(box, "称呼术语", [...rel, "term"], "terms");
    optional(box, "备注", [...rel, "note"], () => "", (inner, path) =>
      textField(inner, "备注", path, true),
    );
    evidenceList(box, [...rel, "evidence"]);
  }

  function idWarning(box) {
    box.append(
      make("p", {
        className: "hint warning",
        dataset: { role: "id-warning" },
        textContent: "修改编号（ID）后，引用旧编号的条目需要逐一更新，编辑器不会代为修改。",
      }),
    );
  }

  function termForm(box) {
    textField(box, "术语 ID", ["term_id"]);
    idWarning(box);
    textField(box, "原文", ["source"]);
    choiceField(box, "类别", ["category"], CATEGORY);
    stringList(box, "允许译法", ["allowed"], "译法");
    optional(box, "备注", ["note"], () => "", (inner, path) =>
      textField(inner, "备注", path, true),
    );
    scopeField(box, "适用范围", ["scope"]);
    optional(box, "生效位置", ["available_from"], blank.position, (inner, path) =>
      positionField(inner, "生效位置", path),
    );
    evidenceList(box, ["evidence"]);
    choiceField(box, "状态", ["status"], STATUS);
  }

  function personForm(box) {
    textField(box, "人物 ID", ["person_id"]);
    idWarning(box);
    textField(box, "姓名", ["name"]);
    optional(box, "读音", ["reading"], () => "", (inner, path) => textField(inner, "读音", path));
    optional(box, "生效位置", ["available_from"], blank.position, (inner, path) =>
      positionField(inner, "生效位置", path),
    );
    stringList(box, "别名", ["aliases"], "别名");
    arrayField(box, "关联术语", ["terms"], () => "", (row, path, index) =>
      referenceField(row, `术语 #${index + 1}`, path, "terms"),
    );
    arrayField(box, "称呼规则", ["address_rules"], blank.rule, ruleItem);
    const voice = fieldset("语气");
    textField(voice, "描述", ["voice", "description"], true);
    optional(voice, "示例", ["voice", "examples"], () => [], (inner, path) =>
      stringList(inner, "示例", path, "示例", true),
    );
    box.append(voice);
    evidenceList(box, ["evidence"]);
    choiceField(box, "状态", ["status"], STATUS);
  }

  return { termForm, personForm };
}
