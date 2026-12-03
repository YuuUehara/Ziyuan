// 御笔札记面板模块：全局一份，支持筛选、增改删与并入项目草稿（绝不自动批准上下文）。
// Shared between `/assets/notes-panel.mjs` and `node --test`.
// Pure DOM API (`createElement` / `textContent`) for XSS safety.

export function renderNotesList({
  doc = globalThis.document,
  host,
  notes = [],
  formatLocation = (id) => String(id || ""),
}) {
  if (!host) return;
  const top = host.scrollTop || 0;
  host.replaceChildren();
  if (!notes.length) {
    const empty = doc.createElement("p");
    empty.className = "empty";
    empty.textContent = "尚无札记。选中一段，写上认可的译法，按「记下」。";
    host.append(empty);
    host.scrollTop = top;
    return;
  }

  for (const n of notes) {
    const article = doc.createElement("article");
    article.className = "text-note";

    const head = doc.createElement("div");
    const badge = doc.createElement("span");
    badge.className = "badge";
    badge.textContent = n.kind === "word" ? "词语" : "段落";
    const src = doc.createElement("span");
    src.className = "src";
    src.textContent = String(n.source ?? "");
    const zh = doc.createElement("span");
    zh.className = "zh";
    zh.textContent = String(n.zh ?? "");
    head.append(badge, doc.createTextNode(" "), src, doc.createTextNode(" → "), zh);
    article.append(head);

    if (n.remark) {
      const remark = doc.createElement("div");
      remark.className = "hint";
      remark.textContent = String(n.remark);
      article.append(remark);
    }
    if (n.project) {
      const origin = doc.createElement("div");
      origin.className = "hint";
      origin.textContent =
        `出处：${String(n.project).slice(0, 8)}…` +
        (n.block ? ` · ${formatLocation(n.block)}` : "") +
        (n.paragraph ? ` · ${formatLocation(n.paragraph)}` : "");
      article.append(origin);
    }

    const actions = doc.createElement("div");
    actions.className = "actions";
    const mkBtn = (label, action, cls = "small", title = "") => {
      const btn = doc.createElement("button");
      btn.type = "button";
      btn.className = cls;
      btn.setAttribute("data-note-action", action);
      btn.setAttribute("data-note-id", String(n.id ?? ""));
      btn.dataset.noteAction = action;
      btn.dataset.noteId = String(n.id ?? "");
      if (title) btn.title = title;
      btn.textContent = label;
      return btn;
    };
    actions.append(
      mkBtn("并入草稿", "promote", "small", "并入当前项目的上下文草稿；之后须 text context approve 才生效"),
      mkBtn("改", "edit"),
      mkBtn("删", "remove", "small reject"),
    );
    article.append(actions);
    host.append(article);
  }
  host.scrollTop = top;
}

export function mountNotesPanel({
  doc = globalThis.document,
  api,
  isAuthed = () => false,
  isViewer = () => true,
  getSelection = () => ({ project: null, block: null, paragraph: null }),
  formatLocation = (id) => String(id || ""),
  confirmAction = (msg) => globalThis.confirm(msg),
}) {
  const $ = (id) => doc.getElementById(id);
  let notesCache = [];
  let noteEditing = null;
  const noteFilters = { search: "", kind: "" };

  function render() {
    renderNotesList({ doc, host: $("note-list"), notes: notesCache, formatLocation });
  }

  function reset() {
    noteEditing = null;
    if ($("note-submit")) $("note-submit").textContent = "记下";
    if ($("note-cancel")) $("note-cancel").hidden = true;
    for (const id of ["note-source", "note-zh", "note-remark"]) {
      if ($(id)) $(id).value = "";
    }
    if ($("note-new-kind")) $("note-new-kind").value = "word";
  }

  async function load() {
    const params = new URLSearchParams();
    if (noteFilters.search) params.set("search", noteFilters.search);
    if (noteFilters.kind) params.set("kind", noteFilters.kind);
    try {
      notesCache = await api("/notes" + (params.size ? "?" + params : ""));
      if ($("note-status")) $("note-status").textContent = notesCache.length ? `共 ${notesCache.length} 条` : "";
    } catch (e) {
      notesCache = [];
      if ($("note-status")) $("note-status").textContent = `无法加载札记：${e.message}`;
    }
    render();
  }

  async function onAction(action, id) {
    if (!isAuthed() || isViewer()) return;
    const note = notesCache.find((n) => n.id === id);
    if (!note) return;
    const result = $("note-result");
    if (action === "edit") {
      noteEditing = id;
      if ($("note-new-kind")) $("note-new-kind").value = note.kind;
      if ($("note-source")) $("note-source").value = note.source;
      if ($("note-zh")) $("note-zh").value = note.zh;
      if ($("note-remark")) $("note-remark").value = note.remark || "";
      if ($("note-submit")) $("note-submit").textContent = "保存修改";
      if ($("note-cancel")) $("note-cancel").hidden = false;
      if (result) {
        result.textContent = `正在修改札记 ${id.slice(0, 8)}…（改完按「保存修改」）`;
        result.classList?.remove?.("error");
      }
      $("note-zh")?.focus?.();
      return;
    }
    if (action === "remove") {
      if (!confirmAction(`删去札记「${String(note.source || "").slice(0, 20)}」？`)) return;
      try {
        await api(`/notes/${encodeURIComponent(id)}/remove`, {});
        if (result) {
          result.textContent = "已删去札记。";
          result.classList?.remove?.("error");
        }
        reset();
        await load();
      } catch (e) {
        if (result) {
          result.textContent = `删除失败：${e.message}`;
          result.classList?.add?.("error");
        }
      }
      return;
    }
    if (action === "promote") {
      const { project } = getSelection();
      if (!project) {
        if (result) {
          result.textContent = "先在左栏选一个项目，才能并入它的上下文草稿。";
          result.classList?.add?.("error");
        }
        return;
      }
      try {
        const r = await api(`/notes/${encodeURIComponent(id)}/promote`, { project });
        if (result) {
          result.textContent = `已并入 ${r.path}${r.added ? "" : "（已有相同条目，未重复写）"}；须按「批准上下文」或运行 ziyuan text context approve 才生效。`;
          result.classList?.remove?.("error");
        }
      } catch (e) {
        if (result) {
          result.textContent = `并入失败：${e.message}`;
          result.classList?.add?.("error");
        }
      }
    }
  }

  $("note-filter-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    noteFilters.search = $("note-search")?.value?.trim() || "";
    noteFilters.kind = $("note-kind")?.value || "";
    load();
  });
  $("note-cancel")?.addEventListener("click", reset);
  $("note-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!isAuthed() || isViewer()) return;
    const result = $("note-result");
    const body = {
      kind: $("note-new-kind")?.value || "word",
      source: $("note-source")?.value || "",
      zh: $("note-zh")?.value || "",
      remark: $("note-remark")?.value || "",
    };
    try {
      if (noteEditing) {
        await api(`/notes/${encodeURIComponent(noteEditing)}/edit`, body);
        if (result) result.textContent = "札记已改。";
      } else {
        const { project, block, paragraph } = getSelection();
        if (project) body.project = project;
        if (project && block) body.block = block;
        if (project && block && paragraph) body.paragraph = paragraph;
        await api("/notes", body);
        if (result) result.textContent = "已记下札记。可在左侧「并入草稿」并入当前项目的上下文。";
      }
      result?.classList?.remove?.("error");
      reset();
      await load();
    } catch (e) {
      if (result) {
        result.textContent = `保存失败：${e.message}`;
        result.classList?.add?.("error");
      }
    }
  });

  return { load, reset, onAction };
}
