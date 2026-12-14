// Translation Workbench pure DOM renderer & action dispatcher (翰林院译书三栏对照、大纲、材料、操作与新建项目).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/text-render.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function textStaleText(reason, formatLocation) {
  switch (reason?.reason) {
    case "source_changed":
      return "原文已变";
    case "context_changed":
      return `上下文已更新（所用 v${reason.used}，现行 v${reason.current}）`;
    case "summary_changed":
      return `前情摘要有变：${(reason.chapters || []).map((c) => formatLocation(c)).join("、")}`;
    case "translation_edited":
      return "磁盘上的译稿与已准奏或已定稿的不同";
    case "translation_missing":
      return "已准奏的译稿不见了";
    case "zhupi_changed":
      return "朱批已变";
    default:
      return String(reason?.reason || "版本失效");
  }
}

export function appendSourceInline(doc, parent, p) {
  if (!Array.isArray(p?.inlines) || !p.inlines.length) {
    parent.appendChild(doc.createTextNode(String(p?.text || "")));
    return;
  }
  for (const i of p.inlines) {
    if (i.kind === "ruby") {
      const ruby = doc.createElement("ruby");
      ruby.setAttribute("aria-label", `${i.base}（${i.reading}）`);
      ruby.appendChild(doc.createTextNode(String(i.base || "")));
      ruby.appendChild(el(doc, "rp", "", "（"));
      ruby.appendChild(el(doc, "rt", "", i.reading || ""));
      ruby.appendChild(el(doc, "rp", "", "）"));
      parent.appendChild(ruby);
    } else if (i.kind === "emphasis") {
      parent.appendChild(el(doc, "em", "", i.text || ""));
    } else {
      parent.appendChild(doc.createTextNode(String(i.text || "")));
    }
  }
}

export function buildTextParagraphNode(doc, p, { changed, note, source, picked, zhupi, formatLocation }) {
  const cls = ["text-para"];
  if (changed) cls.push("changed");
  if (picked) cls.push("picked");
  const para = el(doc, "p", cls.join(" "));
  para.dataset.textPara = String(p.id || "");
  if (note) para.title = note;
  const pid = el(doc, "span", "pid", formatLocation(p.id));
  pid.title = `内部编号：${p.id}`;
  para.appendChild(pid);
  if (source) appendSourceInline(doc, para, p);
  else para.appendChild(doc.createTextNode(String(p.text || "")));
  if (zhupi) {
    para.appendChild(el(doc, "span", "zhu", `朱批：${zhupi}`));
  }
  return para;
}

export const BLOCK_STATUS_TONE = {
  finalized: "accept",
  failed: "failed",
  stale: "failed",
  running: "assigned",
  awaiting_approval: "awaiting",
  awaiting_yulan: "awaiting",
  cancelled: "cancelled",
  uncertain: "pending",
  human_approved: "awaiting",
  human_finalized: "accept",
  human_stale: "failed",
};

export const BLOCK_ACTION_BLOCKED_BY = {
  finalized: ["translate", "revise"],
  running: ["translate", "review", "revise", "finalize"],
  awaiting_approval: ["translate", "review", "revise", "finalize"],
  human_finalized: ["translate", "review", "revise", "finalize"],
  human_approved: ["finalize"],
  human_stale: ["finalize"],
};

export const BLOCK_ACTION_WHY = {
  finalized: "已御览定稿；要重译或修订请先退回重修",
  running: "有诏令未结：先执行（ziyuan run），不要重复下诏",
  awaiting_approval: "译稿待准奏：先到奉天殿准奏或驳回",
  human_finalized: "已人工定稿；要重译或修订请先退回重修，再重新保存人工草稿、送审、准奏、定稿",
  human_approved: "已人工准奏并落盘；请在上方人工编辑器核对后人工御览定稿",
  human_stale: "人工版本失效：原文、上下文或朱批已变；请重新保存人工草稿、送审、准奏、定稿",
};

export function filterProjectOutline(
  outline,
  byBlock,
  { query = "", currentBlockId = null, formatLocation = (id) => String(id || "") } = {},
) {
  const list = Array.isArray(outline) ? outline : [];
  const q = String(query || "").trim().toLowerCase();
  let totalBlocks = 0;
  let matchedBlocks = 0;
  const chapters = [];
  for (const chapter of list) {
    const blocks = Array.isArray(chapter.blocks) ? chapter.blocks : [];
    totalBlocks += blocks.length;
    const chLabel =
      formatLocation(chapter.chapter) +
      (chapter.title || chapter.source_name ? " · " + (chapter.title || chapter.source_name) : "");
    if (!q) {
      matchedBlocks += blocks.length;
      chapters.push({ chapter, chLabel, blocks });
      continue;
    }
    const chapterMatches =
      chLabel.toLowerCase().includes(q) || String(chapter.chapter || "").toLowerCase().includes(q);
    if (chapterMatches) {
      matchedBlocks += blocks.length;
      chapters.push({ chapter, chLabel, blocks });
      continue;
    }
    const kept = [];
    for (const bId of blocks) {
      const st = byBlock?.get?.(bId);
      const localLabel = String(formatLocation(bId, true) || "").toLowerCase();
      const fullLabel = String(formatLocation(bId, false) || "").toLowerCase();
      const stateLabel = String(st?.label || "").toLowerCase();
      const stateCode = String(st?.state?.state || "").toLowerCase();
      const matched =
        String(bId || "").toLowerCase().includes(q) ||
        localLabel.includes(q) ||
        fullLabel.includes(q) ||
        stateLabel.includes(q) ||
        stateCode.includes(q);
      if (matched) {
        matchedBlocks += 1;
        kept.push(bId);
      } else if (bId === currentBlockId) {
        kept.push(bId);
      }
    }
    if (kept.length) chapters.push({ chapter, chLabel, blocks: kept });
  }
  return { chapters, matchedBlocks, totalBlocks, active: Boolean(q) };
}

export function renderTextOutlineDom({
  doc,
  $,
  project,
  blockId,
  outlineFilter = "",
  listLength = 0,
  formatLocation = (id) => String(id || ""),
}) {
  const byBlock = new Map(((project && project.statuses) || []).map((s) => [s.block, s]));
  const outlineEl = $("text-outline");
  if (!outlineEl) return;
  outlineEl.replaceChildren();
  if (project && (project.outline || []).length) {
    const filtered = filterProjectOutline(project.outline, byBlock, {
      query: outlineFilter,
      currentBlockId: blockId,
      formatLocation,
    });
    if (filtered.active) {
      const hintText =
        filtered.matchedBlocks > 0
          ? `筛选命中 ${filtered.matchedBlocks} / ${filtered.totalBlocks} 组`
          : `未找到匹配的章节或译稿组（共 ${filtered.totalBlocks} 组，当前选块保留显示）`;
      outlineEl.appendChild(el(doc, "p", "hint text-outline-filter-hint", hintText));
    }
    if (!filtered.chapters.length) {
      outlineEl.appendChild(el(doc, "p", "hint", "清空筛选词可重新浏览全书目录。"));
      return;
    }
    for (const { chLabel, blocks } of filtered.chapters) {
      outlineEl.appendChild(el(doc, "div", "text-chapter", chLabel));
      for (const bId of blocks) {
        const st = byBlock.get(bId);
        const btn = el(doc, "button", `text-block-row ${bId === blockId ? "current" : ""}`);
        btn.type = "button";
        btn.dataset.view = "";
        btn.dataset.textBlock = bId;
        const idSpan = el(doc, "span", "id", formatLocation(bId, true));
        idSpan.title = `内部编号：${bId}`;
        btn.appendChild(idSpan);
        btn.appendChild(el(doc, "span", "state", st ? st.label : ""));
        outlineEl.appendChild(btn);
      }
    }
  } else {
    outlineEl.appendChild(
      el(
        doc,
        "p",
        "hint",
        listLength ? "此项目还没有导入原文。" : "建好项目并导入原文后，在此选择章节与译稿组。",
      ),
    );
  }
}

export function renderTextWorkbenchDom({
  doc,
  $,
  isViewer,
  projects,
  projectId,
  project,
  blockId,
  block,
  picked,
  error,
  outlineFilter = "",
  formatLocation,
  getZhupiSaved,
  getZhupiValue,
}) {
  const newProjectBtn = $("text-new-project");
  if (newProjectBtn) newProjectBtn.disabled = isViewer;

  const list = projects || [];
  const select = $("text-project");
  if (select) {
    select.replaceChildren();
    if (list.length) {
      for (const p of list) {
        const opt = el(doc, "option", "", `${p.title}（${p.chapters} 章 · ${p.blocks} 组）`);
        opt.value = p.id;
        select.appendChild(opt);
      }
    } else {
      const opt = el(doc, "option", "", "（尚无文本项目）");
      opt.value = "";
      select.appendChild(opt);
    }
    select.value = list.some((p) => p.id === projectId) ? projectId : "";
    select.disabled = !list.length;
  }

  const meta = project && project.project;
  const titleEl = $("text-book-title");
  if (titleEl) titleEl.textContent = meta?.title || "选择项目，开始翻译";
  const metaEl = $("text-project-meta");
  if (metaEl) {
    metaEl.textContent = meta
      ? `${meta.source_language} → ${meta.target_language}；上下文 v${project.context.version}（已批准 ${project.context.versions.length} 版）`
      : list.length
        ? ""
        : "尚无文本项目。点「新建项目」建一个，再导入原文。";
  }

  renderTextOutlineDom({
    doc,
    $,
    project,
    blockId,
    outlineFilter,
    listLength: list.length,
    formatLocation,
  });

  const hasSource = !!project?.outline?.some((c) => (c.blocks || []).length);
  const versionsEl = $("text-versions");
  if (versionsEl) versionsEl.hidden = !blockId;

  const statusEl = $("text-status");
  if (statusEl) {
    statusEl.replaceChildren();
    const parts = [];
    if (error) parts.push(el(doc, "span", "error", error));
    if (block) {
      const bTitle = el(doc, "b", "", formatLocation(block.block));
      bTitle.title = `内部编号：${block.block}`;
      parts.push(bTitle);
      if (block.status) {
        const kind = block.status.state && block.status.state.state;
        const tone = BLOCK_STATUS_TONE[kind] || "";
        parts.push(el(doc, "span", `badge ${tone}`.trim(), block.status.label));
        if (block.status.note) parts.push(doc.createTextNode(String(block.status.note)));
        const tasks = block.status.tasks || [];
        if (tasks.length) {
          const wrap = doc.createElement("span");
          tasks.forEach((id, idx) => {
            if (idx > 0) wrap.appendChild(doc.createTextNode(" "));
            const btn = el(doc, "button", "small", `#${id}`);
            btn.type = "button";
            btn.dataset.view = "";
            btn.dataset.gotoTask = String(id);
            btn.title = "到奉天殿看此诏令";
            wrap.appendChild(btn);
          });
          parts.push(wrap);
        }
      } else {
        parts.push(doc.createTextNode("朝廷尚未建立：块进度与御览不可用（ziyuan init 后显示）。"));
      }
    } else if (!error) {
      parts.push(
        doc.createTextNode(
          projectId
            ? hasSource
              ? "选一组译稿看材料。"
              : "尚无正文：请在下方「导入 TXT / Markdown」或「导入文档或字幕」导入原文。"
            : "在左侧选择或新建一个项目。",
        ),
      );
    }
    parts.forEach((part, idx) => {
      if (idx > 0) statusEl.appendChild(doc.createTextNode(" · "));
      statusEl.appendChild(part);
    });
  }

  const sourceParagraphs = (block && block.source && block.source.paragraphs) || [];
  const srcHost = $("text-source");
  if (srcHost) {
    srcHost.replaceChildren();
    if (sourceParagraphs.length) {
      for (const p of sourceParagraphs) {
        srcHost.appendChild(
          buildTextParagraphNode(doc, p, {
            changed: false,
            note: null,
            source: true,
            picked: p.id === picked,
            zhupi: getZhupiSaved(p.id),
            formatLocation,
          }),
        );
      }
    } else {
      srcHost.appendChild(el(doc, "p", "hint", block ? "这一组没有原文。" : "选一组译稿看原文。"));
    }
  }

  const zh = block && block.translation && block.translation.paragraphs;
  const zhHost = $("text-zh");
  if (zhHost) {
    zhHost.replaceChildren();
    if (zh) {
      for (const p of zh) {
        zhHost.appendChild(
          buildTextParagraphNode(doc, p, {
            changed: false,
            note: null,
            source: false,
            picked: p.id === picked,
            zhupi: getZhupiSaved(p.id),
            formatLocation,
          }),
        );
      }
    } else {
      zhHost.appendChild(
        el(
          doc,
          "p",
          "hint",
          block
            ? block.translation_error
              ? `译稿解析失败：${block.translation_error}`
              : "尚无译稿：先下初译诏令。"
            : "选一组译稿。",
        ),
      );
    }
  }

  const pending = block && block.pending;
  const current = new Map((zh || []).map((p) => [p.id, p.text]));
  const pendHost = $("text-pending");
  if (pendHost) {
    pendHost.replaceChildren();
    if (pending) {
      if (pending.output && pending.output.paragraphs) {
        for (const p of pending.output.paragraphs) {
          pendHost.appendChild(
            buildTextParagraphNode(doc, p, {
              changed: current.get(p.id) !== p.text,
              note: `诏令 #${pending.task}（${pending.label}）待准奏`,
              source: false,
              picked: p.id === picked,
              zhupi: getZhupiSaved(p.id),
              formatLocation,
            }),
          );
        }
      } else {
        pendHost.appendChild(
          el(
            doc,
            "p",
            "hint",
            `诏令 #${pending.task} 待准奏，候选稿无从解析：${pending.parse_error || "未知错误"}`,
          ),
        );
        pendHost.appendChild(el(doc, "pre", "", pending.text || ""));
      }
    } else {
      pendHost.appendChild(
        el(doc, "p", "hint", block ? "没有待准奏的初译或修订。" : "选一组译稿。"),
      );
    }
  }

  const matHost = $("text-materials");
  if (matHost) {
    matHost.replaceChildren();
    if (block && block.check) {
      const box = el(doc, "div", "text-material");
      box.appendChild(el(doc, "b", "", "结构检查"));
      box.appendChild(doc.createTextNode("："));
      if (block.check.valid) {
        box.appendChild(el(doc, "span", "badge accept", "通过"));
        box.appendChild(doc.createTextNode(" "));
        box.appendChild(el(doc, "span", "hint", "只查段落齐全、次序与空译文，不评质量"));
      } else {
        box.appendChild(el(doc, "span", "badge failed", "不通过"));
        const ul = el(doc, "ul", "text-problems");
        for (const i of block.check.issues || []) {
          ul.appendChild(
            el(
              doc,
              "li",
              "",
              `${i.message}${i.paragraph_id ? `（${formatLocation(i.paragraph_id)}）` : ""}`,
            ),
          );
        }
        box.appendChild(ul);
      }
      matHost.appendChild(box);
    }

    if (
      block &&
      block.status &&
      block.status.state &&
      (block.status.state.state === "stale" || block.status.state.state === "human_stale")
    ) {
      const human = block.status.state.state === "human_stale";
      const box = el(doc, "div", "text-material");
      box.appendChild(el(doc, "b", "", "版本失效"));
      const ul = el(doc, "ul", "text-problems");
      for (const r of block.status.state.reasons || []) {
        ul.appendChild(el(doc, "li", "", textStaleText(r, formatLocation)));
      }
      box.appendChild(ul);
      box.appendChild(
        el(
          doc,
          "p",
          "hint",
          human
            ? "人工稿的原文、上下文或朱批已变；请在上方人工编辑器核对最新基准后重新保存、送审、准奏与定稿。"
            : "失效的块须下修订诏令重修；已准奏的译稿不会自动覆盖。",
        ),
      );
      matHost.appendChild(box);
    }

    if (block) {
      const ctx = block.context && block.context.value;
      if (ctx) {
        const det = el(doc, "details", "text-material");
        det.appendChild(
          el(
            doc,
            "summary",
            "",
            `上下文 v${ctx.version || 0} · 术语 ${(ctx.glossary || []).length} 条 · 前情摘要 ${Object.keys(ctx.summaries || {}).length} 章`,
          ),
        );
        if ((ctx.glossary || []).length) {
          const ul = el(doc, "ul", "text-glossary");
          for (const g of ctx.glossary) {
            const li = el(doc, "li");
            li.appendChild(el(doc, "b", "", g.source));
            li.appendChild(
              doc.createTextNode(
                ` → ${(g.allowed || []).join(" / ")}${g.note ? `（${g.note}）` : ""}${g.scope ? `［${g.scope}］` : ""}`,
              ),
            );
            ul.appendChild(li);
          }
          det.appendChild(ul);
        } else {
          det.appendChild(el(doc, "p", "hint", "术语表为空。"));
        }
        if (ctx.style) det.appendChild(el(doc, "pre", "", ctx.style));
        else det.appendChild(el(doc, "p", "hint", "文体（style.md）为空。"));
        matHost.appendChild(det);
      } else if (block.context && block.context.error) {
        const box = el(doc, "div", "text-material");
        box.appendChild(el(doc, "b", "", "上下文"));
        box.appendChild(doc.createTextNode("："));
        box.appendChild(el(doc, "span", "badge failed", "context.json 解析失败"));
        box.appendChild(el(doc, "pre", "", block.context.error));
        matHost.appendChild(box);
      } else {
        const box = el(doc, "div", "text-material hint");
        box.appendChild(doc.createTextNode("尚未导出上下文（首次下诏时生成）。可先在 "));
        box.appendChild(el(doc, "code", "", `translations/${projectId || ""}/context/`));
        box.appendChild(doc.createTextNode(" 写 glossary.json 与 style.md，再按「批准上下文」。"));
        matHost.appendChild(box);
      }

      if ((block.proposals || []).length) {
        const box = el(doc, "div", "text-material");
        box.appendChild(el(doc, "b", "", "建议（不会自动生效）"));
        box.appendChild(doc.createTextNode(`：${block.proposals.join("、")}`));
        matHost.appendChild(box);
      }
      if (block.neighbors && block.neighbors.value) {
        const det = el(doc, "details", "text-material");
        det.appendChild(el(doc, "summary", "", "前后衔接段（只读参考，不得翻译）"));
        det.appendChild(el(doc, "pre", "", block.neighbors.text || ""));
        matHost.appendChild(det);
      }
      if (block.reviews && block.reviews.value) {
        const det = el(doc, "details", "text-material");
        det.appendChild(el(doc, "summary", "", "审校回奏（修订时导出给模型）"));
        det.appendChild(el(doc, "pre", "", block.reviews.text || ""));
        matHost.appendChild(det);
      }
      if (block.zhupi_export && block.zhupi_export.value) {
        const det = el(doc, "details", "text-material");
        det.appendChild(el(doc, "summary", "", "朱批导出（zhupi.json，修订时导出给模型）"));
        det.appendChild(el(doc, "pre", "", block.zhupi_export.text || ""));
        matHost.appendChild(det);
      }
      if (sourceParagraphs.length) {
        const paragraph = picked || sourceParagraphs[0].id;
        const form = el(doc, "div", "text-material write");
        form.id = "text-zhupi-form";
        form.appendChild(el(doc, "b", "", "逐段朱批"));
        form.appendChild(
          el(doc, "p", "hint", "朱批优先于审校意见；存于项目文件，御览定稿时记下版本。"),
        );
        const selLabel = el(doc, "label", "", "段");
        selLabel.htmlFor = "text-zhupi-para";
        form.appendChild(selLabel);

        const sel = el(doc, "select");
        sel.id = "text-zhupi-para";
        sel.dataset.keep = "";
        for (const p of sourceParagraphs) {
          const opt = el(
            doc,
            "option",
            "",
            `${formatLocation(p.id)}${getZhupiSaved(p.id) ? "（已朱批）" : ""}`,
          );
          opt.value = p.id;
          opt.selected = p.id === paragraph;
          sel.appendChild(opt);
        }
        sel.value = paragraph;
        form.appendChild(sel);

        const taLabel = el(doc, "label", "", "朱批");
        taLabel.htmlFor = "text-zhupi-input";
        form.appendChild(taLabel);

        const ta = el(doc, "textarea");
        ta.id = "text-zhupi-input";
        ta.dataset.keep = "";
        ta.placeholder = "此段怎么改：用词、语气、依据";
        ta.value = getZhupiValue(paragraph);
        form.appendChild(ta);

        const acts = el(doc, "div", "actions");
        const saveBtn = el(doc, "button", "small", "朱批");
        saveBtn.type = "button";
        saveBtn.dataset.textAction = "zhupi-save";
        acts.appendChild(saveBtn);

        const clearBtn = el(doc, "button", "small", "清除此段朱批");
        clearBtn.type = "button";
        clearBtn.dataset.textAction = "zhupi-clear";
        acts.appendChild(clearBtn);

        form.appendChild(acts);
        matHost.appendChild(form);
      }
    }
  }

  const actionsHost = $("text-actions");
  if (actionsHost) {
    actionsHost.replaceChildren();
    const kind = block && block.status && block.status.state && block.status.state.state;
    const blockedBy = BLOCK_ACTION_BLOCKED_BY[kind] || [];
    const why = BLOCK_ACTION_WHY[kind];
    for (const [action, label, title] of [
      ["translate", "初译", "导出材料，下工部初译诏令（只入队，须批红后执行）"],
      ["review", "审校", "下两件只读审校（忠实度、文风）"],
      ["revise", "修订", "导出朱批与审校回奏，下统稿诏令"],
      ["finalize", "御览定稿", "签署此块译稿；须结构检查通过，原文、上下文与朱批未变"],
      ["reopen", "退回重修", "写明理由退回"],
      ["context-approve", "批准上下文", "把 translations/<项目>/context/ 草稿存为新版本"],
    ]) {
      const off = blockedBy.includes(action);
      const btn = el(doc, "button", `small${action === "reopen" ? " reject" : ""}`, label);
      btn.type = "button";
      btn.dataset.textAction = action;
      btn.title = off ? why : title;
      btn.disabled = off;
      actionsHost.appendChild(btn);
    }
  }

  return { hasSource };
}

export function mountNewProjectDialog({ $, api, isViewer, onCreated }) {
  function openNewProjectDialog() {
    if (isViewer()) return;
    $("new-project-status").textContent = "";
    $("text-new-project-dialog")?.showModal?.();
    $("new-project-title")?.focus?.();
  }
  $("text-new-project")?.addEventListener("click", openNewProjectDialog);
  $("new-project-cancel")?.addEventListener("click", () => $("text-new-project-dialog")?.close?.());
  $("text-new-project-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (isViewer()) return;
    const title = $("new-project-title").value.trim();
    const source = $("new-project-source").value.trim();
    const rights = $("new-project-rights").value.trim();
    const status = $("new-project-status");
    if (!title) { status.textContent = "标题不能为空。"; $("new-project-title")?.focus?.(); return; }
    if (!source) { status.textContent = "来源不能为空；只作记录，不作核验。"; $("new-project-source")?.focus?.(); return; }
    if (!rights) { status.textContent = "权利声明不能为空；只作记录，不作核验。"; $("new-project-rights")?.focus?.(); return; }
    const submit = $("new-project-submit");
    submit.disabled = true;
    status.textContent = "正在建立项目…";
    try {
      const result = await api("/text/projects", {
        title,
        source_language: $("new-project-language").value,
        target_language: "zh-CN",
        provenance: {
          author: $("new-project-author").value.trim(),
          version: $("new-project-version").value.trim(),
          source,
          date: $("new-project-date").value.trim(),
          rights,
          scope: $("new-project-scope").value.trim(),
        },
      });
      $("text-new-project-dialog")?.close?.();
      $("text-new-project-form")?.reset?.();
      await onCreated(result.project);
      $("text-status").textContent = "项目已建立。请在「导入原文」选文件、预览，确认后导入。";
      $("text-import")?.scrollIntoView?.({ block: "nearest" });
    } catch (error) {
      status.textContent = "建立失败：" + (error.body?.error || error.message);
    } finally {
      submit.disabled = false;
    }
  });
  return { openNewProjectDialog };
}
