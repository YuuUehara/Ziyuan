import { MaterialModel } from "./materials-model.mjs";
import {
  GROUPS,
  NESTED_PAGE_SIZE,
  blank,
  clone,
  createMaterialFieldBuilders,
  display,
  valueAt,
} from "./materials-editor-fields.mjs";

const PAGE_SIZE = 50;

function referenceLocations(material, group, index) {
  const id = material[group][index]?.[GROUPS[group].id];
  const found = [];
  material.persons.forEach((person, p) => {
    if (group === "persons" && p === index) return;
    const owner = `persons[${p}]`;
    if (group === "terms") {
      (person?.terms ?? []).forEach((ref, j) => { if (ref === id) found.push(`${owner}.terms[${j}]`); });
    }
    (person?.address_rules ?? []).forEach((rule, r) => {
      const at = `${owner}.address_rules[${r}]`;
      if (group === "terms" && rule?.term === id) found.push(`${at}.term`);
      if (group === "persons" && rule?.target === id) found.push(`${at}.target`);
      if (group === "persons" && rule?.speaker?.kind === "person" && rule.speaker.person_id === id) {
        found.push(`${at}.speaker.person_id`);
      }
    });
  });
  return found;
}

/**
 * Persistent DOM for one project's materials. update(view, ticket) feeds a
 * materials GET response into the model. Input only changes local model state;
 * nothing here issues requests. The DOM is built with host.ownerDocument and
 * direct listeners only, and user data is assigned through properties.
 */
export function mountMaterialEditor(host, { storage, confirm = globalThis.confirm, viewer = false } = {}) {
  const doc = host.ownerDocument;
  let disposed = false;
  let model = null;
  let currentView = null;
  const listeners = new Set();
  let tab = "terms";
  let composing = null;
  // Updates arriving during an IME composition queue in arrival order; a single
  // slot would let an older response overwrite a newer one before the model's
  // ticket watermark ever saw it.
  let deferred = [];
  let form = null;
  let message = "";
  const selected = { terms: null, persons: null };
  const lastIndex = { terms: 0, persons: 0 };
  const pages = { terms: 0, persons: 0 };
  // Per-entry UI memory: values hidden by a toggle and nested list pages.
  const entryState = new Map();
  let listItems = new Map();

  const make = (tag, props = {}) => {
    const node = doc.createElement(tag);
    for (const [key, value] of Object.entries(props)) {
      if (key === "dataset") Object.assign(node.dataset, value);
      else node[key] = value;
    }
    return node;
  };
  const on = (node, type, handler) => node.addEventListener(type, (event) => {
    if (!disposed) handler(event);
  });
  const button = (textContent, dataset = {}) => make("button", { type: "button", textContent, dataset });
  const isViewer = () => (typeof viewer === "function" ? !!viewer() : !!viewer);
  const editable = () => !disposed && !isViewer() && !!model?.canSave;
  const entries = (group) => model?.material?.[group] ?? [];
  const keys = (group) => (model?.material ? model.entryKeys[group] : []);
  const indexOf = (group, key) => (key === null ? -1 : keys(group).indexOf(key));
  const current = () => (form ? entries(form.group)[indexOf(form.group, form.key)] : undefined);
  const state = () => {
    if (!entryState.has(form.key)) entryState.set(form.key, { hidden: new Map(), pages: new Map() });
    return entryState.get(form.key);
  };

  const root = make("div", { className: "materials-editor", dataset: { role: "materials-editor" } });
  const status = make("p", { className: "hint", dataset: { role: "status" } });
  status.setAttribute("role", "status");
  const tabs = make("div", { className: "actions", dataset: { role: "tabs" } });
  tabs.setAttribute("role", "tablist");
  const tabButtons = {};
  for (const group of Object.keys(GROUPS)) {
    const node = button(GROUPS[group].label, { role: "tab", group });
    node.setAttribute("role", "tab");
    on(node, "click", () => switchTab(group));
    on(node, "keydown", (event) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      const other = group === "terms" ? "persons" : "terms";
      switchTab(other);
      tabButtons[other].focus();
    });
    tabButtons[group] = node;
    tabs.append(node);
  }
  const addButton = button("", { role: "add" });
  on(addButton, "click", addEntry);
  const list = make("div", { className: "materials-list", dataset: { role: "list" } });
  list.setAttribute("role", "listbox");
  const pager = make("div", { className: "actions", dataset: { role: "pager" } });
  const prevPage = button("上一页", { role: "prev-page" });
  const nextPage = button("下一页", { role: "next-page" });
  const pageInfo = make("span", { dataset: { role: "page-info" } });
  on(prevPage, "click", () => { pages[tab]--; renderList(); });
  on(nextPage, "click", () => { pages[tab]++; renderList(); });
  pager.append(prevPage, pageInfo, nextPage);
  const formHost = make("div", { className: "materials-form", dataset: { role: "form" } });
  root.append(status, tabs, addButton, list, pager, formHost);
  host.replaceChildren(root);

  function finishComposition() {
    const active = composing;
    composing = null;
    active?.commit();
  }

  function applyDeferred() {
    if (!deferred.length || composing) return;
    const pending = deferred;
    deferred = [];
    for (const { view, ticket } of pending) update(view, ticket);
  }

  // Dropping an optional entry field replaces the entry object, which gives it a new model key.
  function follow(group, index, oldKey) {
    const newKey = keys(group)[index];
    if (newKey === oldKey) return;
    if (entryState.has(oldKey)) {
      entryState.set(newKey, entryState.get(oldKey));
      entryState.delete(oldKey);
    }
    if (selected[group] === oldKey) selected[group] = newKey;
    if (form?.key === oldKey) form.key = newKey;
  }

  // value undefined removes the field, because the editable schema rejects null options.
  function write(rel, value) {
    if (!editable() || !form) return false;
    const { group, key } = form;
    const index = indexOf(group, key);
    if (index < 0) return false;
    try {
      if (value === undefined) {
        const parentRel = rel.slice(0, -1);
        const parent = clone(valueAt(entries(group)[index], parentRel));
        delete parent[rel.at(-1)];
        model.edit([group, index, ...parentRel], parent);
        if (!parentRel.length) follow(group, index, key);
      } else {
        model.edit([group, index, ...rel], value);
      }
    } catch (error) {
      message = `无法修改 ${rel.join(".")}：${error.message}`;
      renderStatus();
      return false;
    }
    message = "";
    form.json = JSON.stringify(entries(group)[index]);
    relabel();
    renderStatus();
    for (const listener of [...listeners]) listener();
    return true;
  }

  // Memory is keyed by index path, so it must follow the items that shift down after a removal.
  function shiftMemory(rel, removed) {
    const prefix = `${rel.join(".")}.`;
    for (const memory of Object.values(state())) {
      // Collect first: renaming in place would overwrite a later index not yet visited.
      const moved = [];
      for (const [id, value] of memory) {
        if (!id.startsWith(prefix)) continue;
        const [head, ...rest] = id.slice(prefix.length).split(".");
        const index = Number(head);
        if (!Number.isInteger(index) || index < removed) continue;
        moved.push([id, index > removed ? [prefix + (index - 1), ...rest].join(".") : null, value]);
      }
      for (const [id] of moved) memory.delete(id);
      for (const [, id, value] of moved) if (id !== null) memory.set(id, value);
    }
  }

  function location(rel) {
    const path = [form.group, indexOf(form.group, form.key), ...rel];
    return path.map((part, i) => (typeof part === "number" ? `[${part}]` : i ? `.${part}` : part)).join("");
  }

  function register(node, kind, rel) {
    const id = rel.join(".");
    node.dataset[kind] = id;
    form.fields.set(`${kind}:${id}`, node);
    return node;
  }

  const { termForm, personForm } = createMaterialFieldBuilders({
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
    getForm: () => form,
    getComposing: () => composing,
    setComposing: (next) => {
      composing = next;
    },
    finishComposition,
    applyDeferred,
  });

  function activeFieldId() {
    for (const [id, node] of form?.fields ?? []) if (node === doc.activeElement) return id;
    return null;
  }

  function renderForm(force) {
    const group = tab;
    const key = selected[group];
    const index = indexOf(group, key);
    if (index < 0) {
      form = null;
      formHost.replaceChildren(make("p", { className: "hint",
        textContent: model?.canSave ? `选择或新增${GROUPS[group].label}。` : "资料尚未载入。" }));
      return;
    }
    const json = JSON.stringify(entries(group)[index]);
    if (!force && form?.group === group && form.key === key && form.json === json) {
      applyEditable();
      return;
    }
    const focused = form?.group === group && form.key === key ? activeFieldId() : null;
    form = { group, key, json, fields: new Map() };
    const box = make("div", { dataset: { role: "entry-form", group } });
    const remove = register(button(`删除此${GROUPS[group].label}`), "action", ["delete"]);
    on(remove, "click", deleteEntry);
    box.append(remove);
    (group === "terms" ? termForm : personForm)(box);
    formHost.replaceChildren(box);
    applyEditable();
    if (focused && form.fields.has(focused)) form.fields.get(focused).focus();
  }

  // Never replace DOM under an active IME composition.
  function rebuildForm() {
    if (!composing) renderForm(true);
  }

  function applyEditable() {
    const can = editable();
    const readOnly = isViewer();
    addButton.textContent = `新增${GROUPS[tab].label}`;
    addButton.hidden = readOnly;
    addButton.disabled = !can;
    for (const [id, node] of form?.fields ?? []) {
      const kind = id.slice(0, id.indexOf(":"));
      if (kind === "field" && node.tagName !== "SELECT") node.readOnly = !can;
      else if (kind === "field" || kind === "toggle") node.disabled = !can;
      else if (kind === "add" || kind === "remove" || kind === "action") {
        node.hidden = readOnly;
        node.disabled = !can;
      }
    }
  }

  function idCounts(group) {
    const counts = new Map();
    for (const entry of entries(group)) {
      const id = entry?.[GROUPS[group].id];
      counts.set(id, (counts.get(id) ?? 0) + 1);
    }
    return counts;
  }

  function labelFor(group, entry, counts) {
    const id = entry?.[GROUPS[group].id];
    const name = entry?.[GROUPS[group].name];
    return `${id === "" ? "（空 ID）" : display(id)}${counts.get(id) > 1 ? "（ID 重复）" : ""} · ${name || "（未命名）"}`;
  }

  function relabel() {
    if (!form || form.group !== tab) return;
    const counts = idCounts(tab);
    for (const [index, item] of listItems) item.textContent = labelFor(tab, entries(tab)[index], counts);
  }

  function renderList() {
    const group = tab;
    const all = entries(group);
    const allKeys = keys(group);
    const pageCount = Math.max(1, Math.ceil(all.length / PAGE_SIZE));
    pages[group] = Math.min(Math.max(pages[group], 0), pageCount - 1);
    let focused = null;
    for (const [index, item] of listItems) if (item === doc.activeElement) focused = index;
    const counts = idCounts(group);
    const start = pages[group] * PAGE_SIZE;
    listItems = new Map();
    for (let index = start; index < Math.min(all.length, start + PAGE_SIZE); index++) {
      const item = button(labelFor(group, all[index], counts), { role: "item" });
      item.setAttribute("role", "option");
      item.setAttribute("aria-selected", String(allKeys[index] === selected[group]));
      on(item, "click", () => select(group, index));
      on(item, "keydown", (event) => navigate(event, index));
      listItems.set(index, item);
    }
    list.replaceChildren(...listItems.values());
    pager.hidden = pageCount <= 1;
    prevPage.disabled = pages[group] === 0;
    nextPage.disabled = pages[group] >= pageCount - 1;
    pageInfo.textContent = `${pages[group] + 1}/${pageCount} 页 · 共 ${all.length} 条`;
    if (focused !== null) listItems.get(focused)?.focus();
  }

  function navigate(event, index) {
    const count = entries(tab).length;
    const target = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: count - 1 }[event.key];
    if (target === undefined || target < 0 || target >= count) return;
    event.preventDefault();
    pages[tab] = Math.floor(target / PAGE_SIZE);
    select(tab, target);
    listItems.get(target)?.focus();
  }

  function select(group, index) {
    finishComposition();
    const key = keys(group)[index];
    if (key === undefined) return;
    selected[group] = key;
    lastIndex[group] = index;
    renderList();
    renderForm(false);
    applyDeferred();
  }

  function switchTab(group) {
    finishComposition();
    tab = group;
    render();
    applyDeferred();
  }

  function ensureSelection(group) {
    const all = keys(group);
    const index = indexOf(group, selected[group]);
    if (index >= 0) { lastIndex[group] = index; return; }
    selected[group] = all.length ? all[Math.min(lastIndex[group], all.length - 1)] : null;
    if (selected[group] !== null) pages[group] = Math.floor(all.indexOf(selected[group]) / PAGE_SIZE);
  }

  function addEntry() {
    if (!editable()) return;
    finishComposition();
    const group = tab;
    const before = entries(group);
    model.edit([group], [...before, blank[group]()]);
    const index = before.length;
    selected[group] = keys(group)[index];
    lastIndex[group] = index;
    pages[group] = Math.floor(index / PAGE_SIZE);
    render();
    form?.fields.get(`field:${GROUPS[group].id}`)?.focus();
  }

  function deleteEntry() {
    if (!editable() || !form) return;
    finishComposition();
    const { group, key } = form;
    const index = indexOf(group, key);
    if (index < 0) return;
    const entry = entries(group)[index];
    const references = referenceLocations(model.material, group, index);
    const prompt = [`删除${GROUPS[group].label} #${index + 1}「${display(entry?.[GROUPS[group].id])}」？`,
      references.length ? `以下引用不会随之修改，需另行处理：\n${references.join("\n")}` : "没有其他条目引用它。",
    ].join("\n");
    if (typeof confirm !== "function" || !confirm(prompt)) return;
    model.edit([group], entries(group).filter((_, i) => i !== index));
    entryState.delete(key);
    selected[group] = null;
    lastIndex[group] = index;
    render();
  }

  function renderStatus() {
    const parts = [];
    if (!model?.canSave) parts.push("资料尚未载入");
    else {
      parts.push(model.dirty ? "有未保存的修改" : "与已保存资料一致");
      parts.push(`术语 ${entries("terms").length} 条 · 人物 ${entries("persons").length} 条`);
    }
    if (isViewer()) parts.push("只读");
    if (model?.mirrorError) parts.push(model.mirrorError);
    if (message) parts.push(message);
    status.textContent = parts.join(" · ");
  }

  function render() {
    for (const [group, node] of Object.entries(tabButtons)) {
      node.setAttribute("aria-selected", String(group === tab));
    }
    ensureSelection(tab);
    renderStatus();
    renderList();
    renderForm(false);
    for (const listener of [...listeners]) listener();
  }

  function update(view, ticket) {
    if (disposed) return false;
    if (composing) {
      deferred.push({ view, ticket });
      return false;
    }
    const project = view?.project?.id;
    if (!model || model.project !== project) {
      model = new MaterialModel({ project, storage });
      currentView = null;
      form = null;
      entryState.clear();
      for (const group of Object.keys(GROUPS)) {
        selected[group] = null;
        lastIndex[group] = 0;
        pages[group] = 0;
      }
    }
    const result = model.receive(view, ticket);
    if (result) currentView = clone(view);
    // A clean changed GET replaces entry objects and their keys; memory keyed by
    // keys that no longer exist can never be reached again. Local edits keep keys
    // (follow/shiftMemory), so their memory survives this prune.
    const live = new Set([...keys("terms"), ...keys("persons")]);
    for (const key of entryState.keys()) if (!live.has(key)) entryState.delete(key);
    render();
    applyEditable();
    return result;
  }

  // path: [group, entryIndex, ...fields/indexes], e.g. ["persons", 0, "address_rules", 0, "quote"].
  function focusField(path) {
    if (disposed || !Array.isArray(path)) return false;
    const [group, index, ...rel] = path;
    const key = Object.hasOwn(GROUPS, group) && Number.isInteger(index) ? keys(group)[index] : undefined;
    if (key === undefined) return false;
    finishComposition();
    if (!entryState.has(key)) entryState.set(key, { hidden: new Map(), pages: new Map() });
    const pageState = entryState.get(key).pages;
    rel.forEach((part, i) => {
      if (typeof part === "number" && i > 0) {
        pageState.set(rel.slice(0, i).join("."), Math.floor(part / NESTED_PAGE_SIZE));
      }
    });
    tab = group;
    selected[group] = key;
    lastIndex[group] = index;
    pages[group] = Math.floor(index / PAGE_SIZE);
    render();
    renderForm(true);
    applyDeferred();
    const id = rel.join(".");
    // A field inside an absent option or variant can only be reached through its toggle.
    let target = form?.fields.get(`field:${id}`) ?? form?.fields.get(`toggle:${id}`);
    for (let end = rel.length - 1; !target && end > 0; end--) {
      target = form?.fields.get(`toggle:${rel.slice(0, end).join(".")}`);
    }
    if (!target) return false;
    target.scrollIntoView?.({ block: "nearest" });
    target.focus();
    return true;
  }

  return {
    update,
    focusField,
    // Read-only consumers receive a fresh snapshot; temporary preview state stays
    // outside MaterialModel and its recoverable session mirror.
    addWizardEntry: (group, patch) => {
      if (!editable() || !["terms", "persons"].includes(group)) return false;
      tab = group;
      const before = entries(group);
      const entry = { ...blank[group](), ...patch };
      model.edit([group], [...before, entry]);
      selected[group] = keys(group)[before.length];
      lastIndex[group] = before.length;
      pages[group] = Math.floor(before.length / PAGE_SIZE);
      render();
      form?.fields.get(`field:${GROUPS[group].id}`)?.focus();
      return true;
    },
    previewState: () => model?.canSave && currentView ? {
      view: clone(currentView), workspace_id: model.workspaceId,
      revision: model.remoteRevision,
      project_id: model.project, project_hash: model.projectHash,
      local_epoch: model.localEpoch, material: clone(model.material),
    } : null,
    subscribe(listener) {
      if (disposed || typeof listener !== "function") return () => {};
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    // Task 12 polling helpers: tickets for GETs must come from the same model
    // that receives their responses, or the watermark cannot reject stale ones.
    // beginReceive() returns undefined until the first update creates the model.
    beginReceive: () => model?.beginReceive(),
    needsRefresh: () => !!model?.needsRefresh,
    modelState: () => model ? {
      revision: model.remoteRevision, canSave: model.canSave,
      dirty: model.dirty, mirrorError: model.mirrorError,
    } : null,
    recovery: () => model?.recoveryChoice ? {
      revision: model.recoveryChoice.baseRevision,
      material: clone(model.recoveryChoice.material),
    } : null,
    restoreRecovery: () => {
      const restored = !!model?.restore();
      if (restored) render();
      return restored;
    },
    discardLocal: () => {
      model?.discardLocalConfirmed();
      render();
    },
    // Test-only inspection: entryState is pruned against live keys after each receive.
    _entryStateSize: () => entryState.size,
    hasDirty: () => !disposed && (!!composing || !!model?.dirty),
    flushMirror() {
      if (disposed || !model?.canSave) return;
      composing?.commit();
      model._writeMirror();
    },
    dispose() {
      disposed = true;
      composing = null;
      deferred = [];
      form = null;
      currentView = null;
      listItems = new Map();
      listeners.clear();
      host.replaceChildren();
    },
  };
}
