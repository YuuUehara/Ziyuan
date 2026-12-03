// 翰林院 · 原文预览导入与章节成稿／原件 TAR 导出面板模块
// Shared between `/assets/text-import-export.mjs` and `node --test`.

function esc(value) {
  return String(value ?? "").replace(/[&<>"']/g, (c) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  })[c]);
}

// All source strings are escaped; only these fixed tags are ever generated.
export function sourceInlineHtml(p) {
  if (!Array.isArray(p?.inlines) || !p.inlines.length) return esc(p?.text);
  return p.inlines.map((i) => {
    if (i.kind === "ruby") {
      return `<ruby aria-label="${esc(i.base)}（${esc(i.reading)}）">${esc(i.base)}<rp>（</rp><rt>${esc(i.reading)}</rt><rp>）</rp></ruby>`;
    }
    if (i.kind === "emphasis") return `<em>${esc(i.text)}</em>`;
    return esc(i.text || "");
  }).join("");
}

export function buildExportQuery(kind, d, chapters, confirmed = false) {
  const format = kind === "original" ? "txt" : d.format;
  const layout = kind === "original" ? "chapters" : d.layout;
  const query = new URLSearchParams({ kind, format, layout, chapters: chapters.join(",") });
  if (kind === "finished" && d.bilingual && format !== "txt") query.set("bilingual", "true");
  if (confirmed && d.preview?.manifest?.snapshot_sha256) {
    query.set("snapshot", d.preview.manifest.snapshot_sha256);
  }
  return query;
}

export function mountTextImportExport({
  doc = globalThis.document,
  api,
  fetchImpl = (...args) => globalThis.fetch(...args),
  isAuthed = () => false,
  isViewer = () => true,
  getProjectId = () => null,
  getProject = () => null,
  formatLocation = (id) => String(id || ""),
  decodeImportedText,
  onImported = async () => {},
}) {
  const $ = (id) => doc.getElementById(id);
  let importDraft = null;
  const exportDrafts = new Map();
  let exportActiveProject = null;
  let exportEpoch = 0;

  function exportState() {
    const projectId = getProjectId();
    if (!exportDrafts.has(projectId)) {
      exportDrafts.set(projectId, {
        chapters: null,
        format: "txt",
        layout: "chapters",
        bilingual: false,
        busy: false,
        message: "",
        preview: null,
      });
    }
    return exportDrafts.get(projectId);
  }

  function renderExport() {
    const projectId = getProjectId();
    const project = getProject();
    if (exportActiveProject !== projectId) {
      exportActiveProject = projectId;
      exportEpoch++;
    }
    const host = $("text-export");
    if (!host) return;
    if (!projectId || project?.project?.id !== projectId) {
      host.innerHTML = "";
      return;
    }
    const d = exportState();
    const outline = project.outline || [];
    const prefix = `export-${projectId}`;
    host.innerHTML = `<h3>章节导出</h3>
      <p class="hint">下载为 TAR 归档包，内含所选文件和 manifest.json 校验清单。原件保留原始文件；定稿可选 TXT、Markdown 或 HTML。HTML 保留注音、着重、粗斜体和同范围叠加样式。章节按项目顺序导出；任何一章未定稿或已失效，整批定稿都不会导出。</p>
      <div class="actions"><button type="button" class="small" data-view data-export-all ${d.busy ? "disabled" : ""}>全选章节</button></div>
      <div class="text-note-list checks" role="group" aria-label="导出章节">${outline.map((c, i) => `<label><input type="checkbox" data-view data-keep data-export-chapter="${esc(c.chapter)}" id="${esc(prefix)}-chapter-${i}" ${d.chapters === null || d.chapters.includes(c.chapter) ? "checked" : ""} ${d.busy ? "disabled" : ""}> ${esc(c.title || formatLocation(c.chapter))}</label>`).join("")}</div>
      <div class="row"><label for="${esc(prefix)}-format">定稿格式<select data-view data-keep data-export-option="format" id="${esc(prefix)}-format" ${d.busy ? "disabled" : ""}><option value="txt" ${d.format === "txt" ? "selected" : ""}>TXT</option><option value="markdown" ${d.format === "markdown" ? "selected" : ""}>Markdown</option><option value="html" ${d.format === "html" ? "selected" : ""}>HTML（保留文学标记）</option></select></label>
      <label for="${esc(prefix)}-layout">定稿编排<select data-view data-keep data-export-option="layout" id="${esc(prefix)}-layout" ${d.busy ? "disabled" : ""}><option value="chapters" ${d.layout === "chapters" ? "selected" : ""}>逐章</option><option value="book" ${d.layout === "book" ? "selected" : ""}>合并全书</option></select></label>
      <label class="check"><input type="checkbox" data-view data-keep data-export-bilingual id="${esc(prefix)}-bilingual" ${d.bilingual ? "checked" : ""} ${d.busy || d.format === "txt" ? "disabled" : ""}> 双语对照（Markdown / HTML）</label></div>
      <p class="hint">格式与编排只用于导出定稿。取回原件固定按归档字节、逐章请求，不沿用这两项；接口若收到其他格式或编排会拒绝。先查看文件列表和警告，再确认下载；下载时仍会重新检查材料。同一原件若包含多章，只打包一次，取回时可能包含未选章节。</p>
      <div class="actions"><button type="button" class="small" data-view data-export-kind="original" ${d.busy || !outline.length ? "disabled" : ""}>取回原件 TAR</button><button type="button" class="small" data-view data-export-kind="finished" ${d.busy || !outline.length ? "disabled" : ""}>导出定稿 TAR</button></div>
      <p class="hint" role="status" aria-live="polite">${esc(d.message)}</p>
      ${d.preview ? `<div class="text-scroll"><h4>下载前预览 · ${d.kind === "original" ? "归档原件" : "有效定稿"}</h4><ul>${d.preview.files.map((f) => `<li>${esc(f.name)}（${f.length} 字节）</li>`).join("")}<li>manifest.json（校验清单）</li></ul>${(d.preview.warnings || []).map((w) => `<p class="hint">${esc(w)}</p>`).join("")}<details class="text-material"><summary>查看校验清单</summary><pre>${esc(JSON.stringify(d.preview.manifest, null, 2))}</pre></details></div><div class="actions"><button type="button" class="small" data-view data-export-confirm ${d.busy ? "disabled" : ""}>确认下载 TAR</button><button type="button" class="small" data-view data-export-cancel ${d.busy ? "disabled" : ""}>取消</button></div>` : ""}`;
  }

  async function downloadTextExport(kind, confirmed = false) {
    const d = exportState();
    const project = getProjectId();
    const projectData = getProject();
    const epoch = exportEpoch;
    if (d.busy || (confirmed && !d.preview)) return;
    const chapters = (projectData?.outline || [])
      .filter((c) => d.chapters === null || d.chapters.includes(c.chapter))
      .map((c) => c.chapter);
    if (!chapters.length) {
      d.message = "请至少选择一章。";
      renderExport();
      return;
    }
    const current = () => project === getProjectId() && epoch === exportEpoch;
    const query = buildExportQuery(kind, d, chapters, confirmed);
    const path = `/text/${encodeURIComponent(project)}/export?${query}`;
    d.busy = true;
    d.message = confirmed ? "正在重新检查并打包…" : "正在检查并预览…";
    if (!confirmed) d.preview = null;
    renderExport();
    try {
      if (!confirmed) {
        const preview = await api(path + "&preview=true");
        if (!current()) return;
        d.preview = preview;
        d.kind = kind;
        d.message = "请检查文件与转换警告，再确认下载。";
        return;
      }
      const response = await fetchImpl("api" + path);
      if (!response.ok) {
        const error = await response.json().catch(() => ({}));
        throw new Error(error.error || `下载失败（HTTP ${response.status}）`);
      }
      if (response.headers.get("Content-Type") !== "application/x-tar") {
        throw new Error("服务器未返回 TAR，未触发下载。");
      }
      const blob = await response.blob();
      if (!current()) return;
      const url = URL.createObjectURL(blob);
      const link = doc.createElement("a");
      link.href = url;
      link.download = `ziyuan-${project.replace(/[^a-zA-Z0-9-]/g, "").slice(0, 80)}.tar`;
      doc.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 60000);
      d.preview = null;
      d.message = "已开始下载 TAR（含文件与清单）。";
    } catch (e) {
      if (current()) {
        d.preview = null;
        d.message = `导出失败：${e.message}`;
      }
    } finally {
      d.busy = false;
      if (current()) renderExport();
    }
  }

  function importState() {
    const projectId = getProjectId();
    const projLang = getProject()?.project?.source_language || "ja";
    if (!importDraft || importDraft.project !== projectId) {
      importDraft = {
        project: projectId,
        sourceLanguage: projLang,
        rawFiles: [],
        files: [],
        ruby: projLang === "ja",
        heading: "",
        textParagraphs: "lines",
        splitLongParagraphs: true,
        titles: [],
        expandedChapters: new Set(),
        preview: null,
        busy: false,
        message: "",
        revision: 0,
      };
    }
    return importDraft;
  }

  function renderImport() {
    const box = $("text-import");
    if (!box) return;
    const projectId = getProjectId();
    const project = getProject();
    const d = importState();
    if (!projectId || !project || project.project.id !== projectId || project.project.chapters) {
      box.replaceChildren();
      delete box.dataset.project;
      return;
    }
    if (!isAuthed() || isViewer()) {
      box.textContent = "观政只读：请由持有写权限的用户预览并导入原文。";
      return;
    }
    // Polling must not replace live inputs, their focus, or selected browser files.
    if (box.dataset.project === d.project && box.dataset.revision === String(d.revision)) return;
    const files = box.dataset.project === d.project ? $("import-files") : null;
    box.dataset.project = d.project;
    box.dataset.revision = String(d.revision);
    const disabled = d.busy ? "disabled" : "";
    box.innerHTML = `<h4>导入 TXT / Markdown</h4><p class="hint">仅空项目可一次导入；不追加、不替换。支持 UTF-8 及常见旧编码（日语 JIS：Shift_JIS／ISO-2022-JP／EUC-JP；韩语 EUC-KR／CP949；西欧语种 Windows-1252／ISO-8859-1）；全部原文合计上限 8 MiB（JSON 请求上限 24 MiB）。用上移／下移调整章序，改动后须重新预览。</p>
      <label>解码语言覆盖（默认沿用项目语种，仅用于本次旧编码识别与默认注音，不改项目语种） <select id="import-language" ${disabled}>
        <option value="ja" ${d.sourceLanguage === "ja" ? "selected" : ""}>日语（ja · Shift_JIS / EUC-JP / ISO-2022-JP 与青空文库注音）</option>
        <option value="en" ${d.sourceLanguage === "en" ? "selected" : ""}>英语（en · UTF-8 / Windows-1252）</option>
        <option value="ko" ${d.sourceLanguage === "ko" ? "selected" : ""}>韩语（ko · UTF-8 / EUC-KR / CP949）</option>
        <option value="fr" ${d.sourceLanguage === "fr" ? "selected" : ""}>法语（fr · UTF-8 / Windows-1252）</option>
        <option value="de" ${d.sourceLanguage === "de" ? "selected" : ""}>德语（de · UTF-8 / Windows-1252）</option>
        <option value="ru" ${d.sourceLanguage === "ru" ? "selected" : ""}>俄语（ru · UTF-8）</option>
        <option value="es" ${d.sourceLanguage === "es" ? "selected" : ""}>西班牙语（es · UTF-8 / Windows-1252）</option>
        <option value="it" ${d.sourceLanguage === "it" ? "selected" : ""}>意大利语（it · UTF-8 / Windows-1252）</option>
        <option value="auto" ${d.sourceLanguage === "auto" ? "selected" : ""}>自动探测旧编码</option>
      </select></label>
      <label>选择文件 <input type="file" id="import-files" multiple accept=".txt,.md,.markdown" ${disabled}></label>
      <ol>${d.files.map((f, i) => `<li><div class="row"><span>${esc(f.name)}</span><span class="shrink"><button type="button" class="small" data-import-move="${i}" data-step="-1" ${i === 0 ? "disabled" : disabled}>上移</button> <button type="button" class="small" data-import-move="${i}" data-step="1" ${i === d.files.length - 1 ? "disabled" : disabled}>下移</button> <button type="button" class="small" data-import-remove="${i}" ${disabled}>移除</button></span></div></li>`).join("")}</ol>
      <label>TXT 分段 <select id="import-paragraphs" ${disabled}><option value="lines" ${d.textParagraphs === "lines" ? "selected" : ""}>每个非空行一段（常见小说排版）</option><option value="blank_lines" ${d.textParagraphs === "blank_lines" ? "selected" : ""}>按空行分段（段内换行保留）</option></select></label>
      <label><input id="import-split-long" type="checkbox" ${d.splitLongParagraphs ? "checked" : ""} ${disabled}>TXT 过长段落拆为工作段</label>
      <p class="hint">选项只影响 TXT。过长段落优先沿句末拆开，预览会说明拆分位置；归档原件保持原样。若原文只是为了排版而换行，请选择「按空行分段」。</p>
      <label><input id="import-ruby" type="checkbox" ${d.ruby ? "checked" : ""} ${disabled}>显式识别注音 ruby（支持日语青空文库《》与 HTML &lt;ruby&gt;）</label>
      <label>MD 分章 <select id="import-heading" ${disabled}><option value="">不分章</option><option value="1" ${d.heading === "1" ? "selected" : ""}>一级标题</option><option value="2" ${d.heading === "2" ? "selected" : ""}>二级标题</option></select></label>
      <button type="button" id="import-preview" ${d.busy || !d.files.length ? "disabled" : ""}>${d.busy ? "处理中…" : (!d.preview ? "生成预览" : "重新预览")}</button>
      <p role="status" class="hint">${esc(d.message)}</p>
      <div id="import-chapters" class="text-scroll" role="region" aria-label="章节导入预览，可滚动" tabindex="0" ${d.preview ? "" : "hidden"}>${d.preview ? `<p>预览共 ${d.preview.chapters.length} 章（未写入，可滚动核对内容）。</p>` + d.preview.chapters.map((c, i) => {
        const p = c.parsing || {};
        const paras = c.paragraphs || [];
        const warnings = p.warnings || [];
        const expanded = d.expandedChapters?.has(i);
        const limit = 120;
        const shownParas = (!expanded && paras.length > 200) ? paras.slice(0, limit) : paras;
        const rubyCount = paras.reduce((n, para) => n + (para.inlines || []).filter((x) => x.kind === "ruby").length, 0);
        const shownWarnings = warnings.slice(0, 50).map((w) => `<p class="hint">警告（第 ${esc(w.byte_start)}–${esc(w.byte_end)} 字节）：${esc(w.message)}</p>`).join("");
        const extraWarnings = warnings.length > 50 ? `<details class="hint"><summary>查看其余 ${warnings.length - 50} 条警告</summary>${warnings.slice(50).map((w) => `<p>警告（第 ${esc(w.byte_start)}–${esc(w.byte_end)} 字节）：${esc(w.message)}</p>`).join("")}</details>` : "";
        const expandBtn = (!expanded && paras.length > 200) ? `<p class="hint">此处先展示前 ${limit} 段（本章共 ${paras.length} 段，全部内容均已纳入预览与指纹校验）。</p><button type="button" class="small" data-import-expand="${i}" ${disabled}>展开本章全部 ${paras.length} 段</button>` : "";
        return `<div class="text-material"><label>章 ${i + 1} 标题 <input type="text" data-import-title="${i}" value="${esc(d.titles[i] ?? p.title ?? c.source_name)}" ${disabled}></label><p>${esc(c.source_name)} · ${esc(p.format)} · 字节 ${esc(p.byte_start)}–${esc(p.byte_end)} · ${paras.length} 段 · ${(c.blocks || []).length} 组 · ${rubyCount} 处注音 · ${warnings.length} 条警告</p>${shownWarnings}${extraWarnings}${shownParas.map((para) => `<p class="text-para">${sourceInlineHtml(para)}</p>`).join("")}${expandBtn}</div>`;
      }).join("") : ""}</div>
      <button type="button" id="import-confirm" ${d.busy || !d.preview || d.dirty ? "disabled" : ""}>确认预览并导入</button>`;
    if (files) {
      files.disabled = d.busy;
      if (!d.files.length) files.value = "";
      $("import-files")?.replaceWith(files);
    }
  }

  function invalidateImport() {
    const d = importState();
    d.dirty = true;
    d.message = "内容、顺序或标题已修改，必须重新预览。";
    d.revision++;
    renderImport();
  }

  async function submitImport(confirm) {
    const d = importState();
    if (!isAuthed() || isViewer() || d.busy || !d.files.length || (confirm && (!d.preview || d.dirty))) return;
    const body = {
      files: d.files,
      options: {
        parsing: {
          ruby: d.ruby,
          heading_level: d.heading ? Number(d.heading) : null,
          text_paragraphs: d.textParagraphs,
          split_long_paragraphs: d.splitLongParagraphs,
        },
        chapter_titles: d.titles,
      },
    };
    if (confirm) body.fingerprint = d.preview.fingerprint;
    if (new TextEncoder().encode(JSON.stringify(body)).length > 24 * 1024 * 1024) {
      d.message = "编码后的 JSON 请求超过 HTTP 24 MiB 上限，请拆成多个项目。";
      d.revision++;
      renderImport();
      return;
    }
    d.busy = true;
    d.message = confirm ? "正在导入…" : "正在预览（不会写入）…";
    d.revision++;
    renderImport();
    try {
      const result = await api(`/text/${encodeURIComponent(d.project)}/import${confirm ? "" : "/preview"}`, body);
      if (confirm) {
        d.preview = null;
        d.message = "已导入。";
        if (getProjectId() === d.project) await onImported();
      } else {
        d.preview = result;
        d.dirty = false;
        d.expandedChapters = new Set();
        d.titles = result.options.chapter_titles.slice();
        d.message = "请核对章序、标题、原文字节范围、段落及警告；修改后须重新预览。";
      }
    } catch (e) {
      d.message = `操作失败：${e.message}${confirm ? "。请先刷新项目核对结果，不要盲目重试。" : ""}`;
      if (confirm) d.dirty = true;
    } finally {
      d.busy = false;
      d.revision++;
      if (importDraft === d) renderImport();
    }
  }

  $("text-export")?.addEventListener("change", (e) => {
    const d = exportState();
    if (e.target.hasAttribute("data-export-chapter")) {
      d.chapters = [...$("text-export").querySelectorAll("[data-export-chapter]:checked")].map((el) => el.dataset.exportChapter);
    }
    if (e.target.dataset.exportOption) {
      d[e.target.dataset.exportOption] = e.target.value;
      if (d.format === "txt") d.bilingual = false;
    }
    if (e.target.hasAttribute("data-export-bilingual")) d.bilingual = e.target.checked;
    d.preview = null;
    d.message = "选择已修改，下载前将重新预览。";
    renderExport();
  });

  $("text-export")?.addEventListener("click", (e) => {
    if (e.target.hasAttribute("data-export-all")) {
      const d = exportState();
      d.chapters = null;
      d.preview = null;
      renderExport();
    }
    if (e.target.dataset.exportKind) downloadTextExport(e.target.dataset.exportKind);
    if (e.target.hasAttribute("data-export-confirm")) downloadTextExport(exportState().kind, true);
    if (e.target.hasAttribute("data-export-cancel")) {
      const d = exportState();
      d.preview = null;
      d.message = "已取消下载。";
      renderExport();
    }
  });

  $("text-import")?.addEventListener("click", (e) => {
    const d = importState();
    if (!isAuthed() || isViewer() || d.busy) return;
    const move = e.target.closest("[data-import-move]");
    if (move) {
      const i = Number(move.dataset.importMove);
      const j = i + Number(move.dataset.step);
      if (j >= 0 && j < d.files.length) {
        [d.files[i], d.files[j]] = [d.files[j], d.files[i]];
        d.titles = [];
        d.preview = null;
        invalidateImport();
      }
    }
    const remove = e.target.closest("[data-import-remove]");
    if (remove) {
      const i = Number(remove.dataset.importRemove);
      if (i >= 0 && i < d.files.length) {
        d.files.splice(i, 1);
        d.titles = [];
        d.preview = null;
        if (!d.files.length) {
          d.dirty = true;
          d.message = "已清空待导入文件列表，请重新选择文件。";
          d.revision++;
          renderImport();
        } else {
          invalidateImport();
        }
      }
      return;
    }
    const expand = e.target.closest("[data-import-expand]");
    if (expand) {
      d.expandedChapters ||= new Set();
      d.expandedChapters.add(Number(expand.dataset.importExpand));
      d.revision++;
      renderImport();
      return;
    }
    if (e.target.id === "import-preview") submitImport(false);
    if (e.target.id === "import-confirm") submitImport(true);
  });

  $("text-import")?.addEventListener("input", (e) => {
    const d = importState();
    if (d.busy || !isAuthed() || isViewer()) return;
    if (e.target.dataset.importTitle !== undefined) {
      if (!d.titles.length) d.titles = d.preview.chapters.map((c) => c.parsing?.title || c.source_name);
      d.titles[Number(e.target.dataset.importTitle)] = e.target.value;
      d.dirty = true;
      if ($("import-confirm")) $("import-confirm").disabled = true;
      d.message = "章节标题已修改，必须重新预览后才能确认。";
      const status = $("text-import").querySelector('[role="status"]');
      if (status) status.textContent = d.message;
    }
  });

  $("text-import")?.addEventListener("change", async (e) => {
    const d = importState();
    if (d.busy || !isAuthed() || isViewer()) return;
    if (e.target.id === "import-language") {
      d.sourceLanguage = e.target.value;
      d.ruby = d.sourceLanguage === "ja";
      d.titles = [];
      d.preview = null;
      if (d.rawFiles && d.rawFiles.length) {
        try {
          const hint = d.sourceLanguage === "auto" ? null : d.sourceLanguage;
          const decoded = await Promise.all(
            d.rawFiles.map(async (f) => ({ name: f.name, ...(await decodeImportedText(f.buffer, f.name, hint)) })),
          );
          d.files = decoded.map(({ name, text }) => ({ name, text }));
        } catch (err) {
          d.files = [];
          d.message = `按所选语言重新解码失败：${err.message}`;
          d.dirty = true;
          d.revision++;
          renderImport();
          return;
        }
      }
      invalidateImport();
      return;
    }
    if (e.target.id === "import-paragraphs") { d.textParagraphs = e.target.value; d.titles = []; d.preview = null; invalidateImport(); }
    if (e.target.id === "import-split-long") { d.splitLongParagraphs = e.target.checked; d.titles = []; d.preview = null; invalidateImport(); }
    if (e.target.id === "import-ruby") { d.ruby = e.target.checked; d.titles = []; d.preview = null; invalidateImport(); }
    if (e.target.id === "import-heading") { d.heading = e.target.value; d.titles = []; d.preview = null; invalidateImport(); }
    if (e.target.id === "import-files") {
      const files = [...e.target.files];
      d.busy = true;
      d.preview = null;
      d.titles = [];
      d.message = "正在解码文件（UTF-8 / 旧编码）…";
      d.revision++;
      renderImport();
      try {
        if (files.reduce((n, f) => n + f.size, 0) > 8 * 1024 * 1024) {
          throw new Error("导入原文合计超过 8 MiB 上限，请拆成多个项目");
        }
        const rawFiles = await Promise.all(files.map(async (f) => ({ name: f.name, buffer: await f.arrayBuffer() })));
        const sourceLanguage = d.sourceLanguage === "auto"
          ? null
          : (d.sourceLanguage || getProject()?.project?.source_language || null);
        const decoded = await Promise.all(
          rawFiles.map(async (f) => ({ name: f.name, ...(await decodeImportedText(f.buffer, f.name, sourceLanguage)) })),
        );
        if (decoded.reduce((n, f) => n + new TextEncoder().encode(f.text).length, 0) > 8 * 1024 * 1024) {
          throw new Error("解码后原文合计超过 8 MiB 上限，请拆成多个项目");
        }
        d.rawFiles = rawFiles;
        d.files = decoded.map(({ name, text }) => ({ name, text }));
        const jisEncodings = [...new Set(decoded.filter((f) => f.encoding !== "UTF-8").map((f) => f.encoding))];
        d.message = jisEncodings.length
          ? `已自动按 ${jisEncodings.join(" / ")} 解码（导入时按 UTF-8 保存）；请用上移／下移明确核对文件顺序，再预览。`
          : "请用上移／下移明确核对文件顺序，再预览。";
      } catch (err) {
        d.rawFiles = [];
        d.files = [];
        d.message = `文件读取失败：${err.message}`;
      } finally {
        d.busy = false;
        d.dirty = true;
        d.revision++;
        if (importDraft === d) renderImport();
      }
    }
  });

  return { renderImport, renderExport };
}
