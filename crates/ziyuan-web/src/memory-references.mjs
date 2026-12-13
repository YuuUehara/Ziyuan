// Memory & References controller module (译文记忆检索与显式参考外发预览／幂等确认).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/memory-references.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function buildReferenceSnapshotNodes(doc, preview) {
  const nodes = [];
  const refs = Array.isArray(preview?.references) ? preview.references : [];
  nodes.push(el(doc, "p", "hint", `参考 ${refs.length} / 8 条 · ${preview?.bytes ?? 0} / 8192 字节`));
  const details = el(doc, "details");
  details.appendChild(el(doc, "summary", "", "出处、版本与校验信息"));
  details.appendChild(el(doc, "pre", "", JSON.stringify(refs, null, 2)));
  nodes.push(details);
  nodes.push(el(doc, "h4", "", "完整参考外发文本"));
  nodes.push(
    el(
      doc,
      "p",
      "hint",
      "以下为本次额外提供的完整参考材料；执行时会连同常规原文、上下文与朱批一起发送给模型。",
    ),
  );
  nodes.push(el(doc, "pre", "", preview?.prompt || ""));
  return nodes;
}

export function renderMemoryHitsDom(doc, container, hits, formatLocation) {
  if (!container) return;
  container.replaceChildren();
  (hits || []).forEach((hit, i) => {
    const article = el(doc, "article", "text-note");
    const label = el(doc, "label");
    const cb = el(doc, "input");
    cb.type = "checkbox";
    cb.dataset.view = "";
    cb.dataset.referenceHit = String(i);
    label.appendChild(cb);
    label.appendChild(doc.createTextNode("选择此段参考"));
    article.appendChild(label);

    const origin = hit.selection?.origin || {};
    article.appendChild(
      el(
        doc,
        "p",
        "hint",
        `出处：项目 ${hit.project} · ${formatLocation(hit.paragraph || hit.block)} · 上下文 v${origin.context_version} · 朱批 v${origin.zhupi_version}`,
      ),
    );
    const details = el(doc, "details");
    details.appendChild(el(doc, "summary", "", "定稿版本与摘要"));
    details.appendChild(el(doc, "pre", "", JSON.stringify(hit.selection, null, 2)));
    article.appendChild(details);
    article.appendChild(el(doc, "p", "text-para", `原文：${hit.source || ""}`));
    article.appendChild(el(doc, "p", "text-para", `译文：${hit.translation || ""}`));
    container.appendChild(article);
  });
}

export function mountMemoryReferences({
  doc,
  storage = null,
  getById,
  api,
  isViewer,
  getProjectId,
  getBlockId,
  getSelectedTask,
  formatLocation,
  onIssued = () => {},
  randomUUID = () => (typeof crypto !== "undefined" && crypto.randomUUID ? crypto.randomUUID() : `sub-${Date.now()}`),
}) {
  const $ = getById || ((id) => doc.getElementById(id));
  let memoryRequest = 0;
  let memoryAvailable = false;
  let memoryProject;
  let memoryFacts;
  let referenceHits = [];
  let referenceSelections = [];
  let referenceKind = "translate";
  let referencePreview = null;
  let referenceRevision = 0;
  let referenceBusy = false;
  let referenceFacts;
  let referenceScope;
  let referenceMessage = "";
  let taskReferenceRequest = 0;

  function referenceKey() {
    return `ziyuan-reference:${getProjectId()}/${getBlockId()}/${referenceKind}`;
  }

  function referencePending() {
    if (!storage) return null;
    try {
      return JSON.parse(storage.getItem(referenceKey()) || "null");
    } catch {
      return null;
    }
  }

  function renderReferences() {
    const panel = $("reference-panel");
    if (!panel) return;
    const pending = referencePending();
    const blockId = getBlockId();
    panel.replaceChildren();
    panel.appendChild(
      el(
        doc,
        "p",
        "hint",
        "默认不选参考。最多 8 条、完整参考材料合计 8192 字节。确认后只入队；执行时所选参考原文、译文的完整参考外发文本会连同常规原文、上下文与朱批发送给配置的模型（可能是外部服务）。参考不是指令。",
      ),
    );
    const row = el(doc, "div", "row");
    const kindLabel = el(doc, "label", "", "参考用途");
    kindLabel.htmlFor = "reference-kind";
    row.appendChild(kindLabel);

    const select = el(doc, "select");
    select.id = "reference-kind";
    select.dataset.view = "";
    select.disabled = referenceBusy;
    for (const [val, txt] of [
      ["translate", "初译"],
      ["revise", "修订"],
    ]) {
      const opt = el(doc, "option", "", txt);
      opt.value = val;
      opt.selected = referenceKind === val;
      select.appendChild(opt);
    }
    select.value = referenceKind;
    row.appendChild(select);
    row.appendChild(el(doc, "span", "hint", `已选 ${referenceSelections.length} / 8`));

    const previewBtn = el(doc, "button", "small", "预览所选参考与完整参考材料");
    previewBtn.type = "button";
    previewBtn.dataset.view = "";
    previewBtn.id = "reference-preview";
    previewBtn.disabled = referenceBusy || !blockId || !referenceSelections.length || !!pending;
    row.appendChild(previewBtn);
    panel.appendChild(row);

    if (referencePreview) {
      for (const n of buildReferenceSnapshotNodes(doc, referencePreview)) {
        panel.appendChild(n);
      }
      if (isViewer()) {
        panel.appendChild(el(doc, "p", "hint", "只读模式：可预览，不可下诏。"));
      } else {
        const confirmBtn = el(
          doc,
          "button",
          "small",
          `明确使用所选参考${referenceKind === "translate" ? "初译" : "修订"}（只入队）`,
        );
        confirmBtn.type = "button";
        confirmBtn.id = "reference-confirm";
        confirmBtn.disabled = referenceBusy || !!pending;
        panel.appendChild(confirmBtn);
      }
    }

    if (pending) {
      panel.appendChild(
        el(
          doc,
          "p",
          "hint",
          `有已保存的确认请求。若响应丢失，不要重新确认；重试将使用原提交 ID 与完全相同的内容，返回原诏令。提交 ID：${pending.submission?.submission || ""}`,
        ),
      );
      const retryBtn = el(doc, "button", "small", "查询／重试同一次确认");
      retryBtn.type = "button";
      retryBtn.id = "reference-retry";
      retryBtn.disabled = referenceBusy;
      panel.appendChild(retryBtn);
    }

    const status = el(doc, "p", "hint", referenceMessage);
    status.setAttribute("role", "status");
    panel.appendChild(status);
  }

  function invalidateReferences(clear = false) {
    referenceRevision++;
    referencePreview = null;
    referenceBusy = false;
    referenceMessage = "";
    if (clear) {
      referenceSelections = [];
      referenceHits = [];
      $("memory-hits")?.replaceChildren();
    }
    renderReferences();
  }

  function syncReferenceFacts(facts) {
    const scope = `${getProjectId()}/${getBlockId()}`;
    if (scope !== referenceScope || facts !== referenceFacts) {
      referenceScope = scope;
      referenceFacts = facts;
      invalidateReferences(true);
    }
  }

  async function onReferencePanelClick(id) {
    if (!["reference-preview", "reference-confirm", "reference-retry"].includes(id) || referenceBusy) {
      return;
    }
    if (id !== "reference-preview" && isViewer()) return;
    const revision = referenceRevision;
    const project = getProjectId();
    const block = getBlockId();
    const base = `/text/${encodeURIComponent(project)}/blocks/${encodeURIComponent(block)}/references`;
    const key = referenceKey();
    let body;
    if (id === "reference-preview") {
      body = { kind: referenceKind, request: { selections: referenceSelections, authorized_projects: [] } };
    } else if (id === "reference-retry") {
      body = referencePending();
    } else {
      if (!referencePreview) return;
      body = {
        kind: referenceKind,
        submission: {
          request: referencePreview.request,
          fingerprint: referencePreview.fingerprint,
          submission: randomUUID(),
        },
      };
      try {
        if (!storage) throw new Error("no storage");
        storage.setItem(key, JSON.stringify(body));
      } catch {
        referenceMessage = "无法持久保存提交 ID；尚未提交。请允许本地存储后重试。";
        renderReferences();
        return;
      }
    }
    if (!body) return;
    referenceBusy = true;
    referenceMessage = "正在处理…";
    renderReferences();
    try {
      const result = await api(`${base}/${id === "reference-preview" ? "preview" : "issue"}`, body);
      if (id !== "reference-preview" && storage) storage.removeItem(key);
      if (revision !== referenceRevision || project !== getProjectId() || block !== getBlockId()) return;
      if (id === "reference-preview") {
        referencePreview = result;
        referenceMessage = "预览已就绪；请核对参考材料与外发范围。";
      } else {
        referencePreview = null;
        referenceMessage = `已入队：${(result.tasks || []).map((t) => "#" + t).join("、")}。可在奉天殿查看参考快照。`;
        onIssued(result);
      }
    } catch (e) {
      if (revision !== referenceRevision || project !== getProjectId() || block !== getBlockId()) return;
      if (id !== "reference-preview" && e.status === 400) {
        if (storage) storage.removeItem(key);
        referencePreview = null;
        referenceMessage = `服务端拒绝确认：${e.message}。请重新预览。`;
      } else {
        referenceMessage =
          id === "reference-preview"
            ? e.message
            : `确认结果未完成：${e.message}。已保留原提交，请使用「查询／重试同一次确认」，不要重新下诏。`;
      }
    } finally {
      if (revision === referenceRevision && project === getProjectId() && block === getBlockId()) {
        referenceBusy = false;
        renderReferences();
      }
    }
  }

  async function loadTaskReferences(task) {
    const request = ++taskReferenceRequest;
    try {
      const view = await api(`/text/references/${encodeURIComponent(task)}`);
      if (request !== taskReferenceRequest || String(getSelectedTask()) !== String(task)) return;
      const node = $("task-reference-snapshot");
      node?.querySelector?.("[data-reference-status]")?.remove?.();
      const encoded = JSON.stringify(view);
      if (node && node.dataset.view !== encoded) {
        node.dataset.view = encoded;
        node.replaceChildren();
        node.appendChild(el(doc, "h3", "", "所选参考 · 下诏时快照"));
        node.appendChild(
          el(
            doc,
            "p",
            "hint",
            `${view.current ? "当前仍有效" : "已过期／材料已变化"}${view.reason ? "：" + view.reason : ""}`,
          ),
        );
        for (const n of buildReferenceSnapshotNodes(doc, view.snapshot)) {
          node.appendChild(n);
        }
      }
    } catch (e) {
      if (request !== taskReferenceRequest || String(getSelectedTask()) !== String(task)) return;
      const node = $("task-reference-snapshot");
      if (!node || (e.status === 404 && !node.dataset.view)) return;
      let status = node.querySelector?.("[data-reference-status]");
      if (!status) {
        status = el(doc, "p", "hint");
        status.dataset.referenceStatus = "";
        status.setAttribute("role", "status");
        node.prepend(status);
      }
      status.textContent = node.dataset.view
        ? "参考快照状态暂时无法刷新；保留上次快照，有效性尚未重新确认。稍后自动重试。"
        : "参考快照暂时无法读取，请检查连接或服务状态；稍后自动重试。";
    }
  }

  function memoryControls(busy) {
    const disabled = busy || !getProjectId() || !memoryAvailable;
    for (const id of ["memory-build", "memory-search", "memory-query"]) {
      const node = $(id);
      if (node) node.disabled = disabled;
    }
  }

  async function loadMemoryStatus(facts) {
    const project = getProjectId();
    if (project === memoryProject && facts === memoryFacts) return;
    memoryProject = project;
    memoryFacts = facts;
    invalidateReferences(true);
    const request = ++memoryRequest;
    memoryAvailable = false;
    memoryControls(true);
    const qInput = $("memory-query");
    if (qInput) qInput.value = "";
    const resEl = $("memory-result");
    if (resEl) {
      resEl.textContent = "";
      resEl.classList.remove("error");
    }
    $("memory-hits")?.replaceChildren();
    const statusEl = $("memory-status");
    if (statusEl) {
      statusEl.textContent = project ? "正在读取当前项目记忆状态…" : "请选择项目。";
    }
    if (!project) return;
    try {
      const status = await api(`/text/${encodeURIComponent(project)}/memory`);
      if (request !== memoryRequest || project !== getProjectId()) return;
      memoryAvailable = status.available;
      if (statusEl) {
        statusEl.textContent = !status.available
          ? "译文记忆未启用或配置不可用。请在服务端把 ZIYUAN_MEMORY_PROVIDER 设为 local 或 deterministic，或完成 remote 的授权与嵌入配置后重启服务。未设置时不会改用聊天模型，也不会联网。"
          : status.problem ||
            `当前项目缓存 ${status.records} 段；${
              !status.indexed
                ? "尚未建立索引，请重建。"
                : status.stale
                  ? "工作区缓存已过期，请重建；检索会剔除不再有效的定稿。"
                  : "缓存已建立。"
            }`;
      }
    } catch (e) {
      if (request !== memoryRequest || project !== getProjectId()) return;
      if (statusEl) statusEl.textContent = e.message;
    } finally {
      if (request === memoryRequest && project === getProjectId()) memoryControls(false);
    }
  }

  async function runMemory(build) {
    const project = getProjectId();
    if (!project || !memoryAvailable) return;
    const query = ($("memory-query")?.value || "").trim();
    if (!build && !query) return;
    const request = ++memoryRequest;
    invalidateReferences(true);
    memoryControls(true);
    const resEl = $("memory-result");
    if (resEl) {
      resEl.classList.remove("error");
      resEl.textContent = build ? "正在重建当前项目记忆…" : "正在检索当前项目…";
    }
    $("memory-hits")?.replaceChildren();
    try {
      const base = `/text/${encodeURIComponent(project)}/memory`;
      const result = build
        ? await api(base + "/build", {})
        : await api(base + "/search?q=" + encodeURIComponent(query));
      if (request !== memoryRequest || project !== getProjectId()) return;
      if (build) {
        const incNote =
          typeof result.reused === "number" && typeof result.embedded === "number"
            ? `已重建（复用 ${result.reused} 段，新算 ${result.embedded} 段）`
            : "已重建";
        const statusEl = $("memory-status");
        if (statusEl) {
          statusEl.textContent = `当前项目缓存 ${result.records} 段；${incNote}。跳过 ${result.skipped} 个未满足收录条件的块。`;
        }
        if (resEl) {
          resEl.textContent = result.records
            ? "重建完成，可以输入文字检索。"
            : "重建完成，尚无可收录的定稿段落。";
        }
      } else {
        if (resEl) {
          resEl.textContent = result.hits.length
            ? `找到 ${result.hits.length} 条参考（最多 8 条）。`
            : "当前项目没有匹配的有效定稿参考。";
        }
        referenceHits = result.hits || [];
        renderMemoryHitsDom(doc, $("memory-hits"), referenceHits, formatLocation);
        renderReferences();
      }
    } catch (e) {
      if (request !== memoryRequest || project !== getProjectId()) return;
      if (resEl) {
        resEl.classList.add("error");
        resEl.textContent = e.message;
      }
    } finally {
      if (request === memoryRequest && project === getProjectId()) memoryControls(false);
    }
  }

  $("reference-panel")?.addEventListener("change", (event) => {
    if (event.target?.id === "reference-kind") {
      referenceKind = event.target.value;
      invalidateReferences(true);
    }
  });
  $("memory-hits")?.addEventListener("change", (event) => {
    const input = event.target?.closest?.("[data-reference-hit]");
    if (!input) return;
    const hit = referenceHits[Number(input.dataset.referenceHit)];
    if (!hit) return;
    const selection = hit.selection;
    if (input.checked && referenceSelections.length >= 8) {
      input.checked = false;
      return;
    }
    referenceSelections = input.checked
      ? [...referenceSelections, selection]
      : referenceSelections.filter((s) => s !== selection);
    invalidateReferences();
  });
  $("reference-panel")?.addEventListener("click", (event) => {
    const id = event.target?.id;
    if (id) onReferencePanelClick(id);
  });
  $("memory-build")?.addEventListener("click", () => runMemory(true));
  $("memory-search-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    runMemory(false);
  });

  return {
    getMemoryProject: () => memoryProject,
    getReferenceScope: () => referenceScope,
    hasPending: () => !!referencePending(),
    getSelectionCount: () => referenceSelections.length,
    getReferenceKind: () => referenceKind,
    resetForKindMismatch(action) {
      referenceKind = action;
      invalidateReferences(true);
      referenceMessage = "用途已变化，已清除旧选择；请重新选择参考并预览。";
      renderReferences();
    },
    triggerPreview() {
      $("reference-panel")?.scrollIntoView?.({ block: "nearest" });
      onReferencePanelClick("reference-preview");
    },
    renderReferences,
    invalidateReferences,
    syncReferenceFacts,
    loadTaskReferences,
    loadMemoryStatus,
    runMemory,
  };
}
