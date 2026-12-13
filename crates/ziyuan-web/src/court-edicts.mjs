// 奉天殿 · 诏令卡片、逐段 diff 审阅与御定排程模块
// Shared between `/assets/court-edicts.mjs` and `node --test`.

export const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

export const fmt = (n) => Number(n).toLocaleString("zh-CN");

export const STATUS_LABEL = {
  pending: "待办",
  assigned: "执行中",
  completed: "已完成",
  failed: "失败",
  cancelled: "已撤销",
};

function cost(text) {
  return text ? `（${esc(text)}）` : "";
}

// 待理会：须皇帝亲手处置（批红、评定、准奏）。
export function needsEmperor(t, state) {
  return !!(
    t.needs_approval
    || (t.status === "completed" && !t.review && !state?.retreat)
    || (t.changes && t.changes.state === "proposed" && t.status === "completed")
  );
}

export const EDICT_FILTERS = [
  ["all", "全部", () => true],
  ["attention", "待理会", (t, state) => needsEmperor(t, state)],
  ["open", "进行中", (t) => (t.status === "pending" || t.status === "assigned") && !t.needs_approval],
  ["closed", "已结", (t, state) => !needsEmperor(t, state) && t.status !== "pending" && t.status !== "assigned"],
];

export function taskRow(t, { selected, state }) {
  const status = t.needs_approval ? ["awaiting", "待批红"]
    : t.status === "completed" && t.changes && t.changes.state === "proposed" ? ["awaiting", "待准奏"]
    : t.status === "completed" && !t.review ? ["completed", "待评定"]
    : t.review ? [t.review.verdict, t.review.label]
    : [t.status, STATUS_LABEL[t.status] || t.status];
  const first = String(t.text || "").split("\n")[0];
  return `<li class="edict-row ${esc(t.status)}${String(t.id) === String(selected) ? " selected" : ""}${needsEmperor(t, state) ? " attention" : ""}" data-select="${esc(t.id)}" tabindex="0">
    <span class="row-id">${esc(t.id)}</span>
    <span class="row-main"><span class="row-text">${esc(first)}</span>
      <span class="row-meta">${esc(t.department)}${t.worker ? ` · ${esc(t.worker)}` : ""}${t.urgent ? " · 加急" : ""}</span></span>
    <span class="dot ${esc(status[0])}">${esc(status[1])}</span></li>`;
}

export function taskHtml(t, {
  state,
  streams = {},
  activeTools = {},
  toolHistory = {},
  debating = {},
  diffPrefs = { layout: "unified", engine: "builtin" },
  deltaFor = () => null,
}) {
  const open = t.status === "pending" || t.status === "assigned";
  const seal = t.seal.default ? "" :
    `<span class="badge seal" title="玉玺">玉玺 · ${esc(t.seal.tools.join("、") || "无工具")} · ${esc(t.seal.scope.join("、"))}${t.seal.mcp.length ? ` · 外藩 ${esc(t.seal.mcp.join("、"))}` : ""}</span>`;
  const review = t.review ? `<span class="badge ${esc(t.review.verdict)}">${esc(t.review.label)}${t.review.note ? "：" + esc(t.review.note) : ""}</span>` : "";
  const meta = [
    t.worker ? `承办：${esc(t.worker)}` : "",
    t.tool_calls ? `工具 ${t.tool_calls} 次${t.tool_failures ? `（失败 ${t.tool_failures}）` : ""}` : "",
    t.budget ? `度支 ${fmt(t.usage.input + t.usage.output)} / ${fmt(t.budget)}` : "",
    t.usage.input + t.usage.output ? `用量 ${fmt(t.usage.input)} / ${fmt(t.usage.output)}${t.usage.cache_read ? `（缓存命中 ${fmt(t.usage.cache_read)}${t.usage.input ? ` [${Math.round((Math.min(t.usage.cache_read, t.usage.input) / t.usage.input) * 100)}%]` : ""}）` : ""}${t.model ? ` · ${esc(t.model)}` : ""}${cost(t.cost)}` : "",
  ].filter(Boolean).map((m) => `<span>${m}</span>`).join("");
  let body = "";
  if ((streams[t.id] !== undefined || activeTools[t.id]) && open) {
    const activeBadge = activeTools[t.id]
      ? `<div class="hint" id="tool-live-${t.id}">当前工具：${esc(activeTools[t.id])}</div>`
      : `<div class="hint" id="tool-live-${t.id}" hidden></div>`;
    body = `${activeBadge}<div class="reply stream" id="stream-${t.id}">${esc(streams[t.id] || "")}</div>`;
  } else if (t.status === "completed") {
    body = `<div class="reply">${esc(t.detail)}</div>`;
  } else if (t.status === "failed") {
    body = `<div class="reply error">${esc(t.detail)}</div>`;
  }
  const traces = toolHistory[t.id] || [];
  if (traces.length) {
    const items = traces.map((tr) => {
      const mark = tr.phase === "started" ? "▸" : (tr.ok ? "✓" : "✗");
      const cls = tr.phase === "started" ? "" : (tr.ok ? "ok" : "err");
      const right = tr.phase === "started"
        ? "运行中…"
        : (tr.duration_ms != null ? `${tr.duration_ms < 1000 ? `${tr.duration_ms}ms` : `${(tr.duration_ms / 1000).toFixed(1)}s`}` : "");
      return `<li><span class="${cls}">[第 ${esc(tr.step)} 步] ${mark} ${esc(tr.tool)}${tr.summary ? " " + esc(tr.summary) : ""}</span><span>${esc(right)}</span></li>`;
    }).join("");
    body += `<details class="tool-trace-history" id="tool-history-${t.id}" ${open ? "open" : ""}><summary>工具执行轨迹（${traces.length} 条记录）</summary><ul>${items}</ul></details>`;
  }
  if (t.dag) {
    const d = t.dag;
    const fields = [
      d.dependencies.length ? `先办 ${d.dependencies.map((id) => "#" + id).join("、")}` : "无依赖",
      d.attempts != null ? `尝试上限 ${d.attempts}` : "",
      d.deadline != null ? `期限 ${new Date(d.deadline * 1000).toLocaleString("zh-CN")}` : "",
      d.budget != null ? `度支 ${d.budget} tokens` : "",
      d.artifact ? `约定产出：${d.artifact}` : "",
      d.approval_required ? "内阁制下另须批红" : "",
      d.idempotency_key ? `节点键：${d.idempotency_key}` : "",
    ].filter(Boolean);
    body += `<div class="meta" aria-label="已保存排程">${fields.map((f) => `<span>${esc(f)}</span>`).join("")}</div>`;
  }
  if (t.split) {
    const s = t.split;
    const canAdjust = !state.viewer && t.status === "pending";
    const rows = s.subtasks.map((sub) => {
      const editDeps = canAdjust && sub.status === "pending"
        ? ` <button class="small" data-dag-deps="${sub.id}" data-current-deps="${(sub.deps || []).join(",")}">改依赖</button>` : "";
      return `<li>#${sub.id} <span class="badge ${esc(sub.status)}">${STATUS_LABEL[sub.status] || esc(sub.status)}</span> ${esc(sub.worker || "?")}：${esc(sub.text)}${sub.deps && sub.deps.length ? `（先办 ${sub.deps.map((d) => `#${d}`).join("、")}）` : ""}${sub.blocked_by ? ` <span class="badge failed" title="上游须完成且改动须已准奏；失败、撤销或驳回会保持受阻">受 #${sub.blocked_by} 所阻</span>` : ""}${editDeps}</li>`;
    }).join("");
    const staff = canAdjust
      ? (state.officials || []).filter((o) => o.office && o.speciality.label === t.department && !o.office.code.startsWith("minister:"))
      : [];
    const addBox = canAdjust && s.subtasks.length < 8 && staff.length
      ? `<details class="plan-exec"><summary>运行中追加子诏令（${s.subtasks.length}/8）</summary><div class="plan-exec-body"><label>承办官员<select id="dag-add-worker-${t.id}">${staff.map((o) => `<option value="${o.id}">#${o.id} ${esc(o.name)} · ${esc(o.office.label)}</option>`).join("")}</select></label><label>子诏令内容<input id="dag-add-text-${t.id}" type="text" placeholder="写明查办事项"></label><label>前置依赖（同批诏令 ID，逗号分隔，可选）<input id="dag-add-deps-${t.id}" type="text" placeholder="如 ${s.subtasks.map((x) => x.id).slice(0, 2).join(",")}"></label><label>约定产出（可选）<input id="dag-add-artifact-${t.id}" type="text" placeholder="如 docs/report.md"></label><button class="small gold" type="button" data-dag-add="${t.id}">确认追加</button></div></details>` : "";
    const splitState = t.status === "pending" ? (s.open ? `${s.open} 件未结` : "待尚书汇总") : "已汇总";
    body += `<div class="split"><b>多官分办</b>　${esc(s.note)}（${splitState}）<ul>${rows}</ul>${addBox}</div>`;
  }
  const speechHtml = (sp) =>
    `<p><span class="who">${esc(sp.office)}${esc(sp.name || "?")}</span> <span class="persona">${esc(sp.persona)}</span>：${esc(sp.text)}</p>`;
  if (debating[t.id]) {
    body += `<div class="debate live"><b>廷议进行中…</b>${debating[t.id].map(speechHtml).join("")}</div>`;
  } else if (t.debates?.length) {
    const last = t.debates[t.debates.length - 1];
    const earlier = t.debates.length > 1 ? `，前 ${t.debates.length - 1} 场从略` : "";
    body += `<details class="debate" open><summary><b>廷议纪要</b>　第 ${t.debates.length} 场，${last.length} 段发言${earlier}；供票拟与承办参考，不改派工与玉玺</summary>${last.map(speechHtml).join("")}</details>`;
  }
  if (t.suspicions?.length) {
    const rows = t.suspicions.map((f, i) => {
      const r = f.review;
      const verdict = r ? `<div class="recheck ${r.upheld ? "upheld" : "cleared"}">刑部${esc(r.reviewer || "?")}复勘：<b>${esc(r.label)}</b>${r.model ? `（${esc(r.model)}）` : ""}——${esc(r.note)}</div>` : "";
      const action = f.acquitted ? `<span class="acquitted">已平反</span>`
        : state.retreat ? "" : `<button class="small" data-acquit="${t.id}" data-index="${i}">平反</button>`;
      return `<li class="${f.acquitted ? "done" : ""}"><span class="flag-line"><span><b>${esc(f.bureau)}</b>（${esc(f.source)}）${esc(f.threat)}：「${esc(f.excerpt)}」</span>${action}</span>${verdict}</li>`;
    }).join("");
    const standing = t.suspicions.filter((f) => !f.acquitted);
    const recheckBtn = t.suspicions.some((f) => !f.review && !f.acquitted)
      ? `<button class="small" data-recheck="${t.id}">刑部复勘</button>` : "";
    const blocked = state.retreat && standing.length && t.status === "completed" && !t.review ? "；司礼监不敢代批，待陛下回朝" : "";
    body += `<div class="flags"><div class="flag-head"><span><b>刑部与锦衣卫密报</b> <span class="hint">关键词机械检出，可能误报；玉玺不因此改变；平反后不再妨碍代批${blocked}</span></span>${recheckBtn}</div><ul>${rows}</ul></div>`;
  }
  if (t.censure) {
    const c = t.censure;
    body += `<div class="censure ${esc(c.verdict)}"><b>都察院${esc(c.label)}</b>　左都御史${esc(c.censor || "?")}${c.model ? `（${esc(c.model)}）` : ""}：${esc(c.note)}
<span class="ev">复核时记录：${esc(c.evidence)}${c.verified ? " · 当时有据可查" : ""}</span></div>`;
  }
  if (t.test_evidence && (t.changes || t.censure || t.test_evidence.last_result !== null)) {
    body += `<div class="hint">验功所据：${esc(t.test_evidence.text)}</div>`;
  }
  const censorBtn = t.status === "completed" && !t.censure
    ? `<button class="small" data-censor="${t.id}">都察院复核</button>` : "";
  let actions = censorBtn ? `<div class="review-row"><span style="flex:1"></span>${censorBtn}</div>` : "";
  if (t.status === "completed" && !t.review && state.retreat) {
    actions = `<div class="review-row"><span class="hint" style="flex:1">陛下修道中，回奏由司礼监代批</span>${censorBtn}</div>`;
  } else if (t.status === "completed" && !t.review) {
    actions = `<div class="review-row">
      <input type="text" id="note-${t.id}" data-keep placeholder="评语（可选）">
      <button class="small accept" data-review="${t.id}" data-verdict="accept">采纳</button>
      <button class="small reject" data-review="${t.id}" data-verdict="reject">驳回</button>${censorBtn}</div>`;
  } else if (open) {
    const approve = t.needs_approval && state.retreat
      ? `<span class="hint">执行时由司礼监代批红</span>`
      : t.needs_approval ? `<button class="small gold" data-approve="${t.id}">朱笔批红</button>` : "";
    const split = t.status === "pending" && !t.split && !t.parent
      ? `<button class="small" data-split="${t.id}" title="尚书把此诏令拆给本部官员分办，事后汇总">尚书分办</button><button class="small" data-schedule="${t.id}">御定排程</button>` : "";
    const debate = t.status === "pending" && !debating[t.id]
      ? `<button class="small" data-debate="${t.id}" title="宰辅、本部长官与御史按各自性格文风轮流辩论两轮">廷议</button>` : "";
    const urgent = t.urgent ? "" : `<button class="small" data-urgent="${t.id}" title="兵部：插队先行，时限加倍">八百里加急</button>`;
    actions = `<div class="review-row"><span style="flex:1"></span>${urgent}${debate}${split}${approve}<button class="small" data-cancel="${t.id}">撤销诏令</button></div>`;
  }
  if (t.changes) {
    const c = t.changes;
    const changeStateLabel = { proposed: "待准奏", applied: "已落盘", discarded: "已驳回" }[c.state];
    const pending = c.state === "proposed";
    const hunkLine = (h) => {
      const n = h.number;
      const box = pending ? `<label class="pick"><input type="checkbox" checked data-keep id="hunk-${t.id}-${n}" class="hunk-${t.id}" data-n="${n}" data-censure="${h.censure ? esc(h.censure.verdict) : ""}"> 准此段</label>` : "";
      const mark = { approved: ` <span class="badge completed">此段已准</span>`, rejected: ` <span class="badge failed">此段驳回</span>` }[h.status] || "";
      const note = h.censure
        ? `<span class="hunk-censure ${esc(h.censure.verdict)}"><b>御史·${esc(h.censure.label)}</b>：${esc(h.censure.note)}</span>`
        : "";
      return `<span class="hunk">@@ 第 ${n} 段 · 原第 ${h.lines[0]?.old ?? 1} 行 @@${box}${mark}</span>${note}`;
    };
    const codeLine = (l) => {
      const code = l.spans.map((s) => {
        const cls = [s.token ? "tk-" + s.token : "", s.changed ? "em" : ""].filter(Boolean).join(" ");
        return cls ? `<span class="${cls}">${esc(s.text)}</span>` : esc(s.text);
      }).join("");
      return `<span class="${{ "+": "add", "-": "del" }[l.kind] || "ctx"}"><span class="ln">${l.old ?? ""}</span><span class="ln">${l.new ?? ""}</span><span class="sign">${l.kind === " " ? "" : l.kind}</span>${code}</span>`;
    };
    const cell = (l, side) => l
      ? `<span class="${{ "+": "add", "-": "del" }[l.kind] || "ctx"}"><span class="ln">${(side === "old" ? l.old : l.new) ?? ""}</span><span class="sign">${l.kind === " " ? "" : l.kind}</span><span class="code">${l.spans.map((s) => {
          const cls = [s.token ? "tk-" + s.token : "", s.changed ? "em" : ""].filter(Boolean).join(" ");
          return cls ? `<span class="${cls}">${esc(s.text)}</span>` : esc(s.text);
        }).join("")}</span></span>`
      : `<span class="none"></span>`;
    const splitLines = (lines) => {
      let out = "";
      for (let i = 0; i < lines.length;) {
        if (lines[i].kind === " ") { out += `<span class="row">${cell(lines[i], "old")}${cell(lines[i], "new")}</span>`; i++; continue; }
        const dels = [], adds = [];
        while (i < lines.length && lines[i].kind === "-") dels.push(lines[i++]);
        while (i < lines.length && lines[i].kind === "+") adds.push(lines[i++]);
        for (let k = 0; k < Math.max(dels.length, adds.length); k++) out += `<span class="row">${cell(dels[k], "old")}${cell(adds[k], "new")}</span>`;
      }
      return out;
    };
    const split = diffPrefs.layout === "split";
    const rendered = diffPrefs.engine === "delta" && state.delta ? deltaFor(t.id, c.version, split) : null;
    const hunkBody = (h) => {
      const d = rendered && rendered.hunks && rendered.hunks[h.number];
      if (d && d.html) return d.html.map((l) => `<span class="dl">${l || " "}</span>`).join("");
      const note = rendered && rendered.loading ? `<span class="note">delta 渲染中…</span>`
        : rendered && (rendered.error || (d && d.error)) ? `<span class="note">delta 未能渲染（${esc(rendered.error || d.error)}），改用内置预览</span>` : "";
      return note + (split ? splitLines(h.lines) : h.lines.map(codeLine).join(""));
    };
    const hashNote = (f) => f.base_hash ? `<span class="hash" title="呈报时原文的 ${esc(f.base_hash)}；原文变了则准奏被拒">原文摘要 ${esc(f.base_hash.replace("sha256:", "").slice(0, 12))}</span>` : `<span class="hash">新建，无原文</span>`;
    const stat = (f) => `<span class="plus">+${f.additions}</span> <span class="minus">−${f.deletions}</span>`;
    const staleMark = (f) => pending && f.stale ? ` <span class="badge failed">原文已变</span>` : "";
    const files = c.files.map((f, i) => `<details id="diff-${t.id}-${i}" ${pending ? "open" : ""}>
      <summary>${esc(f.path)}${f.deleted ? "（删除）" : f.created ? "（新建）" : ""} ${stat(f)} ${hashNote(f)}${staleMark(f)}</summary>
      <pre class="diff">${f.hunks.map((h) => hunkLine(h) + hunkBody(h)).join("")}</pre></details>`).join("");
    const hunks = c.files.reduce((n, f) => n + f.hunks.length, 0);
    const adds = c.files.reduce((n, f) => n + f.additions, 0), dels = c.files.reduce((n, f) => n + f.deletions, 0);
    const note = c.skipped.length ? `（驳回第 ${c.skipped.join("、")} 段）` : "";
    const bar = `<div class="diff-bar">视图 ${[["unified", "统一"], ["split", "左右"]].map(([k, l]) => `<button class="small${diffPrefs.layout === k ? " current" : ""}" data-diff-layout="${k}">${l}</button>`).join("")}<span class="gap"></span>渲染 <button class="small${diffPrefs.engine !== "delta" ? " current" : ""}" data-diff-engine="builtin">内置</button><button class="small${diffPrefs.engine === "delta" ? " current" : ""}" data-diff-engine="delta"${state.delta ? "" : " disabled title=\"未找到 git-delta：设 ZIYUAN_DELTA 为其可执行文件路径后重启\""}>delta</button></div>`;
    const tree = c.files.length > 1 ? `<ul class="diff-tree">${c.files.map((f, i) => `<li><button class="jump" data-diff-jump="diff-${t.id}-${i}">${esc(f.path)}</button> ${f.deleted ? "删除" : f.created ? "新建" : "改写"} ${stat(f)}${staleMark(f)}</li>`).join("")}</ul>` : "";
    body += `<div class="changes"><b>工部奏本</b>　改动 ${c.files.length} 个文件 ${hunks} 段 <span class="plus">+${adds}</span> <span class="minus">−${dels}</span>，${changeStateLabel}${note}${pending && hunks > 1 ? `<span class="hint">　可逐段取舍：去掉勾选的段不落盘</span>` : ""}${bar}${tree}${files}</div>`;
    if (c.state === "proposed" && t.status === "completed") {
      const stale = c.files.some((f) => f.stale);
      const blocked = stale ? " disabled title=\"有文件的原文自呈报以来已被改动，准奏会被拒；可驳回后重下诏令\"" : "";
      const hasRejected = c.files.some((f) => f.hunks.some((h) => h.censure && h.censure.verdict === "reject"));
      const uncheckBtn = hasRejected
        ? `<button class="small" data-uncheck-rejected="${t.id}" title="仅取消勾选御史建议驳回的段，仍须陛下确认后准奏">取消勾选御史建议驳回的段</button>`
        : "";
      body += `<div class="review-row">${stale ? `<span class="hint">有文件的原文已变，不能准奏</span>` : ""}<span style="flex:1"></span>
        ${uncheckBtn}
        <button class="small gold" data-apply="${t.id}" data-version="${c.version}"${blocked}>准奏落盘</button>
        <button class="small" data-apply="${t.id}" data-version="${c.version}" data-commit="1" title="落盘后只把这些文件记为一个 jj（或 git）提交"${blocked}>准奏并提交</button>
        <button class="small reject" data-discard="${t.id}">驳回改动</button></div>`;
    } else if (c.state === "applied") {
      body += `<div class="review-row"><span class="hint">改动已落盘；仅当文件未被后续修改时允许安全回滚</span><span style="flex:1"></span>
        <button class="small reject" data-revert="${t.id}" data-version="${c.version}" title="逐字节核验磁盘后安全回滚本诏令落盘的文件；若文件此后已被改动则拒绝且一处不改">安全回滚</button></div>`;
    }
  }
  if (t.revise_draft) {
    const r = t.revise_draft;
    const autoOpen = (t.changes && t.changes.state === "discarded")
      || r.rejected_hunks.length > 0
      || (t.censure && t.censure.verdict === "impeached")
      || (t.review && t.review.verdict === "rejected");
    const extraHint = r.rejected_hunks.length
      ? `将自动附带上轮被驳回/御史建议驳回的第 ${r.rejected_hunks.join("、")} 段意见与 diff；改动仍须暂存，逐段准奏才落盘。`
      : "将携带上轮改动 diff、都察院意见与批语下发新工部诏令；改动仍须暂存，逐段准奏才落盘。";
    body += `<details class="plan-exec write" id="revise-exec-${t.id}" ${autoOpen ? "open" : ""}>
      <summary>打回再改一轮（下发工部修订）</summary>
      <div class="plan-form">
        <div class="hint">${extraHint}</div>
        <div class="plan-row">
          <input type="text" id="revise-scope-${t.id}" data-keep value="${esc(r.scope.join(", "))}" placeholder="工部范围（相对路径，逗号分隔）">
          <label class="shrink"><input type="checkbox" id="revise-tests-${t.id}" ${r.run_tests ? "checked" : ""} data-keep> 附授 <code>run_tests</code></label>
        </div>
        <div class="plan-row">
          <input type="text" id="revise-note-${t.id}" data-keep placeholder="本次修订指示（可选，如改法、边界或需补的测试）">
          <button type="button" class="small gold shrink" data-revise="${t.id}">打回再改一轮</button>
        </div>
      </div>
    </details>`;
  }
  if (t.plan_draft) {
    const p = t.plan_draft;
    const title = p.is_plan_template ? "依条陈授写权（下发工部）" : "依此回奏授写权（下发工部）";
    const hint = p.fallback_scope
      ? "未能从回奏中识别出具体路径，暂沿用原范围；建议手动收窄范围后再批复。"
      : p.new_paths.length
        ? `拟新建文件（${p.new_paths.map(esc).join("、")}）尚不在盘上，已收拢到最近已存在父目录；改动仍须暂存，逐段准奏才落盘。`
        : "已按条陈自动收窄工部范围；改动仍须暂存，逐段准奏才落盘。";
    body += `<details class="plan-exec write" id="plan-exec-${t.id}" ${p.is_plan_template ? "open" : ""}>
      <summary>${title}</summary>
      <div class="plan-form">
        <div class="hint">${hint}</div>
        <div class="plan-row">
          <input type="text" id="plan-scope-${t.id}" data-keep value="${esc(p.scope.join(", "))}" placeholder="工部范围（相对路径，逗号分隔）">
          <label class="shrink"><input type="checkbox" id="plan-tests-${t.id}" checked data-keep> 附授 <code>run_tests</code></label>
        </div>
        <div class="plan-row">
          <input type="text" id="plan-extra-${t.id}" data-keep placeholder="补充指示（可选）">
          <button type="button" class="small gold shrink" data-from-plan="${t.id}">批复并下发工部</button>
        </div>
      </div>
    </details>`;
  }
  if (t.follow_up_draft) {
    const f = t.follow_up_draft;
    const deptOpts = (state.departments || []).map((d) =>
      `<option value="${esc(d.code)}" ${d.code === f.department ? "selected" : ""}>${esc(d.label)}</option>`
    ).join("");
    const hint = f.has_changes || f.has_censure
      ? "基于本件实录（自动附带前件摘要、改动清单与复核意见）发起只读续问；固定剥离写文件、跑测试与外藩权限。"
      : "基于本件实录（自动附带前件摘要）发起只读续问；固定剥离写文件、跑测试与外藩权限。";
    body += `<details class="plan-exec write" id="followup-exec-${t.id}">
      <summary>续问／追查（只读新诏令）</summary>
      <div class="plan-form">
        <div class="hint">${hint}</div>
        <div class="plan-row">
          <select id="followup-dept-${t.id}" data-keep class="shrink">${deptOpts}</select>
          <input type="text" id="followup-scope-${t.id}" data-keep value="${esc(f.scope.join(", "))}" placeholder="查阅范围（留空沿用前件，逗号分隔）">
        </div>
        <div class="plan-row">
          <input type="text" id="followup-question-${t.id}" data-keep placeholder="输入追问或复核问题（必填）">
          <button type="button" class="small gold shrink" data-followup="${t.id}">发起只读续问</button>
        </div>
      </div>
    </details>`;
  }
  if (t.resume_failed_draft) {
    const r = t.resume_failed_draft;
    const why = r.cancelled
      ? "前次诏令已撤销；续办将沿用原部门与玉玺授权，并附上最近工具足迹。"
      : "前次诏令执行失败；续办将沿用原部门与玉玺授权，并附上失败原因与最近工具足迹。";
    const caps = (r.capabilities && r.capabilities.length) ? r.capabilities.join("、") : "无工具";
    body += `<details class="plan-exec write" id="resume-exec-${t.id}">
      <summary>一键续办中断诏令（沿用${esc(r.department_label)}原玉玺）</summary>
      <div class="plan-form">
        <div class="hint">${why} 授权工具：${esc(caps)}。</div>
        <div class="plan-row">
          <input type="text" id="resume-scope-${t.id}" data-keep value="${esc(r.scope.join(", "))}" placeholder="授权范围（留空沿用前件，逗号分隔）">
        </div>
        <div class="plan-row">
          <input type="text" id="resume-note-${t.id}" data-keep placeholder="续办补充指示（可空，例如：先跑单测再改）">
          <button type="button" class="small gold shrink" data-resume-failed="${t.id}">下发续办诏令</button>
        </div>
      </div>
    </details>`;
  }
  const hub = [
    t.replied ? `<a class="hint" href="${esc(t.replied)}" target="_blank" rel="noopener">已回报 GitHub</a>` : "",
    t.pull_request ? `<a class="hint" href="${esc(t.pull_request)}" target="_blank" rel="noopener">草稿 PR</a>` : "",
    t.github_reply && state.github ? `<button class="small" data-gh-reply="${t.id}" title="回奏写回来处的评论">回报 GitHub</button>` : "",
    t.github_pr && state.github ? `<button class="small" data-gh-pr="${t.id}" title="准奏落盘的改动在远端开为草稿 PR">开草稿 PR</button>` : "",
  ].filter(Boolean).join(" ");
  if (hub) body += `<div class="review-row"><span style="flex:1"></span>${hub}</div>`;
  if (t.needs_approval) {
    const d = t.draft;
    const route = t.preview.route ? t.preview.route.map(esc).join(" ▸ ") : esc(t.preview.error);
    const opinion = d
      ? `拟派 <b>${esc(d.name)}</b>${d.model ? `（${esc(d.model)}）` : ""}：${esc(d.note)}`
      : "尚未票拟；未票拟即批红为中旨，按旧例派工。";
    const options = t.candidates.map((c) =>
      `<option value="${c.id}" ${d && d.worker === c.id ? "selected" : ""}>${esc(c.name)}（${esc(c.office)}）</option>`).join("");
    body += `<div class="draft"><b>内阁票拟</b>　${opinion}<br>${route}</div>
      <div class="review-row">
        <button class="small" data-draft="${t.id}">${d ? "重新票拟" : "内阁票拟"}</button>
        <span style="flex:1"></span>
        <select id="redraft-${t.id}" data-keep class="shrink">${options}</select>
        <button class="small" data-redraft="${t.id}">御笔改票</button></div>`;
  }
  return `<article class="task ${esc(t.status)}">
    <div class="task-head"><span class="task-id">#${t.id}</span>${t.urgent ? '<span class="badge urgent">八百里加急</span>' : ""}${t.courier ? `<span class="badge courier" title="兵部驿站投递的外部事件">驿传 · ${esc(t.courier)}</span>` : ""}${t.template ? `<span class="badge template" title="翰林院模板；都察院复核时逐条核验">模板 · ${esc(t.template.name)}</span>` : ""}<span>${esc(t.department)}</span>
      ${t.needs_approval ? '<span class="badge awaiting">待批红</span>' : `<span class="badge ${esc(t.status)}">${STATUS_LABEL[t.status] || esc(t.status)}</span>`}${t.blocked_by ? `<span class="badge failed" title="上游须完成且改动须已准奏；失败、撤销或驳回会保持受阻，可撤销受阻子诏令让尚书汇总">受 #${t.blocked_by} 所阻</span>` : ""}${review}${t.missing_sections?.length ? `<span class="badge failed" title="礼部回奏体例：结论、依据、未办之事；发回重写后仍缺，照收">体例不合 · 缺${esc(t.missing_sections.join("、"))}</span>` : ""}${seal}${t.parent ? `<span class="badge seal">分办自 #${t.parent}</span>` : ""}</div>
    <div class="task-text">${esc(t.text)}</div>${t.template ? `<ol class="criteria" title="验收标准">${t.template.criteria.map((c) => `<li>${esc(c)}</li>`).join("")}</ol>` : ""}
    <div class="meta">${meta}</div>${body}${actions}</article>`;
}

export function buildScheduleNodeElement(doc, number, staff) {
  const fs = doc.createElement("fieldset");
  fs.className = "schedule-node";
  const legend = doc.createElement("legend");
  legend.textContent = `节点 ${number}`;
  fs.appendChild(legend);

  const workerLabel = doc.createElement("label");
  workerLabel.textContent = "承办官员";
  const workerSelect = doc.createElement("select");
  workerSelect.name = "worker";
  workerSelect.required = true;
  for (const o of staff) {
    const opt = doc.createElement("option");
    opt.value = String(o.id);
    opt.textContent = `#${o.id} ${o.name} · ${o.office.label}`;
    workerSelect.appendChild(opt);
  }
  workerLabel.appendChild(workerSelect);
  fs.appendChild(workerLabel);

  const textLabel = doc.createElement("label");
  textLabel.textContent = "子诏令内容";
  const textArea = doc.createElement("textarea");
  textArea.name = "text";
  textArea.required = true;
  textArea.maxLength = 2000;
  textArea.placeholder = "明确本件任务与产出";
  textLabel.appendChild(textArea);
  fs.appendChild(textLabel);

  const grid = doc.createElement("div");
  grid.className = "schedule-grid";
  const specs = [
    ["依赖节点序号", "dependencies", "text", { placeholder: "如 1,2；空为无依赖", pattern: "[0-9 ,，]*" }],
    ["尝试次数上限", "attempts", "number", { min: "1", max: "4294967295", step: "1", placeholder: "不限" }],
    ["期限（本地时间）", "deadline", "datetime-local", { step: "1" }],
    ["度支（tokens）", "budget", "number", { min: "1", step: "1", placeholder: "沿用上级限额" }],
    ["约定产出", "artifact", "text", { placeholder: "如 docs/report.md" }],
    ["本件重试标识", "idempotency_key", "text", { placeholder: "可选；本批内唯一" }],
  ];
  for (const [labelText, name, type, attrs] of specs) {
    const lbl = doc.createElement("label");
    lbl.textContent = labelText;
    const inp = doc.createElement("input");
    inp.name = name;
    inp.type = type;
    for (const [k, v] of Object.entries(attrs)) inp[k] = v;
    lbl.appendChild(inp);
    grid.appendChild(lbl);
  }
  fs.appendChild(grid);

  const checkLabel = doc.createElement("label");
  checkLabel.className = "check";
  const check = doc.createElement("input");
  check.name = "approval_required";
  check.type = "checkbox";
  checkLabel.appendChild(check);
  checkLabel.appendChild(doc.createTextNode("内阁制下另行批红"));
  fs.appendChild(checkLabel);
  return fs;
}

export function parseSchedulePayload(nodeElements, parallelWrites) {
  const schedule = [...nodeElements].map((node) => {
    const field = (name) => node.querySelector(`[name="${name}"]`);
    const integer = (name) => {
      const value = field(name).value;
      if (!value) return null;
      const n = Number(value);
      if (!Number.isSafeInteger(n) || n < 1) throw new Error("次数与度支须为正整数");
      return n;
    };
    const dependencies = field("dependencies").value
      .split(/[,，]/)
      .map((v) => v.trim())
      .filter(Boolean)
      .map((v) => {
        if (!/^\d+$/.test(v) || !Number.isSafeInteger(Number(v))) {
          throw new Error("依赖须为节点序号，以逗号分隔");
        }
        return Number(v);
      });
    const deadline = field("deadline").value;
    return {
      worker: Number(field("worker").value),
      text: field("text").value.trim(),
      dependencies,
      attempts: integer("attempts"),
      deadline: deadline ? Math.floor(new Date(deadline).getTime() / 1000) : null,
      budget: integer("budget"),
      artifact: field("artifact").value.trim() || null,
      approval_required: !!field("approval_required").checked,
      idempotency_key: field("idempotency_key").value.trim() || null,
    };
  });
  return parallelWrites ? { schedule, parallel_writes: true } : { schedule };
}

export function createDeltaLoader({ doc, win, api, onLoaded }) {
  const deltaCache = {};
  return function deltaFor(id, version, side) {
    const bg = win.getComputedStyle(doc.body).backgroundColor.match(/\d+/g) || [255, 255, 255];
    const light = bg.slice(0, 3).reduce((a, b) => a + Number(b), 0) > 382;
    const host = doc.querySelector(".changes pre.diff");
    const ctx = doc.createElement("canvas").getContext("2d");
    ctx.font = `12.5px ${win.getComputedStyle(doc.documentElement).getPropertyValue("--mono")}`;
    const columns = host ? Math.floor((host.clientWidth - 24) / ctx.measureText("0").width / 10) * 10 : 0;
    const width = Math.max(40, columns || (side ? 160 : 120));
    const theme = doc.documentElement.dataset.theme || "tianqing";
    const deltaTheme = ["tianqing", "qinglv", "mo"].includes(theme) ? theme : "tianqing";
    const key = `${id}|${version}|${side}|${light}|${width}|${deltaTheme}`;
    if (!deltaCache[key]) {
      deltaCache[key] = { loading: true };
      api(`/tasks/${id}/changes/delta?side=${side ? 1 : 0}&light=${light ? 1 : 0}&width=${width}&theme=${encodeURIComponent(deltaTheme)}`)
        .then((r) => {
          const hunks = {};
          r.files.forEach((f) => f.hunks.forEach((h) => { hunks[h.number] = h; }));
          deltaCache[key] = r.version === version ? { hunks } : { error: "改动已变，请刷新" };
        })
        .catch((e) => { deltaCache[key] = { error: e.message }; })
        .finally(onLoaded);
    }
    return deltaCache[key];
  };
}
