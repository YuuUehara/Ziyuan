// Controlled batch translation/review enqueue preview & confirmation panel.
// Pure DOM rendering (createElement / textContent). Shared between `/assets/batch-enqueue.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function buildBatchRequest({ kind = "translate", chapter = "", limit = 20 }) {
  const parsedLimit = Number(limit);
  const req = {
    kind: kind === "review" ? "review" : "translate",
    chapter: String(chapter || "").trim() || null,
    states: [],
    limit: Number.isFinite(parsedLimit) && parsedLimit >= 1 ? Math.min(50, Math.floor(parsedLimit)) : 20,
  };
  return req;
}

export function renderBatchPreviewDom({
  doc,
  host,
  preview,
  viewer = false,
  formatLocation = (id) => String(id ?? ""),
  onConfirm = () => {},
}) {
  if (!host) return;
  host.replaceChildren();
  if (!preview) return;

  const summary = el(
    doc,
    "p",
    "hint",
    `${preview.kind_label}预览：选中 ${preview.selected_count} / 符合 ${preview.total_matching} 块${preview.truncated ? `（按上限 ${preview.limit} 截断）` : ""}，预计 ${preview.estimated_tasks} 件诏令 · 原文 ${preview.total_source_chars} 字 · 粗略估算输入约 ${preview.estimated_input_tokens} / 输出约 ${preview.estimated_output_tokens} tokens · 指纹 ${preview.fingerprint}`,
  );
  host.appendChild(summary);

  const list = Array.isArray(preview.candidates) ? preview.candidates : [];
  if (!list.length) {
    host.appendChild(el(doc, "p", "hint", "当前筛选条件下没有可入队的空闲块。"));
    return;
  }

  const ul = el(doc, "ul", "text-glossary");
  for (const c of list) {
    const li = el(doc, "li");
    li.appendChild(el(doc, "b", "", formatLocation(c.block)));
    li.appendChild(
      doc.createTextNode(
        `（${c.state_label} · ${c.paragraphs} 段 · ${c.source_chars} 字 · 约 ${c.estimated_input_tokens}+${c.estimated_output_tokens} tokens）`,
      ),
    );
    ul.appendChild(li);
  }
  host.appendChild(ul);
  host.appendChild(el(doc, "p", "hint", preview.notice || ""));

  if (viewer) {
    host.appendChild(el(doc, "p", "hint", "观政只读模式：仅可预览，不可批量入队。"));
  } else {
    const actions = el(doc, "div", "actions");
    const btn = el(
      doc,
      "button",
      "small primary",
      `确认入队 ${preview.selected_count} 块（${preview.estimated_tasks} 件诏令，只入队不自动执行）`,
    );
    btn.type = "button";
    btn.id = "batch-issue-confirm";
    btn.addEventListener("click", () => onConfirm(preview));
    actions.appendChild(btn);
    host.appendChild(actions);
  }
}

export function createBatchEnqueueController({
  doc,
  getById,
  getProjectId,
  getProject,
  isViewer,
  apiCall,
  formatLocation,
  formatError,
  onIssued = () => {},
}) {
  const $ = getById || ((id) => doc.getElementById(id));
  let latestPreview = null;
  let latestReq = null;
  let busy = false;

  function syncChapters(project) {
    const sel = $("batch-chapter");
    if (!sel) return;
    const prev = sel.value;
    sel.replaceChildren();
    const all = el(doc, "option", "", "全书按章序");
    all.value = "";
    sel.appendChild(all);
    for (const ch of project?.outline || []) {
      const opt = el(
        doc,
        "option",
        "",
        `${formatLocation(ch.chapter)}${ch.title || ch.source_name ? " · " + (ch.title || ch.source_name) : ""}`,
      );
      opt.value = ch.chapter;
      sel.appendChild(opt);
    }
    sel.value = [...(sel.options || [])].some((o) => o.value === prev) ? prev : "";
  }

  function reset(projectId) {
    latestPreview = null;
    latestReq = null;
    syncChapters(getProject());
    const status = $("batch-status");
    if (status) {
      status.textContent = projectId
        ? "先点「推演预览」核对块范围、字数与粗略 token 估算，再确认入队。"
        : "选择项目后可预览受控批量入队。";
    }
    $("batch-result")?.replaceChildren();
  }

  async function runPreview() {
    const project = getProjectId();
    const status = $("batch-status");
    if (!project) {
      if (status) status.textContent = "请先选择项目。";
      return null;
    }
    if (busy) return null;
    busy = true;
    const req = buildBatchRequest({
      kind: $("batch-kind")?.value || "translate",
      chapter: $("batch-chapter")?.value || "",
      limit: $("batch-limit")?.value || 20,
    });
    if (status) status.textContent = "正在推演批量入队范围与估算…";
    try {
      const preview = await apiCall(`/text/${encodeURIComponent(project)}/batch/preview`, req);
      if (project !== getProjectId()) return null;
      latestPreview = preview;
      latestReq = req;
      if (status) {
        status.textContent = preview.selected_count
          ? `推演完成（指纹 ${preview.fingerprint}）；核对无误后再点下方确认入队。`
          : "当前筛选条件下没有可入队的空闲块。";
      }
      renderBatchPreviewDom({
        doc,
        host: $("batch-result"),
        preview,
        viewer: isViewer(),
        formatLocation,
        onConfirm: (p) => runIssue(p),
      });
      return preview;
    } catch (e) {
      if (project === getProjectId() && status) {
        status.textContent = "批量推演预览失败：" + formatError(e);
      }
      return null;
    } finally {
      busy = false;
    }
  }

  async function runIssue(preview) {
    const project = getProjectId();
    const status = $("batch-status");
    if (!project || !preview || !latestReq || isViewer() || busy) return null;
    busy = true;
    if (status) status.textContent = "正在核对指纹并批量入队…";
    try {
      const outcome = await apiCall(`/text/${encodeURIComponent(project)}/batch/issue`, {
        ...latestReq,
        confirm: preview.fingerprint,
      });
      if (project !== getProjectId()) return null;
      latestPreview = null;
      $("batch-result")?.replaceChildren();
      const totalTasks = (outcome.issued || []).reduce((acc, [, ids]) => acc + ids.length, 0);
      if (status) {
        status.textContent = `已入队 ${outcome.issued?.length || 0} 块（共 ${totalTasks} 件诏令${outcome.errors?.length ? `，失败 ${outcome.errors.length} 块` : ""}）。请前往奉天殿批红／执行，完成后人工核对准奏。`;
      }
      onIssued(outcome);
      return outcome;
    } catch (e) {
      if (project === getProjectId() && status) {
        status.textContent = "批量入队失败：" + formatError(e);
      }
      return null;
    } finally {
      busy = false;
    }
  }

  $("batch-preview-run")?.addEventListener("click", runPreview);

  return { reset, syncChapters, runPreview, getLatestPreview: () => latestPreview };
}
