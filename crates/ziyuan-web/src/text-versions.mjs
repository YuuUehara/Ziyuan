// Translation block version snapshots: list, read-only word-level diff drawer against current/draft, manual snapshot, and explicit prune.
// Pure DOM rendering (createElement / textContent). Shared between `/assets/text-versions.mjs` and `node --test`.

export const VERSION_STATE_LABELS = Object.freeze({
  draft: "草稿",
  approved: "准奏",
  finalized: "定稿",
  manual: "手工",
});

export const VERSION_CHANGE_LABELS = Object.freeze({
  added: "新增",
  removed: "删除",
  changed: "改写",
  markup: "标记",
});

export function versionStateLabel(kind) {
  return VERSION_STATE_LABELS[kind] || String(kind || "");
}

export function versionTime(ms) {
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return String(ms);
  }
}

export function formatVersionOptionLabel(version) {
  const state = versionStateLabel(version?.state);
  const label = version?.label ? ` · ${version.label}` : "";
  return `${state}${label} · ${versionTime(version?.created_ms)}`;
}

export function formatVersionDiffChange(change, formatLocation = (id) => String(id || "")) {
  const loc = formatLocation(change?.paragraph);
  const kind = VERSION_CHANGE_LABELS[change?.kind] || String(change?.kind || "");
  let text = `${loc} · ${kind}`;
  if (change?.kind === "changed") {
    text += `：${change.old || ""} → ${change.new || ""}`;
  } else if (change?.kind === "added") {
    text += `：${change.new || ""}`;
  } else if (change?.kind === "removed") {
    text += `：${change.old || ""}`;
  }
  return text;
}

/**
 * 将中英文混合文本切分为词/字级 token：英文数字按词保留，汉字与标点逐字切分，空格独立保留。
 */
export function tokenizeForDiff(text) {
  const s = String(text ?? "");
  if (!s) return [];
  const matches = s.match(/[A-Za-z0-9_']+|\s+|./gu);
  return matches || [];
}

/**
 * 计算两段译文之间的词/字级差异序列（`{ kind: "equal" | "del" | "ins", text }`）。
 * 先剥离共同前后缀并限制 DP 矩阵规模，确保超长段落也能即时响应、不卡顿浏览器。
 */
export function computeWordDiff(oldText, newText, maxMatrixCells = 120_000) {
  const a = tokenizeForDiff(oldText);
  const b = tokenizeForDiff(newText);
  let prefix = 0;
  while (prefix < a.length && prefix < b.length && a[prefix] === b[prefix]) {
    prefix++;
  }
  let suffix = 0;
  while (
    suffix < a.length - prefix &&
    suffix < b.length - prefix &&
    a[a.length - 1 - suffix] === b[b.length - 1 - suffix]
  ) {
    suffix++;
  }

  const midA = a.slice(prefix, a.length - suffix);
  const midB = b.slice(prefix, b.length - suffix);
  const rawOps = [];

  if (prefix > 0) {
    rawOps.push({ kind: "equal", text: a.slice(0, prefix).join("") });
  }

  if (midA.length === 0 && midB.length === 0) {
    // 仅由共同前后缀构成。
  } else if (midA.length === 0) {
    rawOps.push({ kind: "ins", text: midB.join("") });
  } else if (midB.length === 0) {
    rawOps.push({ kind: "del", text: midA.join("") });
  } else if (midA.length * midB.length > maxMatrixCells) {
    // 极大段落降级为整段旧/新替换，避免二次内存开销。
    rawOps.push({ kind: "del", text: midA.join("") });
    rawOps.push({ kind: "ins", text: midB.join("") });
  } else {
    const n = midA.length;
    const m = midB.length;
    const cols = m + 1;
    const dp = new Uint32Array((n + 1) * cols);
    for (let i = n - 1; i >= 0; i--) {
      const rowOff = i * cols;
      const nextOff = (i + 1) * cols;
      for (let j = m - 1; j >= 0; j--) {
        if (midA[i] === midB[j]) {
          dp[rowOff + j] = dp[nextOff + j + 1] + 1;
        } else {
          const down = dp[nextOff + j];
          const right = dp[rowOff + j + 1];
          dp[rowOff + j] = down >= right ? down : right;
        }
      }
    }
    let i = 0;
    let j = 0;
    while (i < n || j < m) {
      if (i < n && j < m && midA[i] === midB[j]) {
        rawOps.push({ kind: "equal", text: midA[i] });
        i++;
        j++;
      } else if (i < n && (j === m || dp[(i + 1) * cols + j] >= dp[i * cols + j + 1])) {
        rawOps.push({ kind: "del", text: midA[i] });
        i++;
      } else {
        rawOps.push({ kind: "ins", text: midB[j] });
        j++;
      }
    }
  }

  if (suffix > 0) {
    rawOps.push({ kind: "equal", text: a.slice(a.length - suffix).join("") });
  }

  // 合并相邻同类操作，减少 DOM 节点数量。
  const merged = [];
  for (const op of rawOps) {
    if (!op.text) continue;
    const prev = merged[merged.length - 1];
    if (prev && prev.kind === op.kind) prev.text += op.text;
    else merged.push({ kind: op.kind, text: op.text });
  }
  return merged;
}

export function diffCharStats(ops) {
  let removed = 0;
  let added = 0;
  for (const op of ops || []) {
    const len = [...String(op.text || "")].length;
    if (op.kind === "del") removed += len;
    else if (op.kind === "ins") added += len;
  }
  return { removed, added };
}

export function renderVersionDiffView({
  doc = globalThis.document,
  host,
  statusEl,
  result,
  formatLocation = (id) => String(id || ""),
}) {
  if (!host) return;
  host.replaceChildren();
  const changes = Array.isArray(result?.changes) ? result.changes : [];
  if (statusEl) {
    statusEl.textContent = changes.length
      ? `${changes.length} 处差异（对比${result?.against === "draft" ? "草稿" : "现行译稿"}；红删绿增，标记仅指译文相同、标记有变）。`
      : "没有差异。";
  }
  for (const change of changes) {
    const kind = String(change?.kind || "");
    const loc = formatLocation(change?.paragraph);
    const kindLabel = VERSION_CHANGE_LABELS[kind] || kind;
    const card = doc.createElement("article");
    card.className = `vdiff-item vdiff-kind-${kind || "other"}`;

    const head = doc.createElement("header");
    head.className = "vdiff-head";
    const title = doc.createElement("span");
    title.className = "vdiff-loc";
    title.textContent = `${loc} · ${kindLabel}`;
    head.append(title);

    if (kind === "changed") {
      const ops = computeWordDiff(change.old || "", change.new || "");
      const stats = diffCharStats(ops);
      const statEl = doc.createElement("span");
      statEl.className = "vdiff-stats";
      statEl.textContent = `-${stats.removed} / +${stats.added} 字`;
      head.append(statEl);
      card.append(head);

      const inline = doc.createElement("div");
      inline.className = "vdiff-inline";
      for (const op of ops) {
        const node = doc.createElement(
          op.kind === "del" ? "del" : op.kind === "ins" ? "ins" : "span",
        );
        node.className =
          op.kind === "del" ? "vdiff-del" : op.kind === "ins" ? "vdiff-ins" : "vdiff-eq";
        node.textContent = op.text;
        inline.append(node);
      }
      card.append(inline);

      const details = doc.createElement("details");
      details.className = "vdiff-pair";
      const summary = doc.createElement("summary");
      summary.textContent = "双栏原文对照";
      const grid = doc.createElement("div");
      grid.className = "vdiff-pair-grid";

      const oldCol = doc.createElement("div");
      oldCol.className = "vdiff-col vdiff-col-old";
      const oldLbl = doc.createElement("strong");
      oldLbl.textContent = "快照旧稿";
      const oldText = doc.createElement("p");
      oldText.textContent = String(change.old || "");
      oldCol.append(oldLbl, oldText);

      const newCol = doc.createElement("div");
      newCol.className = "vdiff-col vdiff-col-new";
      const newLbl = doc.createElement("strong");
      newLbl.textContent = result?.against === "draft" ? "当前草稿" : "现行译稿";
      const newText = doc.createElement("p");
      newText.textContent = String(change.new || "");
      newCol.append(newLbl, newText);

      grid.append(oldCol, newCol);
      details.append(summary, grid);
      card.append(details);
    } else if (kind === "added") {
      card.append(head);
      const body = doc.createElement("div");
      body.className = "vdiff-inline";
      const ins = doc.createElement("ins");
      ins.className = "vdiff-ins";
      ins.textContent = String(change.new || "");
      body.append(ins);
      card.append(body);
    } else if (kind === "removed") {
      card.append(head);
      const body = doc.createElement("div");
      body.className = "vdiff-inline";
      const del = doc.createElement("del");
      del.className = "vdiff-del";
      del.textContent = String(change.old || "");
      body.append(del);
      card.append(body);
    } else if (kind === "markup") {
      card.append(head);
      const note = doc.createElement("p");
      note.className = "hint";
      note.textContent = "译文文字未变，仅注音、着重或粗斜体标记有变动。";
      card.append(note);
    } else {
      card.append(head);
      const row = doc.createElement("p");
      row.textContent = formatVersionDiffChange(change, formatLocation);
      card.append(row);
    }

    host.append(card);
  }
}

export function createTextVersionsController({
  doc = globalThis.document,
  getScope = () => ({ project: null, block: null }),
  isViewer = () => true,
  apiCall,
  confirmAction = (msg) => globalThis.confirm(msg),
  formatLocation = (id) => String(id || ""),
  getElement = (id) => doc.getElementById(id),
}) {
  let versions = [];
  let lastLoadedKey = "";
  let requestSeq = 0;
  let bound = false;

  function versionBase(project, block) {
    return `/text/${encodeURIComponent(project || "")}/blocks/${encodeURIComponent(block || "")}`;
  }

  function setSelectOptions(listEl, items, placeholder) {
    listEl.replaceChildren();
    if (!items.length) {
      const opt = doc.createElement("option");
      opt.value = "";
      opt.textContent = placeholder;
      listEl.append(opt);
      return;
    }
    for (const v of items) {
      const opt = doc.createElement("option");
      opt.value = String(v.id || "");
      opt.textContent = formatVersionOptionLabel(v);
      listEl.append(opt);
    }
  }

  function renderButtons() {
    const { block } = getScope();
    const viewer = Boolean(isViewer());
    const has = versions.length > 0;
    for (const [id, disabled] of [
      ["version-compare-current", !has],
      ["version-compare-draft", !has],
      ["version-save", viewer || !block],
      ["version-prune", viewer || !has],
    ]) {
      const btn = getElement(id);
      if (btn) btn.disabled = disabled;
    }
  }

  async function load() {
    const { project, block } = getScope();
    const ticket = ++requestSeq;
    const list = getElement("version-list");
    const status = getElement("version-status");
    const diff = getElement("version-diff");
    if (!list) return;
    if (!project || !block) {
      versions = [];
      lastLoadedKey = "";
      list.replaceChildren();
      list.disabled = true;
      if (status) status.textContent = "选中一组译稿后，可查看它的版本记录。";
      diff?.replaceChildren();
      renderButtons();
      return;
    }
    const prevSelected = list.value;
    const prevScopeKey = `${project}/${block}:`;
    const sameScope = lastLoadedKey.startsWith(prevScopeKey);
    if (!sameScope) {
      list.disabled = true;
      if (status) status.textContent = "正在读取快照…";
    }
    try {
      const result = await apiCall(`${versionBase(project, block)}/versions?t=${Date.now()}`);
      const cur = getScope();
      if (ticket !== requestSeq || project !== cur.project || block !== cur.block) return;
      versions = Array.isArray(result?.versions) ? result.versions : [];
      const nextKey = `${project}/${block}:${versions.map((v) => v.id).join(",")}`;
      const unchanged = nextKey === lastLoadedKey && sameScope;
      lastLoadedKey = nextKey;
      if (unchanged && prevSelected && versions.some((v) => String(v.id || "") === prevSelected)) {
        list.disabled = !versions.length;
        renderButtons();
        return;
      }
      if (versions.length) {
        setSelectOptions(list, versions.slice().reverse(), "");
        if (sameScope && prevSelected && versions.some((v) => String(v.id || "") === prevSelected)) {
          list.value = prevSelected;
        }
      } else {
        setSelectOptions(list, [], "（尚无快照）");
      }
      list.disabled = !versions.length;
      if (status) {
        status.textContent = versions.length
          ? `共 ${versions.length} 份；自动快照每态留最新 3 份。`
          : "尚无快照。保存草稿或准奏／定稿后留存，也可点「保存当前快照」。";
      }
      if (!unchanged) diff?.replaceChildren();
      renderButtons();
    } catch (e) {
      if (ticket !== requestSeq) return;
      versions = [];
      lastLoadedKey = "";
      setSelectOptions(list, [], "（读取失败）");
      list.disabled = true;
      if (status) status.textContent = "读取快照失败：" + (e?.body?.error || e?.message || e);
      renderButtons();
    }
  }

  async function compare(against) {
    const { project, block } = getScope();
    const list = getElement("version-list");
    const status = getElement("version-status");
    const id = list?.value;
    if (!project || !block || !id) {
      if (status) status.textContent = "没有可比较的快照。";
      return;
    }
    if (status) status.textContent = "正在比较…";
    try {
      const result = await apiCall(`${versionBase(project, block)}/versions/${encodeURIComponent(id)}?against=${against}`);
      const cur = getScope();
      if (project !== cur.project || block !== cur.block) return;
      renderVersionDiffView({
        doc,
        host: getElement("version-diff"),
        statusEl: status,
        result,
        formatLocation,
      });
    } catch (e) {
      if (status) status.textContent = "比较失败：" + (e?.body?.error || e?.message || e);
    }
  }

  async function save() {
    const { project, block } = getScope();
    const status = getElement("version-status");
    if (!project || !block || isViewer()) return;
    try {
      const result = await apiCall(`${versionBase(project, block)}/versions`, { label: "" });
      if (status) status.textContent = `已保存快照 ${result?.version?.id || ""}（手工）。`;
      lastLoadedKey = "";
      await load();
    } catch (e) {
      if (status) status.textContent = "保存快照失败：" + (e?.body?.error || e?.message || e);
    }
  }

  async function prune() {
    const { project, block } = getScope();
    const status = getElement("version-status");
    if (!project || !block || isViewer()) return;
    try {
      const preview = await apiCall(`${versionBase(project, block)}/versions/prune`, { keep: 3, dry_run: true });
      const candidates = Array.isArray(preview?.candidates) ? preview.candidates : [];
      if (!candidates.length) {
        if (status) status.textContent = "没有可清理的快照（自动快照每态留最新 3 份，手工快照默认保留）。";
        return;
      }
      const ok = confirmAction(
        `将删除 ${candidates.length} 份旧快照（自动快照每态留最新 3 份，手工快照默认保留）：\n\n` +
        candidates.join("\n") + "\n\n继续删除？"
      );
      if (!ok) {
        if (status) status.textContent = "已取消清理，未删除任何快照。";
        return;
      }
      const done = await apiCall(`${versionBase(project, block)}/versions/prune`, { keep: 3, dry_run: false });
      const deletedCount = Array.isArray(done?.deleted) ? done.deleted.length : 0;
      if (status) status.textContent = `已删除 ${deletedCount} 份，保留 ${done?.kept ?? 0} 份。`;
      lastLoadedKey = "";
      await load();
    } catch (e) {
      if (status) status.textContent = "清理失败：" + (e?.body?.error || e?.message || e);
    }
  }

  function bindEvents() {
    if (bound) return;
    bound = true;
    getElement("version-list")?.addEventListener("change", () => {
      getElement("version-diff")?.replaceChildren();
      const status = getElement("version-status");
      if (status) status.textContent = "选择快照后点「对比现行译稿」或「对比草稿」。";
    });
    getElement("version-compare-current")?.addEventListener("click", () => compare("current"));
    getElement("version-compare-draft")?.addEventListener("click", () => compare("draft"));
    getElement("version-save")?.addEventListener("click", save);
    getElement("version-prune")?.addEventListener("click", prune);
  }

  return {
    bindEvents,
    load,
    compare,
    save,
    prune,
    renderButtons,
    getVersions: () => versions.slice(),
  };
}
