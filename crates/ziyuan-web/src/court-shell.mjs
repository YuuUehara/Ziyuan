// Court shell renderer and edict list/detail controller (奉天门六殿总览渲染、诏令遴选与史官/实录加载).
// Shared between `/assets/court-shell.mjs` and `node --test`.

export function mountCourtShell({
  doc = globalThis.document,
  win = globalThis.window,
  $,
  esc,
  fmt,
  api,
  act,
  toast,
  preserve,
  getState,
  getHall,
  getShowAll,
  getPalaceLive,
  streams,
  activeTools,
  toolHistory,
  debating,
  diffPrefs,
  ensureCourtEdictsModule,
  ensureCourtHallsModule,
  loadTaskReferences,
  onRenderNeoView,
}) {
  let filter = "all";
  let selected = null;
  let deltaLoader = null;
  let courtEdictsMod = null;
  let courtHallsMod = null;

  function syncEdictsMod(m) {
    if (m) courtEdictsMod = m;
    return courtEdictsMod;
  }
  function syncHallsMod(m) {
    if (m) courtHallsMod = m;
    return courtHallsMod;
  }

  function deltaFor(id, version, side) {
    if (!deltaLoader && courtEdictsMod?.createDeltaLoader) {
      deltaLoader = courtEdictsMod.createDeltaLoader({
        doc,
        win,
        api,
        onLoaded: () => preserve(render),
      });
    }
    return deltaLoader ? deltaLoader(id, version, side) : { loading: true };
  }

  function needsEmperor(t) {
    const state = getState();
    return courtEdictsMod
      ? courtEdictsMod.needsEmperor(t, state)
      : !!(
          t.needs_approval ||
          (t.status === "completed" && !t.review && !state?.retreat) ||
          (t.changes && t.changes.state === "proposed" && t.status === "completed")
        );
  }

  function statusLabel(s) {
    return courtEdictsMod ? courtEdictsMod.statusLabel(s) : String(s ?? "");
  }

  function renderOfficeConfig(s) {
    if (courtHallsMod) courtHallsMod.renderOfficeConfigPanel(doc, $, s, fmt);
    else {
      ensureCourtHallsModule()
        .then((m) => syncHallsMod(m)?.renderOfficeConfigPanel(doc, $, s, fmt))
        .catch(() => {});
    }
  }

  function renderTemplates(s) {
    courtHallsMod?.renderTemplatesSelect(doc, $("edict-template"), s.templates);
  }

  function chosenTemplate() {
    const s = getState();
    return s?.templates?.find((t) => t.name === $("edict-template")?.value);
  }

  function showCriteria() {
    const t = chosenTemplate();
    courtHallsMod?.renderTemplateCriteria(doc, $("template-criteria"), t);
    if ($("template-remove")) $("template-remove").hidden = !t || t.builtin;
  }

  function renderEdicts(tasks) {
    const state = getState();
    if (!courtEdictsMod) {
      ensureCourtEdictsModule()
        .then((m) => {
          syncEdictsMod(m);
          if (getState()) preserve(render);
        })
        .catch(() => {});
      return;
    }
    const { EDICT_FILTERS, taskRow, taskHtml } = courtEdictsMod;
    const counts = Object.fromEntries(
      EDICT_FILTERS.map(([code, , test]) => [code, tasks.filter((t) => test(t, state)).length]),
    );
    $("filters").innerHTML = EDICT_FILTERS.map(
      ([code, label]) =>
        `<button class="small${code === filter ? " current" : ""}" data-filter="${code}" data-view>${label} <span>${counts[code]}</span></button>`,
    ).join("");
    const shown = tasks.filter((t) => EDICT_FILTERS.find(([code]) => code === filter)[2](t, state));
    if (selected !== "new" && !tasks.some((t) => String(t.id) === String(selected))) {
      const next = tasks.find(needsEmperor) || tasks[0];
      selected = next ? next.id : state.viewer ? null : "new";
    }
    $("tasks").innerHTML = shown.length
      ? shown.map((t) => taskRow(t, { selected, state })).join("")
      : `<li class="empty">${tasks.length ? "此类无诏令" : "尚无诏令"}</li>`;
    $("edict-sheet").hidden = selected !== "new";
    $("edict-close").hidden = !tasks.length;
    const t = tasks.find((x) => String(x.id) === String(selected));
    const previousReferences = $("task-reference-snapshot");
    $("task-detail").innerHTML = t
      ? taskHtml(t, { state, streams, activeTools, toolHistory, debating, diffPrefs, deltaFor })
      : selected === "new"
        ? ""
        : `<div class="empty">尚无诏令。</div>`;
    if (t) {
      if (previousReferences?.dataset.task === String(t.id)) {
        $("task-detail").append(previousReferences);
      } else {
        $("task-detail").insertAdjacentHTML(
          "beforeend",
          `<div class="reference-snapshot" id="task-reference-snapshot" data-task="${esc(t.id)}"></div>`,
        );
      }
      loadTaskReferences(t.id);
    }
    $("hall-badge-fengtian").hidden = !counts.attention;
    $("hall-badge-fengtian").textContent = counts.attention;
  }

  function render() {
    const s = getState();
    if (!s) return;
    doc.body.classList.toggle("viewer", !!s.viewer);
    renderTemplates(s);
    $("mode-label").textContent = s.mode.label + (s.retreat ? " · 西苑修道中" : "");
    $("retreat-btn").textContent = s.retreat ? "回朝亲政" : "移居西苑修道（怠政）";
    const open = s.open_total;
    $("task-count").textContent = s.task_total;
    $("open-count").textContent = open;
    $("usage-total").textContent = fmt(s.usage.input + s.usage.output);
    const cacheHit =
      s.usage.cache_read && s.usage.input
        ? ` · 缓存命中 ${Math.round((Math.min(s.usage.cache_read, s.usage.input) / s.usage.input) * 100)}%`
        : "";
    $("cost-total").textContent = (s.cost ? `（${s.cost}）` : "") + cacheHit;
    $("treasury-stat").hidden = !s.treasury;
    if (s.treasury) {
      $("treasury-left").textContent = `${fmt(s.treasury.remaining)} / ${fmt(s.treasury.limit)}`;
      $("treasury-stat").classList.toggle("exhausted", s.treasury.remaining === 0);
    }
    $("run-state").textContent = s.watching ? "常朝中" : s.running ? "执行中" : "待命";
    $("run-state").classList.toggle("live", s.running);
    $("run-btn").disabled = s.running || open === 0;
    $("watch-btn").hidden = s.running;
    $("stop-btn").hidden = !s.running;
    $("stop-btn").textContent = s.watching ? "散朝" : "中止执行";
    $("github-row").hidden = !s.github;
    $("github-state").textContent = s.github
      ? `已通 ${s.github}：收带标签的 issue/PR 入队；办完可在诏令上回报评论、开草稿 PR。`
      : "未接入：启动前请配置环境变量 ZIYUAN_GITHUB_REPO（owner/repo）与 ZIYUAN_GITHUB_TOKEN。";

    if (courtHallsMod) {
      const deptItems = s.departments.map((d) => ({ value: d.code, label: d.label }));
      courtHallsMod.renderSelectOptions(doc, $("edict-dept"), deptItems, "works");
      courtHallsMod.renderSelectOptions(doc, $("recruit-dept"), deptItems);
      courtHallsMod.renderSelectOptions(
        doc,
        $("recommend-office"),
        s.offices.map((o) => ({ value: o.code, label: `${o.label}（${o.rank}）` })),
      );
      courtHallsMod.renderSelectOptions(
        doc,
        $("config-office"),
        s.offices.map((o) => ({
          value: o.code,
          label: `${o.label}${o.model || o.ceiling ? " ✦" : ""}`,
        })),
      );
      if (s.mode.code !== "chancellor") $("abolish-choice").hidden = true;
      courtHallsMod.renderModesButtons(doc, $("modes"), s.modes, s.mode.code);
      courtHallsMod.renderRoutesPanel(doc, $("routes"), s.departments);
      $("hall-badge-huagai").hidden = !s.vacancies.length;
      $("hall-badge-huagai").textContent = s.vacancies.length;
      courtHallsMod.renderVacanciesPanel(doc, $("vacancies"), s.vacancies, !!s.viewer);
    }

    const tasks = [...s.tasks].reverse();
    const hidden = s.task_total - tasks.length;
    const showAll = getShowAll();
    $("task-summary").innerHTML = !tasks.length
      ? ""
      : hidden > 0
        ? `共 ${s.task_total} 件，列出待理会的与最近的 ${tasks.length} 件，最新在前 <button class="small" id="all-tasks" data-view>全部列出</button>`
        : `共 ${s.task_total} 件，最新在前${showAll ? ` <button class="small" id="recent-tasks" data-view>只列最近</button>` : ""}`;
    renderEdicts(tasks);

    if (courtHallsMod) {
      courtHallsMod.renderOfficialsTable(doc, $("officials"), s, fmt);
      courtHallsMod.renderPalacePanel(doc, $("palace"), s.palace, getPalaceLive());
    }

    const neoAttn = tasks.filter(needsEmperor).length;
    for (const bid of ["hall-badge-neo", "neo-header-badge"]) {
      const b = $(bid);
      if (b) {
        b.hidden = !neoAttn;
        b.textContent = neoAttn;
      }
    }
    if (getHall() === "neo") onRenderNeoView?.();
  }

  function select(id) {
    selected = id;
    preserve(render);
  }

  async function loadHistory() {
    const params = new URLSearchParams();
    for (const key of ["task", "official", "kind", "since", "until"]) {
      const value = $("hf-" + key).value.trim();
      if (value) params.set(key, value);
    }
    const { entries, truncated } = await api("/history" + (params.size ? "?" + params : ""));
    $("hf-count").textContent = truncated
      ? `最近 ${entries.length} 条；更早的请缩小筛选`
      : params.size
        ? `共 ${entries.length} 条`
        : "";
    const mod = syncHallsMod(await ensureCourtHallsModule());
    mod?.renderHistoryEntries(doc, $("history-list"), entries);
  }

  async function loadRecords() {
    const q = $("records-q").value.trim();
    const r = await act(api("/records" + (q ? "?q=" + encodeURIComponent(q) : "")));
    if (!r) return;
    $("records-count").textContent = q ? `${r.records.length} / ${r.total} 件` : `共 ${r.total} 件`;
    const mod = syncHallsMod(await ensureCourtHallsModule());
    mod?.renderRecordsEntries(doc, $("records-list"), r.records, q);
  }

  async function downloadDuzhiExport(format, bom) {
    const mod = syncHallsMod(await ensureCourtHallsModule());
    await mod?.downloadDuzhiReport({ doc, fetchFn: win.fetch.bind(win), toast, format, bom });
  }

  $("tasks")?.addEventListener("click", (event) => {
    const row = event.target.closest("[data-select]");
    if (row) select(row.dataset.select);
  });
  $("tasks")?.addEventListener("keydown", (event) => {
    const row = event.target.closest("[data-select]");
    if (!row) return;
    const sibling =
      event.key === "ArrowDown"
        ? row.nextElementSibling
        : event.key === "ArrowUp"
          ? row.previousElementSibling
          : null;
    if (event.key === "Enter") select(row.dataset.select);
    else if (sibling && sibling.dataset.select) {
      event.preventDefault();
      select(sibling.dataset.select);
      $("tasks")?.querySelector(`[data-select="${sibling.dataset.select}"]`)?.focus();
    }
  });
  $("filters")?.addEventListener("click", (event) => {
    const b = event.target.closest("[data-filter]");
    if (b) {
      filter = b.dataset.filter;
      preserve(render);
    }
  });
  $("edict-new")?.addEventListener("click", () => {
    select("new");
    $("edict-text")?.focus();
  });
  $("edict-close")?.addEventListener("click", () => {
    selected = null;
    preserve(render);
  });

  return {
    syncEdictsMod,
    syncHallsMod,
    render,
    renderOfficeConfig,
    chosenTemplate,
    showCriteria,
    loadHistory,
    loadRecords,
    downloadDuzhiExport,
    statusLabel,
    select,
    getSelected: () => selected,
    setSelected: (id) => {
      selected = id;
    },
  };
}
