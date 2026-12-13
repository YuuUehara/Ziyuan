// Neo Functional Mode Panel ("垂拱枢机 · 御前听政台") for ZiYuan Web UI.
// Shared between `/assets/neo-panel.mjs` and `node --test`.

import {
  NEO_SUBMODES,
  CLASSICAL_THEMES,
  NEO_EDICT_PRESETS,
  classifyTaskAttention,
  summarizeCourtForNeo,
  summarizeTranslationForNeo,
} from "./neo-summary.mjs";
import {
  renderQuickEdictSubmode,
  renderTranslationNeoSubmode,
  renderMinistryThemeSubmode,
} from "./neo-submodes.mjs";

export {
  NEO_SUBMODES,
  CLASSICAL_THEMES,
  NEO_EDICT_PRESETS,
  classifyTaskAttention,
  summarizeCourtForNeo,
  summarizeTranslationForNeo,
};

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

const fmtNum = (n) => Number(n || 0).toLocaleString("zh-CN");

export function renderNeoPanel(container, context = {}, callbacks = {}) {
  const doc = container?.ownerDocument || globalThis.document;
  if (!container || !doc) return;
  while (container.firstChild) container.removeChild(container.firstChild);

  const submode = NEO_SUBMODES.some((m) => m.id === context.submode)
    ? context.submode
    : "overview";
  const currentTheme = context.theme || "tianqing";
  const wusilan = context.wusilan !== false;
  const compact = Boolean(context.compact);
  const court = summarizeCourtForNeo(context.state);
  const trans = summarizeTranslationForNeo(
    context.textProjects,
    context.textProject,
  );
  const selectedPresetId = context.selectedPresetId || NEO_EDICT_PRESETS[0].id;
  const draftState = context.edictDraft || {};

  // 1. Top Neo Scroll Header ("垂拱枢机 · 御前听政台")
  const banner = el(doc, "section", "neo-banner card");
  const bannerTop = el(doc, "div", "neo-banner-top");

  const titleBox = el(doc, "div", "neo-title-box");
  const sealStamp = el(doc, "span", "neo-seal-stamp", "枢机");
  sealStamp.setAttribute("aria-hidden", "true");
  const titleTextWrap = el(doc, "div", "neo-title-text");
  const h2 = el(doc, "h2", "neo-heading", "垂拱枢机 · 御前听政台");
  const sub = el(
    doc,
    "p",
    "neo-subtitle",
    "一屏统揽御案急递、军机速诏、翰林译林与宋韵五境；批红与准奏大权尽归御前。",
  );
  titleTextWrap.append(h2, sub);
  titleBox.append(sealStamp, titleTextWrap);

  const bannerActions = el(doc, "div", "neo-banner-actions");
  if (!court.viewer) {
    const runBtn = el(
      doc,
      "button",
      "small gold",
      court.running ? "朝廷执行中…" : `执行待办（${court.openTotal}）`,
    );
    runBtn.type = "button";
    runBtn.disabled = court.running || court.openTotal === 0;
    runBtn.addEventListener("click", () => callbacks.onRunPending?.());
    bannerActions.appendChild(runBtn);
  }
  const doctorBtn = el(doc, "button", "small", "太医院脉案");
  doctorBtn.type = "button";
  doctorBtn.dataset.view = "";
  doctorBtn.addEventListener("click", () => callbacks.onOpenDoctor?.());
  bannerActions.appendChild(doctorBtn);

  const classicBtn = el(doc, "button", "small", "退回六殿分理");
  classicBtn.type = "button";
  classicBtn.dataset.view = "";
  classicBtn.id = "neo-return-classic";
  classicBtn.addEventListener("click", () =>
    callbacks.onReturnClassic?.(context.previousHall || "fengtian"),
  );
  bannerActions.appendChild(classicBtn);

  bannerTop.append(titleBox, bannerActions);
  banner.appendChild(bannerTop);

  // 2. Four Telemetry Water-Slips ("四柱水牌")
  const pillars = el(doc, "div", "neo-pillars");

  // Pillar 1: 御案待理会
  const p1 = el(
    doc,
    "div",
    `neo-pillar ${court.attentionCount > 0 ? "is-alert" : ""}`,
  );
  p1.append(
    el(doc, "span", "neo-pillar-label", "御案待理会"),
    el(doc, "strong", "neo-pillar-value", `${court.attentionCount} 件`),
    el(
      doc,
      "span",
      "neo-pillar-meta",
      `待批红 ${court.approvalCount} · 待准奏 ${court.changesCount} · 待评定 ${court.reviewCount}`,
    ),
  );

  // Pillar 2: 朝堂规制与百官
  const p2 = el(doc, "div", "neo-pillar");
  p2.append(
    el(doc, "span", "neo-pillar-label", "朝堂规制 · 百官"),
    el(
      doc,
      "strong",
      "neo-pillar-value",
      `${court.modeLabel}${court.retreat ? "（修道）" : ""}`,
    ),
    el(
      doc,
      "span",
      "neo-pillar-meta",
      `在任 ${court.appointedCount}/${court.totalOfficials} 员 · 缺位 ${court.vacanciesCount} 处`,
    ),
  );

  // Pillar 3: 户部度支
  const p3 = el(
    doc,
    "div",
    `neo-pillar ${court.treasury.exhausted ? "is-alert" : ""}`,
  );
  p3.append(
    el(doc, "span", "neo-pillar-label", "户部度支 · 算筹"),
    el(
      doc,
      "strong",
      "neo-pillar-value",
      `${fmtNum(court.usage.total)} tokens`,
    ),
    el(
      doc,
      "span",
      "neo-pillar-meta",
      court.treasury.hasLimit
        ? `度支余 ${fmtNum(court.treasury.remaining)} / ${fmtNum(court.treasury.limit)}`
        : `入 ${fmtNum(court.usage.input)} · 出 ${fmtNum(court.usage.output)}${court.usage.cacheHitPercent ? ` · 缓存 ${court.usage.cacheHitPercent}%` : ""}`,
    ),
  );

  // Pillar 4: 翰林院书目
  const p4 = el(doc, "div", "neo-pillar");
  p4.append(
    el(doc, "span", "neo-pillar-label", "翰林院 · 译林"),
    el(
      doc,
      "strong",
      "neo-pillar-value",
      trans.activeTitle ? trans.activeTitle : `书目 ${trans.projectCount} 部`,
    ),
    el(
      doc,
      "span",
      "neo-pillar-meta",
      trans.totalBlocks > 0
        ? `已成 ${trans.finalizedBlocks + trans.approvedBlocks}/${trans.totalBlocks} 组（${trans.completionPercent}%）`
        : `共 ${trans.projectCount} 部本地译书项目`,
    ),
  );

  pillars.append(p1, p2, p3, p4);

  // 3. Sub-mode Tabs ("四司枢机页签")
  const tabBar = el(doc, "div", "neo-tabs");
  tabBar.setAttribute("role", "tablist");
  tabBar.setAttribute("aria-label", "垂拱枢机模式分区");
  for (const tab of NEO_SUBMODES) {
    const btn = el(doc, "button", `neo-tab ${tab.id === submode ? "current" : ""}`);
    btn.type = "button";
    btn.dataset.view = "";
    btn.dataset.neoTab = tab.id;
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", tab.id === submode ? "true" : "false");
    const b = el(doc, "b", "", tab.label);
    const s = el(doc, "span", "", tab.subtitle);
    btn.append(b, s);
    btn.addEventListener("click", () => callbacks.onSelectSubmode?.(tab.id));
    tabBar.appendChild(btn);
  }
  banner.appendChild(tabBar);
  container.append(banner, pillars);

  // 4. Active Sub-mode Workspace Body
  if (submode === "overview") {
    renderOverviewSubmode(doc, container, court, trans, callbacks);
  } else if (submode === "quick-edict") {
    renderQuickEdictSubmode(
      doc,
      container,
      court,
      selectedPresetId,
      draftState,
      callbacks,
    );
  } else if (submode === "translation-neo") {
    renderTranslationNeoSubmode(
      doc,
      container,
      court,
      trans,
      context.textUsage || null,
      callbacks,
    );
  } else if (submode === "ministry-theme") {
    renderMinistryThemeSubmode(
      doc,
      container,
      court,
      currentTheme,
      wusilan,
      compact,
      callbacks,
    );
  }
}

function renderOverviewSubmode(doc, container, court, trans, callbacks) {
  const grid = el(doc, "div", "neo-grid-two");

  // Left Column: 御案急递与待办诏令
  const leftCard = el(doc, "section", "card neo-section");
  const leftHead = el(doc, "h2", "", "御案急递 · 诏令枢机");
  const leftSub = el(
    doc,
    "small",
    "",
    court.attentionCount
      ? `${court.attentionCount} 件待御前亲裁`
      : "当前御案清净，无待批奏折",
  );
  leftHead.appendChild(leftSub);
  const newEdictBtn = el(doc, "button", "small spacer", "军机速诏");
  newEdictBtn.type = "button";
  newEdictBtn.dataset.view = "";
  newEdictBtn.addEventListener("click", () =>
    callbacks.onSelectSubmode?.("quick-edict"),
  );
  leftHead.appendChild(newEdictBtn);
  leftCard.appendChild(leftHead);

  const leftBody = el(doc, "div", "body");
  const queueList =
    court.attentionTasks.length > 0
      ? court.attentionTasks
      : court.activeTasks.length > 0
        ? court.activeTasks
        : court.recentTasks;

  if (queueList.length === 0) {
    const empty = el(
      doc,
      "div",
      "neo-empty",
      "尚无诏令入册。可入「军机速诏」选用六部锦囊下诏，或前往「翰林院」开启译书。",
    );
    leftBody.appendChild(empty);
  } else {
    const listWrap = el(doc, "div", "neo-task-cards");
    for (const t of queueList.slice(0, 6)) {
      const card = el(
        doc,
        "article",
        `neo-task-card ${t._neo.needsAttention ? "needs-attention" : ""}`,
      );
      const top = el(doc, "div", "neo-task-top");
      const idStamp = el(doc, "span", "task-id", `#${t.id}`);
      const dept = el(doc, "span", "neo-task-dept", t.department || "六部");
      const badge = el(
        doc,
        "span",
        `badge ${t._neo.badgeClass}`,
        t._neo.label,
      );
      top.append(idStamp, dept, badge);
      if (t.urgent) {
        top.appendChild(el(doc, "span", "badge urgent", "八百里加急"));
      }
      if (t.worker) {
        top.appendChild(el(doc, "span", "hint", `承办：${t.worker}`));
      }
      card.appendChild(top);

      const firstLine =
        String(t.text || "")
          .split("\n")[0]
          .slice(0, 120) || "（无文）";
      card.appendChild(el(doc, "p", "neo-task-excerpt", firstLine));

      const actRow = el(doc, "div", "neo-task-actions");
      if (!court.viewer) {
        if (t._neo.kind === "approval") {
          const draftBtn = el(
            doc,
            "button",
            "small",
            t.draft ? "重新票拟" : "内阁票拟",
          );
          draftBtn.type = "button";
          draftBtn.addEventListener("click", () => callbacks.onDraftTask?.(t.id));
          const appBtn = el(doc, "button", "small gold", "朱笔批红");
          appBtn.type = "button";
          appBtn.addEventListener("click", () => callbacks.onApproveTask?.(t.id));
          actRow.append(draftBtn, appBtn);
        } else if (t._neo.kind === "review") {
          const accBtn = el(doc, "button", "small accept", "采纳回奏");
          accBtn.type = "button";
          accBtn.addEventListener("click", () =>
            callbacks.onReviewTask?.(t.id, "accept"),
          );
          const rejBtn = el(doc, "button", "small reject", "驳回");
          rejBtn.type = "button";
          rejBtn.addEventListener("click", () =>
            callbacks.onReviewTask?.(t.id, "reject"),
          );
          actRow.append(accBtn, rejBtn);
        }
        if (t.status === "completed" && !t.censure) {
          const cenBtn = el(doc, "button", "small", "都察院复核");
          cenBtn.type = "button";
          cenBtn.addEventListener("click", () => callbacks.onCensorTask?.(t.id));
          actRow.appendChild(cenBtn);
        }
      }
      const inspectBtn = el(
        doc,
        "button",
        "small",
        t._neo.kind === "changes" ? "审阅工部奏本" : "披览全文",
      );
      inspectBtn.type = "button";
      inspectBtn.dataset.view = "";
      inspectBtn.addEventListener("click", () => callbacks.onInspectTask?.(t.id));
      actRow.appendChild(inspectBtn);

      card.appendChild(actRow);
      listWrap.appendChild(card);
    }
    leftBody.appendChild(listWrap);

    const foot = el(doc, "div", "neo-overview-foot");
    foot.appendChild(
      el(
        doc,
        "span",
        "",
        `在册诏令共 ${court.taskTotal} 件 · 待批红 ${court.approvalCount} · 待准奏 ${court.changesCount} · 待评定 ${court.reviewCount}`,
      ),
    );
    const footActs = el(doc, "div", "neo-overview-foot-actions");
    const allTasksBtn = el(doc, "button", "small", "奉天殿诏令全册");
    allTasksBtn.type = "button";
    allTasksBtn.dataset.view = "";
    allTasksBtn.addEventListener("click", () =>
      callbacks.onSwitchHall?.("fengtian"),
    );
    const qijuBtn = el(doc, "button", "small", "查阅起居注");
    qijuBtn.type = "button";
    qijuBtn.dataset.view = "";
    qijuBtn.addEventListener("click", () => callbacks.onSwitchHall?.("qiju"));
    footActs.append(allTasksBtn, qijuBtn);
    foot.appendChild(footActs);
    leftBody.appendChild(foot);
  }
  leftCard.appendChild(leftBody);

  // Right Column: 六部当值派工舆图 + 传统六殿捷径
  const rightCol = el(doc, "div", "neo-stack");

  const minCard = el(doc, "section", "card neo-section");
  const minHead = el(doc, "h2", "", "六部当值与派工路线");
  minHead.appendChild(el(doc, "small", "", `现行：${court.modeLabel}`));
  minCard.appendChild(minHead);
  const minBody = el(doc, "div", "body");
  if (court.departments.length === 0) {
    minBody.appendChild(el(doc, "p", "hint", "正在载入六部路线…"));
  } else {
    const minList = el(doc, "div", "neo-ministry-list");
    for (const d of court.departments) {
      const row = el(doc, "div", "neo-ministry-row");
      const badge = el(doc, "span", "neo-ministry-name", d.label);
      const routeWrap = el(doc, "div", "neo-ministry-route");
      if (Array.isArray(d.route) && d.route.length) {
        d.route.forEach((step, idx) => {
          if (idx > 0) routeWrap.appendChild(el(doc, "span", "arrow", " ▸ "));
          routeWrap.appendChild(
            el(doc, "span", `chip ${idx === 0 ? "emperor" : ""}`, step),
          );
        });
      } else {
        routeWrap.appendChild(
          el(doc, "span", "vacancy", d.vacancy || "正副俱缺"),
        );
      }
      const quickBtn = el(doc, "button", "small", "拟诏");
      quickBtn.type = "button";
      quickBtn.dataset.view = "";
      quickBtn.addEventListener("click", () =>
        callbacks.onQuickDepartmentEdict?.(d.code),
      );
      row.append(badge, routeWrap, quickBtn);
      minList.appendChild(row);
    }
    minBody.appendChild(minList);
  }
  minCard.appendChild(minBody);

  // Hall Quick Matrix ("六殿巡幸罗盘")
  const hallCard = el(doc, "section", "card neo-section");
  const hallHead = el(doc, "h2", "", "紫垣六殿 · 巡幸直达");
  hallHead.appendChild(el(doc, "small", "", "保留传统六殿全部礼制与深层功能"));
  hallCard.appendChild(hallHead);
  const hallBody = el(doc, "div", "body neo-hall-matrix");
  const hallSpecs = [
    {
      id: "translation",
      name: "翰林院",
      desc: "译稿 · 资料 · 质检 · 导出",
      stat: trans.activeTitle || `${trans.projectCount} 部书目`,
    },
    {
      id: "fengtian",
      name: "奉天殿",
      desc: "诏令队列 · 奏本审阅 · 排程",
      stat: `${court.taskTotal} 件诏令`,
    },
    {
      id: "huagai",
      name: "华盖殿",
      desc: "三制改易 · 西苑修道 · 补缺",
      stat: court.modeLabel,
    },
    {
      id: "wenhua",
      name: "文华殿",
      desc: "百官任免 · 考成簿 · 度支奏销",
      stat: `${court.appointedCount} 员在任`,
    },
    {
      id: "wuying",
      name: "武英殿",
      desc: "实录检索 · 兵部驿站 · 作品关注",
      stat: "旧案与驿传",
    },
    {
      id: "qiju",
      name: "起居注",
      desc: "事件簿全览 · 按官按时稽考",
      stat: "铁证留痕",
    },
  ];
  for (const h of hallSpecs) {
    const tile = el(doc, "button", "neo-hall-tile");
    tile.type = "button";
    tile.dataset.view = "";
    tile.dataset.gotoHall = h.id;
    tile.append(
      el(doc, "b", "neo-tile-title", h.name),
      el(doc, "span", "neo-tile-desc", h.desc),
      el(doc, "span", "neo-tile-stat", h.stat),
    );
    tile.addEventListener("click", () => callbacks.onSwitchHall?.(h.id));
    hallBody.appendChild(tile);
  }
  hallCard.appendChild(hallBody);

  rightCol.append(minCard, hallCard);
  grid.append(leftCard, rightCol);
  container.appendChild(grid);
}
