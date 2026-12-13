// Neo Functional Mode submode views: 军机速诏, 译林枢机, 雅集朝纲.
// Pure DOM rendering (createElement / textContent). Shared between `/assets/neo-submodes.mjs` and `node --test`.

import { CLASSICAL_THEMES, NEO_EDICT_PRESETS } from "./neo-summary.mjs";

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

const SOURCE_LANG_LABELS = {
  ja: "日语",
  jp: "日语",
  en: "英语",
  zh: "中文",
  "zh-cn": "简体中文",
  fr: "法语",
  de: "德语",
  ru: "俄语",
  ko: "韩语",
  es: "西班牙语",
  it: "意大利语",
  la: "拉丁语",
};

export function formatSourceLang(code) {
  const key = String(code || "").trim().toLowerCase();
  if (!key) return "外语";
  return SOURCE_LANG_LABELS[key] || String(code);
}

export function renderQuickEdictSubmode(
  doc,
  container,
  court,
  selectedPresetId,
  draftState,
  callbacks,
) {
  const grid = el(doc, "div", "neo-grid-two");

  // Left: 六部诏令锦囊
  const presetCard = el(doc, "section", "card neo-section");
  const presetHead = el(doc, "h2", "", "六部诏令锦囊");
  presetHead.appendChild(
    el(doc, "small", "", "点选锦囊即填入军机拟诏台，可任意增删改定"),
  );
  presetCard.appendChild(presetHead);
  const presetBody = el(doc, "div", "body neo-preset-grid");

  const activePreset =
    NEO_EDICT_PRESETS.find((p) => p.id === selectedPresetId) ||
    NEO_EDICT_PRESETS[0];

  for (const preset of NEO_EDICT_PRESETS) {
    const item = el(
      doc,
      "button",
      `neo-preset-card ${preset.id === activePreset.id ? "current" : ""}`,
    );
    item.type = "button";
    item.dataset.view = "";
    item.dataset.presetId = preset.id;
    const head = el(doc, "div", "neo-preset-head");
    head.append(
      el(doc, "b", "", preset.title),
      el(doc, "span", "badge seal", preset.badge),
    );
    const desc = el(doc, "p", "neo-preset-desc", preset.desc);
    const meta = el(
      doc,
      "span",
      "neo-preset-meta",
      `玉玺：${preset.tools.join("、")} · 范围：${preset.scope}`,
    );
    item.append(head, desc, meta);
    item.addEventListener("click", () => callbacks.onSelectPreset?.(preset));
    presetBody.appendChild(item);
  }
  presetCard.appendChild(presetBody);

  // Right: 军机拟诏台
  const formCard = el(doc, "section", "card neo-section");
  const formHead = el(doc, "h2", "", "军机拟诏台");
  formHead.appendChild(
    el(
      doc,
      "small",
      "",
      court.viewer ? "观政只读：可预览锦囊，不可下诏" : "玉玺所授范围外一概封禁",
    ),
  );
  formCard.appendChild(formHead);

  const formBody = el(doc, "div", "body");
  let selectedDept = draftState.department ?? activePreset.department;
  const curScope = draftState.scope ?? activePreset.scope;
  const curText = draftState.text ?? activePreset.text;
  const curTools = Array.isArray(draftState.tools)
    ? draftState.tools
    : activePreset.tools;

  const deptLabel = el(doc, "label", "", "承办六部");
  const deptGrid = el(doc, "div", "neo-dept-grid");
  deptGrid.id = "neo-edict-dept";
  const depts =
    court.departments.length > 0
      ? court.departments
      : [
          { code: "works", label: "工部" },
          { code: "personnel", label: "吏部" },
          { code: "revenue", label: "户部" },
          { code: "rites", label: "礼部" },
          { code: "war", label: "兵部" },
          { code: "justice", label: "刑部" },
        ];
  const deptBtns = [];
  for (const d of depts) {
    const btn = el(
      doc,
      "button",
      `neo-dept-pill ${d.code === selectedDept ? "current" : ""}`,
      d.label,
    );
    btn.type = "button";
    btn.dataset.deptCode = d.code;
    btn.addEventListener("click", () => {
      selectedDept = d.code;
      for (const b of deptBtns) {
        b.className = `neo-dept-pill ${b.dataset.deptCode === selectedDept ? "current" : ""}`;
      }
      syncDraft();
    });
    deptBtns.push(btn);
    deptGrid.appendChild(btn);
  }
  deptLabel.appendChild(deptGrid);

  const scopeLabel = el(
    doc,
    "label",
    "",
    "玉玺 · 查阅范围（逗号分隔，空为整个项目）",
  );
  const scopeInput = el(doc, "input");
  scopeInput.type = "text";
  scopeInput.id = "neo-edict-scope";
  scopeInput.value = curScope;
  scopeInput.placeholder = "如 crates/ziyuan-web, docs";
  scopeLabel.appendChild(scopeInput);

  const textLabel = el(doc, "label", "neo-grow-label", "诏令正文");
  const textArea = el(doc, "textarea");
  textArea.id = "neo-edict-text";
  textArea.value = curText;
  textArea.placeholder = "写明查办事项、边界约束与期望回奏体例…";
  textLabel.appendChild(textArea);

  const toolsTitle = el(doc, "label", "", "玉玺 · 授权工具");
  const checksWrap = el(doc, "div", "checks neo-tool-checks");
  const toolSpecs = [
    ["read_file", "读文件 read_file"],
    ["search_code", "搜代码 search_code"],
    ["write_file", "改文件 write_file（仅工部暂存）"],
    ["run_tests", "跑测试 run_tests（仅工部号舍）"],
  ];
  const toolInputs = {};
  for (const [code, labelText] of toolSpecs) {
    const lbl = el(doc, "label");
    const box = el(doc, "input");
    box.type = "checkbox";
    box.id = `neo-tool-${code}`;
    box.checked = curTools.includes(code);
    toolInputs[code] = box;
    lbl.append(box, doc.createTextNode(` ${labelText}`));
    checksWrap.appendChild(lbl);
  }

  const syncDraft = () => {
    const chosenTools = Object.entries(toolInputs)
      .filter(([, b]) => b.checked)
      .map(([k]) => k);
    callbacks.onUpdateDraft?.({
      department: selectedDept,
      scope: scopeInput.value,
      text: textArea.value,
      tools: chosenTools,
    });
  };
  scopeInput.addEventListener("input", syncDraft);
  textArea.addEventListener("input", syncDraft);
  Object.values(toolInputs).forEach((b) =>
    b.addEventListener("change", syncDraft),
  );

  const actions = el(doc, "div", "actions neo-form-actions");
  const collectPayload = (runNow) => ({
    department: selectedDept,
    text: textArea.value.trim(),
    scope: scopeInput.value
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean),
    tools: Object.entries(toolInputs)
      .filter(([, b]) => b.checked)
      .map(([k]) => k),
    mcp: [],
    template: "",
    run: runNow,
  });

  if (!court.viewer) {
    const runBtn = el(doc, "button", "primary", "即刻下诏并执行");
    runBtn.type = "button";
    runBtn.id = "neo-issue-run";
    runBtn.addEventListener("click", () =>
      callbacks.onIssueEdict?.(collectPayload(true)),
    );
    const queueBtn = el(doc, "button", "", "仅颁诏入队");
    queueBtn.type = "button";
    queueBtn.id = "neo-issue-queue";
    queueBtn.addEventListener("click", () =>
      callbacks.onIssueEdict?.(collectPayload(false)),
    );
    actions.append(runBtn, queueBtn);
  } else {
    actions.appendChild(
      el(doc, "p", "hint", "当前为观政只读令牌，不能颁布新诏令。"),
    );
  }

  const fullSheetBtn = el(doc, "button", "", "打开奉天殿完整诏书台");
  fullSheetBtn.type = "button";
  fullSheetBtn.dataset.view = "";
  fullSheetBtn.addEventListener("click", () => callbacks.onOpenFullEdictSheet?.());
  actions.appendChild(fullSheetBtn);

  formBody.append(
    deptLabel,
    scopeLabel,
    textLabel,
    toolsTitle,
    checksWrap,
    el(
      doc,
      "p",
      "hint",
      "提示：.ziyuan、.git、.jj 与 .env* 恒受封禁；工部授改文件权后可借 staged_diff 自审暂存差异、revert_staged 撤回试改，全部改动须经御览逐段准奏方才落盘。",
    ),
    actions,
  );
  formCard.appendChild(formBody);

  grid.append(presetCard, formCard);
  container.appendChild(grid);
}

export function renderTranslationNeoSubmode(
  doc,
  container,
  court,
  trans,
  textUsage,
  callbacks,
) {
  const card = el(doc, "section", "card neo-section");
  const head = el(doc, "h2", "", "翰林译林枢机 · 书目与章卷牙牌");
  head.appendChild(
    el(
      doc,
      "small",
      "",
      trans.activeTitle
        ? `当前书目：${trans.activeTitle}（完成度 ${trans.completionPercent}%）`
        : "本地小说与长文翻译审校中枢",
    ),
  );
  const openHallBtn = el(doc, "button", "small spacer", "进入翰林院全屏工作台");
  openHallBtn.type = "button";
  openHallBtn.dataset.view = "";
  openHallBtn.addEventListener("click", () =>
    callbacks.onSwitchHall?.("translation"),
  );
  head.appendChild(openHallBtn);
  card.appendChild(head);

  const body = el(doc, "div", "body");

  const bar = el(doc, "div", "neo-trans-bar");
  const bookList = el(doc, "div", "neo-book-list");
  bookList.id = "neo-trans-project";
  if (trans.projects.length === 0) {
    bookList.appendChild(el(doc, "span", "hint", "秘阁尚无在译书目"));
  } else {
    for (const p of trans.projects) {
      const active = p.id === trans.activeId;
      const slip = el(
        doc,
        "button",
        `neo-book-slip ${active ? "current" : ""}`,
      );
      slip.type = "button";
      slip.dataset.view = "";
      slip.dataset.projectId = p.id;
      slip.append(
        el(doc, "b", "", p.title),
        el(
          doc,
          "small",
          "",
          `${formatSourceLang(p.source_language)} · ${p.chapters || 0} 章`,
        ),
      );
      slip.addEventListener("click", () => {
        if (p.id) callbacks.onSelectProject?.(p.id);
      });
      bookList.appendChild(slip);
    }
  }
  bar.appendChild(bookList);

  const actGroup = el(doc, "div", "neo-trans-actions");
  if (!court.viewer) {
    const newProjBtn = el(doc, "button", "", "新建译书项目");
    newProjBtn.type = "button";
    newProjBtn.addEventListener("click", () => callbacks.onOpenNewProject?.());
    actGroup.appendChild(newProjBtn);

    const quickTermBtn = el(doc, "button", "", "快捷收术语");
    quickTermBtn.type = "button";
    quickTermBtn.disabled = !trans.activeId;
    quickTermBtn.addEventListener("click", () =>
      callbacks.onQuickGlossary?.("term"),
    );
    const quickPersonBtn = el(doc, "button", "", "快捷收人物");
    quickPersonBtn.type = "button";
    quickPersonBtn.disabled = !trans.activeId;
    quickPersonBtn.addEventListener("click", () =>
      callbacks.onQuickGlossary?.("person"),
    );
    actGroup.append(quickTermBtn, quickPersonBtn);
  }

  const usageBtn = el(doc, "button", "", "译书度支账本");
  usageBtn.type = "button";
  usageBtn.dataset.view = "";
  usageBtn.disabled = !trans.activeId;
  usageBtn.addEventListener("click", () => callbacks.onOpenProjectUsage?.());
  actGroup.appendChild(usageBtn);

  const qaBtn = el(doc, "button", "primary", "整书质检总览");
  qaBtn.type = "button";
  qaBtn.dataset.view = "";
  qaBtn.disabled = !trans.activeId;
  qaBtn.addEventListener("click", () => callbacks.onRunProjectQa?.());
  actGroup.appendChild(qaBtn);
  bar.appendChild(actGroup);
  body.appendChild(bar);

  if (trans.totalBlocks > 0) {
    const progBox = el(doc, "div", "neo-progress-box");
    const progHead = el(doc, "div", "neo-progress-head");
    const progStats = el(
      doc,
      "div",
      "neo-progress-stats",
      `全书卷帙：共 ${trans.chapterCount} 章 · ${trans.totalBlocks} 组译稿（总完成度 ${trans.completionPercent}%）`,
    );
    const progBadges = el(doc, "div", "neo-progress-badges");
    progBadges.append(
      el(doc, "span", "badge accept", `已定稿 ${trans.finalizedBlocks} 组`),
      el(doc, "span", "badge assigned", `已准奏 ${trans.approvedBlocks} 组`),
      el(doc, "span", "badge pending", `修撰中 ${trans.draftBlocks} 组`),
      el(doc, "span", "badge", `待初译 ${trans.untranslatedBlocks} 组`),
    );
    progHead.append(progStats, progBadges);

    const track = el(doc, "div", "neo-progress-track");
    const pct = (n) => `${Math.round((n / trans.totalBlocks) * 100)}%`;
    if (trans.finalizedBlocks > 0) {
      const seg = el(doc, "span", "seg finalized");
      seg.style.width = pct(trans.finalizedBlocks);
      seg.title = `已定稿 ${trans.finalizedBlocks} 组`;
      track.appendChild(seg);
    }
    if (trans.approvedBlocks > 0) {
      const seg = el(doc, "span", "seg approved");
      seg.style.width = pct(trans.approvedBlocks);
      seg.title = `已准奏 ${trans.approvedBlocks} 组`;
      track.appendChild(seg);
    }
    if (trans.draftBlocks > 0) {
      const seg = el(doc, "span", "seg draft");
      seg.style.width = pct(trans.draftBlocks);
      seg.title = `修撰中 ${trans.draftBlocks} 组`;
      track.appendChild(seg);
    }
    progBox.append(progHead, track);
    if (textUsage && textUsage.project === trans.activeId && textUsage.compactText) {
      const usageRow = el(doc, "div", "neo-usage-strip");
      usageRow.append(
        el(doc, "span", "neo-usage-tag", "度支账本"),
        el(doc, "span", "neo-usage-text", textUsage.compactText),
      );
      progBox.appendChild(usageRow);
    }
    body.appendChild(progBox);

    const chGrid = el(doc, "div", "neo-chapter-list");
    for (const ch of trans.chapters) {
      const chBox = el(doc, "div", "neo-chapter-card");
      const chHead = el(doc, "div", "neo-chapter-head");
      chHead.append(
        el(doc, "b", "", ch.title),
        el(
          doc,
          "span",
          "hint",
          ch.paragraphs > 0 ? `${ch.paragraphs} 段 · ${ch.blocks.length} 组译稿` : `共 ${ch.blocks.length} 组译稿`,
        ),
      );
      chBox.appendChild(chHead);

      const slips = el(doc, "div", "neo-jade-slips");
      for (const blk of ch.blocks) {
        const slip = el(
          doc,
          "button",
          `neo-jade-slip is-${blk.category}`,
        );
        slip.type = "button";
        slip.dataset.view = "";
        slip.dataset.blockId = blk.id;
        slip.append(
          el(doc, "span", "slip-num", `第 ${blk.index} 组`),
          el(doc, "span", "slip-state", blk.label),
        );
        slip.addEventListener("click", () =>
          callbacks.onOpenBlock?.(trans.activeId, blk.id),
        );
        slips.appendChild(slip);
      }
      chBox.appendChild(slips);
      chGrid.appendChild(chBox);
    }
    body.appendChild(chGrid);
  } else {
    body.appendChild(
      el(
        doc,
        "div",
        "neo-empty",
        trans.activeId
          ? "当前项目尚未导入原文。可点击「进入翰林院全屏工作台」在项目管理中预览并导入 TXT / Markdown / EPUB / DOCX / SRT 原文。"
          : "尚无本地译书项目。可点击「新建译书项目」创立书目，或进入翰林院查阅。",
      ),
    );
  }

  card.appendChild(body);
  container.appendChild(card);
}

export function renderMinistryThemeSubmode(
  doc,
  container,
  court,
  currentTheme,
  wusilan,
  compact,
  callbacks,
) {
  const stack = el(doc, "div", "neo-stack");

  const themeCard = el(doc, "section", "card neo-section");
  const themeHead = el(doc, "h2", "", "宋韵五境 · 中国古代淡雅与玄夜设色");
  themeHead.appendChild(
    el(doc, "small", "", "取法宋瓷、水墨、青绿、缃帙与磁青夜笺，日夜皆宜"),
  );
  themeCard.appendChild(themeHead);

  const themeBody = el(doc, "div", "body");
  const gallery = el(doc, "div", "neo-theme-gallery");
  for (const t of CLASSICAL_THEMES) {
    const active = t.id === currentTheme;
    const item = el(
      doc,
      "button",
      `neo-theme-card ${active ? "current" : ""}`,
    );
    item.type = "button";
    item.dataset.view = "";
    item.dataset.neoTheme = t.id;

    const top = el(doc, "div", "neo-theme-top");
    top.append(
      el(doc, "b", "neo-theme-name", t.name),
      el(doc, "span", "badge seal", active ? "当前设色" : t.badge),
    );

    const poem = el(doc, "p", "neo-theme-poem", `「${t.poem}」`);
    const desc = el(doc, "p", "neo-theme-desc", t.desc);

    const swatches = el(doc, "div", "neo-swatches");
    const swatchLabels = ["纸底", "书页", "殿阁", "浓墨", "朱印"];
    t.swatches.forEach((hex, idx) => {
      const sw = el(doc, "span", "neo-swatch");
      sw.style.background = hex;
      sw.title = `${swatchLabels[idx] || "色卡"}：${hex}`;
      swatches.appendChild(sw);
    });

    item.append(top, poem, desc, swatches);
    item.addEventListener("click", () => callbacks.onSelectTheme?.(t.id));
    gallery.appendChild(item);
  }
  themeBody.appendChild(gallery);

  const layoutRow = el(doc, "div", "neo-layout-controls");
  const wusilanBtn = el(
    doc,
    "button",
    `small ${wusilan ? "current" : ""}`,
    wusilan ? "宋刻乌丝栏：已开启" : "宋刻乌丝栏：已关闭",
  );
  wusilanBtn.type = "button";
  wusilanBtn.dataset.view = "";
  wusilanBtn.id = "neo-toggle-wusilan";
  wusilanBtn.addEventListener("click", () =>
    callbacks.onToggleWusilan?.(!wusilan),
  );

  const compactBtn = el(
    doc,
    "button",
    `small ${compact ? "current" : ""}`,
    compact ? "版式：紧凑奏折" : "版式：疏朗卷轴",
  );
  compactBtn.type = "button";
  compactBtn.dataset.view = "";
  compactBtn.id = "neo-toggle-compact";
  compactBtn.addEventListener("click", () =>
    callbacks.onToggleCompact?.(!compact),
  );

  layoutRow.append(
    el(doc, "span", "hint", "书卷装帧与行距："),
    wusilanBtn,
    compactBtn,
  );
  themeBody.appendChild(layoutRow);
  themeCard.appendChild(themeBody);

  const govCard = el(doc, "section", "card neo-section");
  const govHead = el(doc, "h2", "", "朝纲制度 · 考成与户部奏销");
  govHead.appendChild(
    el(doc, "small", "", "三代官制流转、考成法与户部度支账本"),
  );
  govCard.appendChild(govHead);

  const govBody = el(doc, "div", "body");
  const REGIME_SPECS = {
    chancellor: {
      era: "中书总领",
      desc: "设中书省丞相总率百司，御前诏令先由丞相综理，再分派六部奉行。",
    },
    direct: {
      era: "六部直奏",
      desc: "罢中书省、永不设相，皇帝亲统吏户礼兵刑工六部，政令直达尚书。",
    },
    cabinet: {
      era: "票拟批红",
      desc: "内阁首辅率大学士先行票拟条陈，经御笔或司礼监朱笔批红后发六部。",
    },
  };
  if (court.modes && court.modes.length) {
    const modeTitle = el(doc, "div", "neo-subhead");
    modeTitle.append(
      el(doc, "b", "", "三代官制规制"),
      el(doc, "span", "", "点选规制笺卡即可改易朝堂票拟与六部派工路线"),
    );
    govBody.appendChild(modeTitle);

    const modeBox = el(doc, "div", "neo-gov-modes");
    for (const m of court.modes) {
      const active = m.code === court.modeCode;
      const spec = REGIME_SPECS[m.code] || {
        era: "朝堂定制",
        desc: "依朝纲流转六部奏折与批红权限。",
      };
      const btn = el(
        doc,
        "button",
        `neo-regime-card ${active ? "current" : ""}`,
      );
      btn.type = "button";
      btn.disabled = court.viewer;
      const top = el(doc, "div", "neo-regime-top");
      top.append(
        el(doc, "b", "neo-regime-name", m.label),
        el(
          doc,
          "span",
          active ? "badge seal" : "badge",
          active ? `现行 · ${spec.era}` : spec.era,
        ),
      );
      const desc = el(doc, "p", "neo-regime-desc", spec.desc);
      btn.append(top, desc);
      btn.addEventListener("click", () => callbacks.onChangeGovernanceMode?.(m));
      modeBox.appendChild(btn);
    }
    govBody.appendChild(modeBox);
  }

  const subZone = el(doc, "div", "neo-gov-subzone");
  const actTitle = el(doc, "div", "neo-subhead");
  actTitle.append(
    el(doc, "b", "", "视朝代理 · 吏部考成与户部奏销"),
    el(doc, "span", "", "西苑司礼监代批切换、百官考成簿、度支账册导出与太医院自检"),
  );
  subZone.appendChild(actTitle);

  const actionBar = el(doc, "div", "neo-gov-actions");
  const retreatBtn = el(
    doc,
    "button",
    "",
    court.retreat ? "回朝亲政" : "移居西苑修道（司礼监代批）",
  );
  retreatBtn.type = "button";
  retreatBtn.disabled = court.viewer;
  retreatBtn.addEventListener("click", () => callbacks.onToggleRetreat?.());

  const kaoBtn = el(doc, "button", "", "披览考成簿");
  kaoBtn.type = "button";
  kaoBtn.dataset.view = "";
  kaoBtn.addEventListener("click", () => callbacks.onOpenKaocheng?.());

  const duzhiBtn = el(doc, "button", "", "披览度支奏销");
  duzhiBtn.type = "button";
  duzhiBtn.dataset.view = "";
  duzhiBtn.addEventListener("click", () => callbacks.onOpenDuzhi?.());

  const csvBtn = el(doc, "button", "", "导出度支 CSV（Excel BOM）");
  csvBtn.type = "button";
  csvBtn.dataset.view = "";
  csvBtn.addEventListener("click", () => callbacks.onExportDuzhi?.("csv", true));

  const jsonBtn = el(doc, "button", "", "导出度支 JSON");
  jsonBtn.type = "button";
  jsonBtn.dataset.view = "";
  jsonBtn.addEventListener("click", () =>
    callbacks.onExportDuzhi?.("json", false),
  );

  const docBtn = el(doc, "button", "", "太医院环境自检");
  docBtn.type = "button";
  docBtn.dataset.view = "";
  docBtn.addEventListener("click", () => callbacks.onOpenDoctor?.());

  actionBar.append(retreatBtn, kaoBtn, duzhiBtn, csvBtn, jsonBtn, docBtn);
  subZone.appendChild(actionBar);
  govBody.appendChild(subZone);
  govCard.appendChild(govBody);

  stack.append(themeCard, govCard);
  container.appendChild(stack);
}
