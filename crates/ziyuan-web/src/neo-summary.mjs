// Pure constants and state summary helpers for 垂拱枢机 (Neo Functional Mode).
// Shared between `/assets/neo-summary.mjs`, `/assets/neo-panel.mjs`, and `node --test`.

export const NEO_SUBMODES = Object.freeze([
  {
    id: "overview",
    label: "垂拱总览",
    subtitle: "御案急递 · 六部当值 · 度支脉案",
  },
  {
    id: "quick-edict",
    label: "军机速诏",
    subtitle: "六部锦囊 · 拟诏直发 · 玉玺授受",
  },
  {
    id: "translation-neo",
    label: "译林枢机",
    subtitle: "翰林书目 · 章卷牙牌 · 质检巡检",
  },
  {
    id: "ministry-theme",
    label: "雅集与朝纲",
    subtitle: "宋韵设色 · 玄夜秉烛 · 制度改易",
  },
]);

export const CLASSICAL_THEMES = Object.freeze([
  {
    id: "tianqing",
    name: "汝窑天青",
    badge: "宋瓷雅韵",
    poem: "雨过天青云破处，这般颜色做将来",
    desc: "澄心堂暖宣为底，配汝窑粉青与一点胭脂印泥，温润如玉，冷暖相宜。",
    swatches: ["#f5f2eb", "#fcfaf5", "#e3ece9", "#335c53", "#a3483c"],
  },
  {
    id: "mo",
    name: "墨分五色",
    badge: "善本水墨",
    poem: "生绢水墨焦浓重淡清，古松烟色入书卷",
    desc: "生绢暖宣上焦、浓、重、淡、清五阶松烟墨，配古印丹砂，静穆冲淡。",
    swatches: ["#f1ede4", "#faf8f3", "#e5e0d5", "#45413a", "#964237"],
  },
  {
    id: "qinglv",
    name: "青绿山水",
    badge: "千里江山",
    poem: "远山花青融云气，曲水流觞入画屏",
    desc: "素绢暖底配远山花青、石绿与赭石，摒弃沉重黑蓝，清旷雅致。",
    swatches: ["#f3f2eb", "#fbfaf6", "#dce6e7", "#2b585c", "#a6523a"],
  },
  {
    id: "xiangzhi",
    name: "宣和缃帙",
    badge: "秘阁牙签",
    poem: "秘阁牙签缃缥色，藕荷沉香伴书卷",
    desc: "宋刻秘阁藏书熟宣米缃配紫檀沉香与藕荷，温煦醇厚，白昼久读不倦。",
    swatches: ["#f4eee3", "#fcf8f1", "#e8ded0", "#694b39", "#9e4539"],
  },
  {
    id: "ye",
    name: "玄夜秉烛",
    badge: "夜间模式",
    poem: "银烛秋光冷画屏，磁青笺上泥金明",
    desc: "取明代磁青乌金笺与松烟墨底，配素绢暖白字与粉青烛影，专为秉烛夜读与夜间听政设色。",
    swatches: ["#171a19", "#1f2422", "#272d2b", "#e3ded3", "#4c7a6e"],
  },
]);

export const NEO_EDICT_PRESETS = Object.freeze([
  {
    id: "works-audit",
    title: "工部 · 巡检代码隐患",
    badge: "只读巡检",
    department: "works",
    departmentLabel: "工部",
    tools: ["read_file", "search_code"],
    scope: "crates",
    text: "全面巡检指定模块内的错误处理、边界条件与潜在死锁或资源泄漏，列出文件与行号依据，不修改文件。",
    desc: "仅授读文件与搜代码之权，适合先行摸底代码现状。",
  },
  {
    id: "works-plan",
    title: "工部 · 拟定修缮条陈",
    badge: "条陈方案",
    department: "works",
    departmentLabel: "工部",
    tools: ["read_file", "search_code"],
    scope: "crates",
    text: "梳理当前模块结构并拟定修缮条陈：1. 拟改动或新增之文件路径；2. 分步改法与接口边界；3. 验功测试方案。待批复后再授写权。",
    desc: "先出只读条陈方案，回奏后可一键「依此回奏授写权」下发工部。",
  },
  {
    id: "works-repair",
    title: "工部 · 动手修缮并验功",
    badge: "受控写权",
    department: "works",
    departmentLabel: "工部",
    tools: ["read_file", "search_code", "write_file", "run_tests"],
    scope: "crates",
    text: "按既定边界实施代码修缮，补充相应单元测试，用 staged_diff 自审暂存改动并在号舍内执行 run_tests 核验通过；改动暂存呈报，待御览准奏后落盘。",
    desc: "授改文件与跑测试之权（含 replace_text、staged_diff、revert_staged）；改动仅暂存事件簿，须亲自准奏方才落盘。",
  },
  {
    id: "justice-security",
    title: "刑部 · 勘验越权与注入",
    badge: "刑名风宪",
    department: "justice",
    departmentLabel: "刑部",
    tools: ["read_file", "search_code"],
    scope: "crates, SECURITY.md",
    text: "勘验鉴权令牌、观政只读边界、路径规范化及外部输入防注入防线，逐项列出风险点与核验凭证。",
    desc: "由刑部按风宪口径核查权限边界与安全防线。",
  },
  {
    id: "rites-chronicle",
    title: "礼部 · 纂修实录与文书",
    badge: "典章文书",
    department: "rites",
    departmentLabel: "礼部",
    tools: ["read_file", "search_code"],
    scope: "docs, README.md, CHANGELOG.md",
    text: "核对现行使用指南、架构文档与代码实现口径是否一致，指出遗漏或过时之处并拟定修订文稿。",
    desc: "由礼部按「结论、依据、未办之事」三段体例呈报典章核对结果。",
  },
  {
    id: "personnel-arch",
    title: "吏部 · 考校模块职掌",
    badge: "考功建制",
    department: "personnel",
    departmentLabel: "吏部",
    tools: ["read_file", "search_code"],
    scope: "crates, Cargo.toml",
    text: "梳理工作区内各 crate 的职责边界、公共接口与依赖层次，指出耦合过重之处并提出拆分或精简建议。",
    desc: "由吏部考校模块分职与依赖秩序。",
  },
]);

export function classifyTaskAttention(task, retreat = false) {
  if (!task || typeof task !== "object") {
    return {
      needsAttention: false,
      kind: "unknown",
      label: "未知",
      badgeClass: "pending",
      primaryAction: null,
    };
  }
  if (task.needs_approval) {
    return {
      needsAttention: true,
      kind: "approval",
      label: "待批红",
      badgeClass: "awaiting",
      primaryAction: "approve",
    };
  }
  if (
    task.status === "completed" &&
    task.changes &&
    task.changes.state === "proposed"
  ) {
    return {
      needsAttention: true,
      kind: "changes",
      label: "待准奏",
      badgeClass: "awaiting",
      primaryAction: "changes",
    };
  }
  if (task.status === "completed" && !task.review && !retreat) {
    return {
      needsAttention: true,
      kind: "review",
      label: "待评定",
      badgeClass: "completed",
      primaryAction: "review",
    };
  }
  if (task.status === "assigned") {
    return {
      needsAttention: false,
      kind: "assigned",
      label: "执行中",
      badgeClass: "assigned",
      primaryAction: "inspect",
    };
  }
  if (task.status === "pending") {
    return {
      needsAttention: false,
      kind: "pending",
      label: "待办",
      badgeClass: "pending",
      primaryAction: "inspect",
    };
  }
  if (task.review) {
    return {
      needsAttention: false,
      kind: task.review.verdict || "reviewed",
      label: task.review.label || "已评定",
      badgeClass: task.review.verdict || "completed",
      primaryAction: "inspect",
    };
  }
  const fallbackLabels = {
    completed: "已完成",
    failed: "失败",
    cancelled: "已撤销",
  };
  return {
    needsAttention: false,
    kind: task.status || "unknown",
    label: fallbackLabels[task.status] || String(task.status || "未知"),
    badgeClass: task.status || "pending",
    primaryAction: "inspect",
  };
}

export function summarizeCourtForNeo(state) {
  if (!state || typeof state !== "object") {
    return {
      ready: false,
      viewer: true,
      modeCode: "chancellor",
      modeLabel: "未载入",
      retreat: false,
      running: false,
      watching: false,
      taskTotal: 0,
      openTotal: 0,
      attentionCount: 0,
      approvalCount: 0,
      changesCount: 0,
      reviewCount: 0,
      runningCount: 0,
      pendingCount: 0,
      attentionTasks: [],
      activeTasks: [],
      recentTasks: [],
      usage: {
        input: 0,
        output: 0,
        total: 0,
        cacheRead: 0,
        cacheHitPercent: 0,
        cost: null,
      },
      treasury: {
        hasLimit: false,
        remaining: 0,
        limit: 0,
        usedPercent: 0,
        exhausted: false,
      },
      vacanciesCount: 0,
      vacancies: [],
      departments: [],
      appointedCount: 0,
      totalOfficials: 0,
    };
  }

  const retreat = Boolean(state.retreat);
  const rawTasks = Array.isArray(state.tasks) ? [...state.tasks].reverse() : [];
  let approvalCount = 0;
  let changesCount = 0;
  let reviewCount = 0;
  let runningCount = 0;
  let pendingCount = 0;

  const attentionTasks = [];
  const activeTasks = [];

  for (const t of rawTasks) {
    const info = classifyTaskAttention(t, retreat);
    const enriched = { ...t, _neo: info };
    if (info.needsAttention) {
      attentionTasks.push(enriched);
      if (info.kind === "approval") approvalCount += 1;
      else if (info.kind === "changes") changesCount += 1;
      else if (info.kind === "review") reviewCount += 1;
    } else if (t.status === "assigned") {
      runningCount += 1;
      activeTasks.push(enriched);
    } else if (t.status === "pending") {
      pendingCount += 1;
      activeTasks.push(enriched);
    }
  }

  const input = Number(state.usage?.input || 0);
  const output = Number(state.usage?.output || 0);
  const cacheRead = Number(state.usage?.cache_read || 0);
  const cacheHitPercent =
    cacheRead > 0 && input > 0
      ? Math.round((Math.min(cacheRead, input) / input) * 100)
      : 0;

  const hasTreasury = Boolean(
    state.treasury && Number(state.treasury.limit) > 0,
  );
  const treLimit = hasTreasury ? Number(state.treasury.limit) : 0;
  const treRem = hasTreasury ? Number(state.treasury.remaining) : 0;
  const treUsedPct =
    hasTreasury && treLimit > 0
      ? Math.min(
          100,
          Math.max(0, Math.round(((treLimit - treRem) / treLimit) * 100)),
        )
      : 0;

  const officials = Array.isArray(state.officials) ? state.officials : [];
  const appointedCount = officials.filter(
    (o) => o && o.office && !o.purged,
  ).length;
  const vacancies = Array.isArray(state.vacancies) ? state.vacancies : [];
  const departments = Array.isArray(state.departments) ? state.departments : [];

  return {
    ready: true,
    viewer: Boolean(state.viewer),
    modeCode: state.mode?.code || "chancellor",
    modeLabel: state.mode?.label || "—",
    modes: Array.isArray(state.modes) ? state.modes : [],
    retreat,
    running: Boolean(state.running),
    watching: Boolean(state.watching),
    taskTotal: Number(state.task_total ?? rawTasks.length),
    openTotal: Number(state.open_total ?? runningCount + pendingCount),
    attentionCount: attentionTasks.length,
    approvalCount,
    changesCount,
    reviewCount,
    runningCount,
    pendingCount,
    attentionTasks,
    activeTasks,
    recentTasks: rawTasks
      .slice(0, 8)
      .map((t) => ({ ...t, _neo: classifyTaskAttention(t, retreat) })),
    usage: {
      input,
      output,
      total: input + output,
      cacheRead,
      cacheHitPercent,
      cost: state.cost || null,
    },
    treasury: {
      hasLimit: hasTreasury,
      remaining: treRem,
      limit: treLimit,
      usedPercent: treUsedPct,
      exhausted: hasTreasury && treRem === 0,
    },
    vacanciesCount: vacancies.length,
    vacancies,
    departments,
    appointedCount,
    totalOfficials: officials.filter((o) => o && !o.purged).length,
  };
}

export function summarizeTranslationForNeo(
  projectsList = [],
  activeProjectDetail = null,
) {
  const projects = Array.isArray(projectsList) ? projectsList : [];
  const detail =
    activeProjectDetail && typeof activeProjectDetail === "object"
      ? activeProjectDetail
      : null;
  const projMeta = detail?.project || projects[0] || null;
  const outline = Array.isArray(detail?.outline) ? detail.outline : [];

  let totalBlocks = 0;
  let finalizedBlocks = 0;
  let approvedBlocks = 0;
  let draftBlocks = 0;
  let untranslatedBlocks = 0;

  const topStatuses = Array.isArray(detail?.statuses) ? detail.statuses : [];
  const topStateMap = new Map(topStatuses.map((bs) => [bs.block, bs]));
  const chapters = outline.map((ch, idx) => {
    const blockIds = Array.isArray(ch.blocks) ? ch.blocks : [];
    const blockStates = Array.isArray(ch.block_states) ? ch.block_states : [];
    const stateMap = new Map(blockStates.map((bs) => [bs.block, bs]));
    const blocks = blockIds.map((bid, bIdx) => {
      totalBlocks += 1;
      const stObj = stateMap.get(bid) || topStateMap.get(bid);
      const rawState = stObj?.state?.state || stObj?.state || "untranslated";
      let category = "untranslated";
      let label = stObj?.label || "待初译";
      if (rawState === "finalized" || rawState === "human_finalized") {
        category = "finalized";
        label = stObj?.label || "已定稿";
        finalizedBlocks += 1;
      } else if (
        rawState === "applied" ||
        rawState === "awaiting_yulan" ||
        rawState === "approved" ||
        rawState === "human_approved" ||
        rawState === "translated"
      ) {
        category = "approved";
        label = stObj?.label || "已准奏";
        approvedBlocks += 1;
      } else if (
        rawState === "awaiting_approval" ||
        rawState === "running" ||
        rawState === "stale" ||
        rawState === "human_draft" ||
        rawState === "human_submitted" ||
        rawState === "human_stale" ||
        rawState === "uncertain"
      ) {
        category = "draft";
        label = stObj?.label || (rawState === "human_stale" || rawState === "stale" ? "待重修" : "修撰中");
        draftBlocks += 1;
      } else {
        label = rawState === "not_started" ? "待初译" : (stObj?.label || "待初译");
        untranslatedBlocks += 1;
      }
      return {
        id: bid,
        index: bIdx + 1,
        rawState: String(rawState),
        category,
        label,
      };
    });
    return {
      chapterId: ch.chapter,
      index: idx + 1,
      title: ch.title || `第 ${idx + 1} 章`,
      paragraphs: Number(ch.paragraphs || 0),
      blocks,
    };
  });

  const doneCount = finalizedBlocks + approvedBlocks;
  const completionPercent =
    totalBlocks > 0 ? Math.round((doneCount / totalBlocks) * 100) : 0;

  return {
    projectCount: projects.length,
    projects,
    activeId: projMeta?.id || null,
    activeTitle: projMeta?.title || (projects.length ? projects[0].title : null),
    sourceLanguage: projMeta?.source_language || null,
    chapterCount: chapters.length || Number(projMeta?.chapters || 0),
    totalBlocks,
    finalizedBlocks,
    approvedBlocks,
    draftBlocks,
    untranslatedBlocks,
    completionPercent,
    chapters,
  };
}

