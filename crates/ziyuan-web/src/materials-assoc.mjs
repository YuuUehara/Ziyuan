// Temporary paragraph associations & read-only N2b hints controller for Materials Panel.
// Pure DOM rendering (createElement / textContent). Shared between `/assets/materials-assoc.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function fallbackParseAssociations(assocMap) {
  const out = [];
  for (const [paragraph, value] of assocMap) {
    const persons = String(value.persons || "").split(",").map((s) => s.trim()).filter(Boolean);
    const targets = String(value.targets || "").split(",").map((s) => s.trim()).filter(Boolean);
    const speakerText = String(value.speaker || "").trim();
    let speaker;
    if (speakerText === "narration") speaker = { kind: "narration" };
    else if (speakerText === "unknown") speaker = { kind: "unknown" };
    else if (speakerText) speaker = { kind: "person", person_id: speakerText };
    if (persons.length || targets.length || speaker) {
      out.push({ paragraph, persons, targets, speaker });
    }
  }
  return out;
}

export function createMaterialsAssocController({
  doc,
  $,
  api,
  getProjectId,
  getBlockId,
  getBlock,
  getMaterialsEditor,
  getCollabMod,
  formatLocation,
  onNavigate,
}) {
  let materialsAssoc = new Map();
  let materialsAssocProject = null;
  let assocPersonLabels = new Map();
  let n2bKey = null;

  function readMaterialsAssociations() {
    const collab = getCollabMod?.();
    if (collab?.parseMaterialsAssociations) {
      return collab.parseMaterialsAssociations(materialsAssoc);
    }
    return fallbackParseAssociations(materialsAssoc);
  }

  function renderAssocTags(box) {
    if (!box) return;
    const input = box.querySelector?.("input");
    const host = box.querySelector?.(".assoc-tags");
    if (!input || !host) return;
    const values = String(input.value || "").split(",").map((s) => s.trim()).filter(Boolean);
    host.replaceChildren(
      ...values.map((value) => {
        const chip = el(doc, "span", "assoc-tag");
        chip.append(assocPersonLabels.get(value) || value);
        const remove = el(doc, "button", "assoc-tag-x", "×");
        remove.type = "button";
        remove.setAttribute("aria-label", "移除 " + value);
        remove.addEventListener("click", () => {
          const rest = String(input.value || "")
            .split(",")
            .map((s) => s.trim())
            .filter((s) => s && s !== value);
          input.value = rest.join(",");
          input.dispatchEvent(new Event("input", { bubbles: true }));
        });
        chip.append(remove);
        return chip;
      }),
    );
  }

  function fillAssocDatalists() {
    const persons = getMaterialsEditor?.()?.previewState?.()?.material?.persons || [];
    const labels = new Map(persons.map((p) => [p.person_id, p.name || p.person_id]));
    assocPersonLabels = labels;
    const ids = persons.map((p) => p.person_id).filter(Boolean);
    const personList = $("assoc-person-ids");
    if (personList) {
      personList.replaceChildren(
        ...ids.map((id) => {
          const o = doc.createElement("option");
          o.value = id;
          o.label = labels.get(id);
          return o;
        }),
      );
    }
    const speakerList = $("assoc-speaker-ids");
    if (speakerList) {
      speakerList.replaceChildren(
        ...["narration", "unknown", ...ids].map((id) => {
          const o = doc.createElement("option");
          o.value = id;
          o.label = labels.get(id) || id;
          return o;
        }),
      );
    }
    const makeOpt = (label, value) => {
      const o = doc.createElement("option");
      o.value = value;
      o.textContent = label;
      return o;
    };
    for (const select of doc.querySelectorAll?.("select.assoc-pick") || []) {
      const current = select.value;
      const field = select.dataset.pick;
      const options = ["persons", "targets"].includes(field)
        ? ids.map((id) => [id, labels.get(id) ? labels.get(id) + "（" + id + "）" : id])
        : [
            ["narration", "旁白（narration）"],
            ["unknown", "未知（unknown）"],
            ...ids.map((id) => [id, labels.get(id) ? labels.get(id) + "（" + id + "）" : id]),
          ];
      const placeholder = field === "persons" ? "选人物" : field === "targets" ? "选对象" : "选说话人";
      if (field !== "speaker") {
        select.multiple = ids.length > 0;
        select.size = ids.length > 0 ? Math.min(3, ids.length + 1) : 1;
      }
      select.replaceChildren(
        makeOpt(placeholder, ""),
        ...options.map(([value, label]) => makeOpt(label, value)),
      );
      select.value = options.some(([value]) => value === current) ? current : "";
    }
    for (const box of doc.querySelectorAll?.(".assoc-field") || []) renderAssocTags(box);
  }

  function associationRow(paragraph) {
    const row = el(doc, "div", "assoc-row");
    row.dataset.assocId = paragraph.id;
    const label = el(doc, "label", "", formatLocation(paragraph.id));
    const make = (placeholder, field) => {
      const input = doc.createElement("input");
      input.type = "text";
      input.placeholder = placeholder;
      input.dataset.field = field;
      input.addEventListener("input", () => {
        const saved = materialsAssoc.get(paragraph.id) || { persons: "", targets: "", speaker: "" };
        materialsAssoc.set(paragraph.id, { ...saved, [field]: input.value });
        renderAssocTags(input.closest?.(".assoc-field"));
      });
      return input;
    };
    const persons = make("人物 ID", "persons");
    persons.setAttribute("list", "assoc-person-ids");
    const targets = make("称呼对象 ID", "targets");
    targets.setAttribute("list", "assoc-person-ids");
    const speaker = make("说话人（选填）", "speaker");
    speaker.setAttribute("list", "assoc-speaker-ids");

    const pick = (field, placeholder) => {
      const select = el(doc, "select", "assoc-pick");
      select.dataset.pick = field;
      select.setAttribute("aria-label", placeholder);
      const opt = doc.createElement("option");
      opt.value = "";
      opt.textContent = placeholder;
      select.append(opt);
      select.addEventListener("change", () => {
        const chosen =
          field === "speaker" ? [select.value] : [...(select.selectedOptions || [])].map((o) => o.value);
        if (!chosen.some(Boolean)) return;
        const input = field === "speaker" ? speaker : field === "persons" ? persons : targets;
        if (field === "speaker") {
          input.value = select.value;
        } else {
          const parts = String(input.value || "").split(",").map((s) => s.trim()).filter(Boolean);
          for (const value of chosen) if (value && !parts.includes(value)) parts.push(value);
          input.value = parts.join(",");
        }
        input.dispatchEvent(new Event("input", { bubbles: true }));
        if (select.multiple) {
          for (const option of select.options || []) option.selected = false;
        } else {
          select.value = "";
        }
      });
      return select;
    };

    const fieldBox = (input, select) => {
      const box = el(doc, "div", "assoc-field");
      const tags = el(doc, "div", "assoc-tags");
      box.append(input, select, tags);
      queueMicrotask(() => renderAssocTags(box));
      return box;
    };

    row.append(
      label,
      fieldBox(persons, pick("persons", "选人物")),
      fieldBox(targets, pick("targets", "选对象")),
      fieldBox(speaker, pick("speaker", "选说话人")),
    );
    return row;
  }

  function renderMaterialsAssociations() {
    const host = $("materials-associations");
    if (!host) return;
    const project = getProjectId();
    if (project !== materialsAssocProject) {
      materialsAssocProject = project;
      materialsAssoc.clear();
      host.replaceChildren();
    }
    const paragraphs = getBlock()?.source?.paragraphs;
    if (!Array.isArray(paragraphs) || !paragraphs.length) {
      host.replaceChildren();
      return;
    }
    let title = host.querySelector?.('[data-role="assoc-title"]');
    if (!title) {
      title = el(
        doc,
        "p",
        "hint",
        "临时关联（只用于本次预览，不保存）：人物与称呼对象选或填人物 ID，多个用逗号分隔；说话人可选旁白、未知或人物 ID。",
      );
      title.dataset.role = "assoc-title";
      host.prepend(title);
    }
    const wanted = new Set(paragraphs.map((p) => p.id));
    const existing = new Map();
    for (const row of [...(host.querySelectorAll?.("[data-assoc-id]") || [])]) {
      if (!wanted.has(row.dataset.assocId)) row.remove();
      else existing.set(row.dataset.assocId, row);
    }
    fillAssocDatalists();
    for (const paragraph of paragraphs) {
      const saved = materialsAssoc.get(paragraph.id) || { persons: "", targets: "", speaker: "" };
      let row = existing.get(paragraph.id);
      if (!row) {
        row = associationRow(paragraph);
        host.append(row);
      }
      const inputs = row.querySelectorAll?.("input") || [];
      if (inputs[0] && inputs[0].value !== saved.persons) inputs[0].value = saved.persons;
      if (inputs[1] && inputs[1].value !== saved.targets) inputs[1].value = saved.targets;
      if (inputs[2] && inputs[2].value !== saved.speaker) inputs[2].value = saved.speaker;
    }
    fillAssocDatalists();
  }

  async function renderN2bHints() {
    const host = $("text-n2b-hints");
    if (!host) return;
    const project = getProjectId();
    const block = getBlockId();
    if (!project || !block) {
      host.replaceChildren();
      host.dataset.key = "";
      return;
    }
    const epoch = {};
    n2bKey = epoch;
    try {
      const view = await api("/text/" + encodeURIComponent(project) + "/materials");
      if (n2bKey !== epoch) return;
      const draft = view.draft;
      const associations = readMaterialsAssociations();
      const key =
        project + "/" + block + "/" + (draft?.revision || "none") + "/" + JSON.stringify(associations);
      if (host.dataset.key === key) return;
      host.dataset.key = key;
      host.replaceChildren();
      const hint = el(doc, "p", "hint");
      if (!draft) {
        hint.textContent = "段旁提示：尚无本地资料草稿（只读；不影响生产）。";
        host.append(hint);
        return;
      }
      const result = await api("/text/" + encodeURIComponent(project) + "/materials/preview", {
        workspace_id: view.workspace_id,
        material: draft.material,
        block,
        associations,
      });
      if (n2bKey !== epoch) return;
      const applicable = result.report?.applicable || {};
      const terms = applicable.terms || [];
      const persons = applicable.persons || [];
      if (!terms.length && !persons.length) {
        hint.textContent = "段旁提示：当前块没有适用的本地术语或人物（只读）。";
      } else {
        hint.append("段旁提示（只读，未批准，不外发）：");
        const addGroup = (label, items, idKey) => {
          hint.append(label + "：");
          items.forEach((item, index) => {
            if (index) hint.append("；");
            const button = el(doc, "button", "link-button", item[idKey]);
            button.type = "button";
            const paraLabels = (item.paragraphs || []).map((p) => formatLocation(p)).join("、");
            button.title = "定位到段落 " + paraLabels;
            button.addEventListener("click", () => {
              const first = (item.paragraphs || [])[0];
              if (first) onNavigate({ block, paragraph: first });
            });
            hint.append(button, "（" + paraLabels + "）");
          });
        };
        if (terms.length) addGroup("术语", terms, "term_id");
        if (persons.length) {
          if (terms.length) hint.append("｜");
          const names = new Map(
            (getMaterialsEditor?.()?.previewState?.()?.material?.persons || []).map((p) => [p.person_id, p.name]),
          );
          addGroup(
            "人物",
            persons.map((p) => ({
              ...p,
              person_id: names.get(p.person_id)
                ? names.get(p.person_id) + "（" + p.person_id + "）"
                : p.person_id,
            })),
            "person_id",
          );
        }
      }
      host.append(hint);
    } catch (e) {
      if (n2bKey !== epoch) return;
      const hint = el(doc, "p", "hint", "段旁提示暂不可用：" + (e.body?.error || e.message));
      host.replaceChildren(hint);
    }
  }

  return {
    readMaterialsAssociations,
    fillAssocDatalists,
    renderMaterialsAssociations,
    renderN2bHints,
  };
}
