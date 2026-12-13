// Court Actions controller module (奉天殿/华盖殿/文华殿/武英殿/起居注全部交互表单与按钮委派).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/court-actions.mjs` and `node --test`.

export function parseCsvList(raw, sep = /[,，]/) {
  return String(raw || "")
    .split(sep)
    .map((p) => p.trim())
    .filter(Boolean);
}

export function parseDependencyIds(raw) {
  const s = String(raw || "").trim();
  if (!s) return [];
  return s
    .split(/[,，]/)
    .map((v) => v.trim().replace(/^#/, ""))
    .filter(Boolean)
    .map(Number);
}

export function isValidDependencyList(deps) {
  return Array.isArray(deps) && !deps.some((n) => !Number.isSafeInteger(n) || n < 1);
}

export function mountCourtActions({
  doc,
  win,
  $,
  tools,
  api,
  act,
  toast,
  chronicle,
  preserve,
  render,
  refresh,
  loadHistory,
  loadRecords,
  renderOfficeConfig,
  chosenTemplate,
  showCriteria,
  downloadDuzhiExport,
  ensureCourtEdictsModule,
  ensureCourtHallsModule,
  getState,
  getSelected,
  setSelected,
  setShowAll,
  setPalaceLive,
  debating,
  diffPrefs,
}) {
  let schedulingTask = null;

  async function appendScheduleNode() {
    const mod = await ensureCourtEdictsModule();
    const nodes = $("schedule-nodes");
    const number = nodes.children.length + 1;
    if (number > 8) return;
    const state = getState();
    const task = state.tasks.find((t) => t.id === schedulingTask);
    const staff = state.officials.filter(
      (o) => o.office && o.speciality.label === task.department && !o.office.code.startsWith("minister:"),
    );
    nodes.appendChild(mod.buildScheduleNodeElement(doc, number, staff));
  }

  function renderPreReport(container, text) {
    if (!container) return;
    container.replaceChildren();
    const pre = doc.createElement("pre");
    pre.className = "kaocheng";
    pre.textContent = String(text || "");
    container.appendChild(pre);
  }

  $("edict-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    const run = event.submitter && event.submitter.dataset.run === "1";
    const selectedTools = tools.filter((t) => $("tool-" + t)?.checked);
    const body = {
      department: $("edict-dept").value,
      text: $("edict-text").value.trim(),
      scope: parseCsvList($("edict-scope").value),
      tools: selectedTools,
      mcp: parseCsvList($("edict-mcp").value),
      template: $("edict-template").value,
    };
    const result = await act(api("/edicts", body));
    if (!result) return;
    setSelected(result.id);
    $("edict-text").value = "";
    $("edict-template").value = "";
    showCriteria();
    const state = getState();
    toast(`诏令 #${result.id} 已颁布${state.mode.code === "cabinet" && !run ? "，待批红" : ""}`);
    if (run && state.mode.code === "cabinet") {
      await act(api(`/tasks/${result.id}/draft`, {}));
      await act(api(`/tasks/${result.id}/approve`, {}));
    }
    if (run && !getState().running) await act(api("/run", {}));
  });

  $("edict-template")?.addEventListener("change", () => {
    const t = chosenTemplate();
    showCriteria();
    if (!t) return;
    $("edict-text").value = t.text;
    $("edict-dept").value = t.department;
    $("edict-scope").value = t.scope.filter((p) => p !== ".").join(", ");
    tools.forEach((tool) => {
      const cb = $("tool-" + tool);
      if (cb) cb.checked = t.tools.includes(tool);
    });
    $("template-name").value = t.name;
    $("template-criteria-input").value = t.criteria.join("\n");
  });

  $("template-save")?.addEventListener("click", async () => {
    const name = $("template-name").value.trim();
    const body = {
      name,
      department: $("edict-dept").value,
      text: $("edict-text").value.trim(),
      scope: parseCsvList($("edict-scope").value),
      tools: tools.filter((t) => $("tool-" + t)?.checked),
      criteria: $("template-criteria-input").value.split("\n").map((c) => c.trim()).filter(Boolean),
    };
    if (await act(api("/templates", body), `翰林院已存模板「${name}」`)) {
      $("edict-template").value = name;
      showCriteria();
    }
  });

  $("template-remove")?.addEventListener("click", async () => {
    const name = $("edict-template").value;
    if (!win.confirm(`撤去模板「${name}」？`)) return;
    if (await act(api("/templates/remove", { name }), `已撤去模板「${name}」`)) {
      $("edict-template").value = "";
      showCriteria();
    }
  });

  $("run-btn")?.addEventListener("click", () => act(api("/run", {}), "开始执行"));
  $("stop-btn")?.addEventListener("click", () =>
    act(api("/run/stop", {}), getState()?.watching ? "已散朝" : "已下令中止"),
  );
  $("watch-btn")?.addEventListener("click", () =>
    act(api("/run", { watch: true }), "开常朝：随到随办，办完自动复核"),
  );

  $("records-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    loadRecords();
  });
  $("changelog-btn")?.addEventListener("click", () =>
    act(api("/changelog", {
      version: $("changelog-version").value,
      since: $("changelog-since").value,
    })).then((r) => r && toast(`礼部诏令 #${r.id} 已入队：${r.range}，${r.commits} 个提交`)),
  );
  $("github-pull")?.addEventListener("click", () =>
    act(api("/github/pull", { label: $("github-label").value })).then(
      (r) =>
        r &&
        toast(
          `驿站收来件 ${r.issues} 件，入队 ${r.queued.length} 件${r.queued.length ? "：" + r.queued.map((q) => "#" + q.id).join("、") : ""}`,
        ),
    ),
  );
  $("recruit-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    const result = await act(
      api("/officials", {
        name: $("recruit-name").value.trim() || null,
        department: $("recruit-dept").value,
      }),
    );
    if (result) {
      $("recruit-name").value = "";
      toast(`已招募官员 #${result.id} ${result.name}`);
    }
  });

  $("recommend-btn")?.addEventListener("click", async () => {
    try {
      const office = $("recommend-office").value;
      const [mod, ranked] = await Promise.all([
        ensureCourtHallsModule(),
        api("/recommend?office=" + encodeURIComponent(office)),
      ]);
      mod.renderRecommendList(doc, $("recommend-result"), ranked);
    } catch (e) {
      toast(e.message, true);
    }
  });

  async function nominate(lots) {
    const office = $("recommend-office").value;
    const btn = $(lots ? "lots-btn" : "nominate-btn");
    btn.disabled = true;
    $("recommend-result").textContent = "九卿会推中…";
    try {
      const [mod, r] = await Promise.all([
        ensureCourtHallsModule(),
        api("/nominate", { office, lots }),
      ]);
      mod.renderNominateResult(doc, $("recommend-result"), r);
      if (r.note) chronicle(r.note);
      await refresh();
    } catch (e) {
      $("recommend-result").replaceChildren();
      toast(e.message, true);
    } finally {
      btn.disabled = false;
    }
  }
  $("nominate-btn")?.addEventListener("click", () => nominate(false));
  $("lots-btn")?.addEventListener("click", () => nominate(true));

  $("kaocheng-btn")?.addEventListener("click", async () => {
    try {
      const { report } = await api("/kaocheng");
      renderPreReport($("recommend-result"), report);
    } catch (e) {
      toast(e.message, true);
    }
  });
  $("duzhi-btn")?.addEventListener("click", async () => {
    try {
      const { report } = await api("/duzhi");
      renderPreReport($("recommend-result"), report);
    } catch (e) {
      toast(e.message, true);
    }
  });
  $("duzhi-export-csv")?.addEventListener("click", () => downloadDuzhiExport("csv", true));
  $("duzhi-export-json")?.addEventListener("click", () => downloadDuzhiExport("json", false));

  const setBudget = (body, done) => act(api("/budget", body), done);
  const amount = (id) => Number($(id)?.value) || 0;
  const configOffice = () => $("config-office").value;
  $("office-budget-set")?.addEventListener("click", () =>
    setBudget({ scope: "office", office: configOffice(), tokens: amount("office-budget") }, "已设每件度支"),
  );
  $("office-budget-clear")?.addEventListener("click", () =>
    setBudget({ scope: "office", office: configOffice(), tokens: null }, "已取消每件度支"),
  );
  $("court-budget-set")?.addEventListener("click", () =>
    setBudget({ scope: "court", tokens: amount("court-budget") }, "已设朝廷度支"),
  );
  $("court-budget-clear")?.addEventListener("click", () =>
    setBudget({ scope: "court", tokens: null }, "已取消朝廷度支"),
  );
  $("config-office")?.addEventListener("change", () => renderOfficeConfig(getState()));
  $("model-set")?.addEventListener("click", () =>
    act(api("/offices/model", { office: configOffice(), model: $("config-model").value.trim() }), "已指定模型"),
  );
  $("model-dept-set")?.addEventListener("click", () => {
    const dept = $("model-dept-set").dataset.dept;
    if (!dept) return;
    const val = $("config-model").value.trim();
    act(api("/offices/model", { department: dept, model: val || null }), val ? "已为全部分派模型" : "已恢复全部默认模型");
  });
  $("model-clear")?.addEventListener("click", () =>
    act(api("/offices/model", { office: configOffice(), model: null }), "已恢复默认模型"),
  );
  $("ceiling-set")?.addEventListener("click", () =>
    act(
      api("/offices/ceiling", {
        office: configOffice(),
        scope: parseCsvList($("ceiling-scope").value),
        tools: tools.filter((t) => $("ceiling-" + t)?.checked),
        mcp: parseCsvList($("ceiling-mcp").value),
      }),
      "已设玉玺上限",
    ),
  );
  $("ceiling-clear")?.addEventListener("click", () =>
    act(api("/offices/ceiling", { office: configOffice(), clear: true }), "已取消玉玺上限"),
  );

  $("palace-btn")?.addEventListener("click", () => {
    const question = $("palace-question").value.trim();
    if (!question) return toast("请先出策问", true);
    setPalaceLive([]);
    preserve(render);
    api("/palace", { question })
      .then((r) => toast(r.stopped ? `殿试中止：${r.stopped}` : "殿试毕，请钦点状元", !!r.stopped))
      .catch((e) => toast(e.message, true))
      .finally(() => {
        setPalaceLive(null);
        refresh();
      });
  });

  $("history-filter")?.addEventListener("submit", (event) => {
    event.preventDefault();
    loadHistory().catch((e) => toast(e.message, true));
  });
  $("hf-clear")?.addEventListener("click", () => {
    for (const key of ["task", "official", "kind", "since", "until"]) $("hf-" + key).value = "";
    loadHistory().catch((e) => toast(e.message, true));
  });

  $("schedule-add")?.addEventListener("click", () => {
    appendScheduleNode().catch((e) => toast(e.message, true));
  });
  $("schedule-remove")?.addEventListener("click", () => {
    if ($("schedule-nodes").children.length > 2) $("schedule-nodes").lastElementChild.remove();
  });
  $("schedule-close")?.addEventListener("click", () => $("schedule-dialog").close());
  $("schedule-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    $("schedule-error").textContent = "";
    $("schedule-submit").disabled = true;
    try {
      const mod = await ensureCourtEdictsModule();
      const payload = mod.parseSchedulePayload(
        $("schedule-nodes").children,
        $("schedule-parallel-writes").checked,
      );
      const result = await api(`/tasks/${schedulingTask}/split`, payload);
      $("schedule-dialog").close();
      toast(`已分办为 ${result.subtasks.map((id) => "#" + id).join("、")}`);
      await refresh();
    } catch (e) {
      $("schedule-error").textContent = e.message;
      $("schedule-error").scrollIntoView({ block: "nearest" });
    } finally {
      $("schedule-submit").disabled = false;
    }
  });

  doc.addEventListener("click", (event) => {
    const el = event.target?.closest?.("button");
    if (!el) return;
    const d = el.dataset || {};
    const state = getState();
    const reform = (mode, label) =>
      act(api("/reform", { mode }), `已改制为${label}`).then((r) => r && chronicle(r.note));

    if (d.mode === "direct" && state?.mode?.code === "chancellor") {
      $("abolish-choice").hidden = false;
    } else if (d.mode && d.mode !== state?.mode?.code) {
      const label = el.textContent;
      if (win.confirm(`改制为「${label}」？旧制度的中书省/内阁官职将自动撤销。`)) {
        reform(d.mode, label);
      }
    } else if (el.id === "reform-direct") {
      $("abolish-choice").hidden = true;
      reform("direct", "废相亲政");
    } else if (el.id === "abolish-btn") {
      $("abolish-choice").hidden = true;
      if (win.confirm("一键朱元璋：罢中书省，全部在任官员株连革职、永不叙用？")) {
        act(api("/abolish", {})).then((r) => r && chronicle(`${r.summary}\n${r.note}`));
      }
    } else if (el.id === "abolish-cancel") {
      $("abolish-choice").hidden = true;
    } else if (el.id === "retreat-btn") {
      const on = !state.retreat;
      if (!on || win.confirm("移居西苑修道？批红与评定将由司礼监代批，一一记入事件簿。")) {
        act(api("/retreat", { on }), on ? "陛下移居西苑修道" : "陛下回朝亲政").then((r) => r && chronicle(r.note));
      }
    } else if (el.id === "all-tasks" || el.id === "recent-tasks") {
      setShowAll(el.id === "all-tasks");
      refresh();
    } else if (el.id === "chronicle-close") {
      $("chronicle").hidden = true;
    } else if (d.draft) {
      el.disabled = true;
      el.textContent = "票拟中…";
      act(api(`/tasks/${d.draft}/draft`, {})).then((r) => r && toast(`诏令 #${d.draft} 票拟：拟派 ${r.name}`));
    } else if (d.redraft) {
      act(api(`/tasks/${d.redraft}/redraft`, { worker: Number($("redraft-" + d.redraft).value) }), "已御笔改票");
    } else if (d.schedule) {
      schedulingTask = Number(d.schedule);
      const parentTask = state.tasks.find((item) => item.id === schedulingTask);
      const parentWrites = !!(
        parentTask && (parentTask.seal.tools || []).some((cap) => cap === "write_file" || cap === "run_tests")
      );
      $("schedule-parallel-writes").checked = false;
      $("schedule-parallel-wrap").hidden = !(state.jj_workspace && parentWrites);
      $("schedule-title").textContent = `诏令 #${schedulingTask} · 御定排程`;
      $("schedule-nodes").replaceChildren();
      $("schedule-error").textContent = "";
      appendScheduleNode();
      appendScheduleNode();
      $("schedule-dialog").showModal();
    } else if (d.split) {
      el.disabled = true;
      el.textContent = "尚书拆分中…";
      act(api(`/tasks/${d.split}/split`, {})).then((r) => r && toast(`诏令 #${d.split} 已分办为 ${r.subtasks.length} 件`));
    } else if (d.dagAdd) {
      const pid = Number(d.dagAdd);
      const worker = Number($(`dag-add-worker-${pid}`).value);
      const text = $(`dag-add-text-${pid}`).value.trim();
      if (!text) return toast("子诏令内容不能为空", true);
      const dependencies = parseDependencyIds($(`dag-add-deps-${pid}`).value);
      if (!isValidDependencyList(dependencies)) return toast("前置依赖须为同批子诏令 ID，以逗号分隔", true);
      const artifact = $(`dag-add-artifact-${pid}`).value.trim() || null;
      act(api(`/tasks/${pid}/dag/add`, { worker, text, dependencies, artifact })).then(
        (r) => r && toast(`已向诏令 #${pid} 追加子诏令 #${r.subtask}`),
      );
    } else if (d.dagDeps) {
      const sid = Number(d.dagDeps);
      const input = win.prompt(
        `调整子诏令 #${sid} 的前置依赖（同批子诏令 ID，逗号分隔；留空即清除依赖）：`,
        d.currentDeps || "",
      );
      if (input === null) return;
      const dependencies = parseDependencyIds(input);
      if (!isValidDependencyList(dependencies)) return toast("前置依赖须为同批子诏令 ID，以逗号分隔", true);
      act(api(`/tasks/${sid}/dag/deps`, { dependencies }), `已调整子诏令 #${sid} 的前置依赖`);
    } else if (d.debate) {
      const id = d.debate;
      debating[id] = [];
      preserve(render);
      api(`/tasks/${id}/debate`, { rounds: 2 })
        .then((r) => toast(r.stopped ? `廷议中止：${r.stopped}` : `诏令 #${id} 廷议毕，纪要已记入事件簿`, !!r.stopped))
        .catch((e) => toast(e.message, true))
        .finally(() => {
          delete debating[id];
          refresh();
        });
    } else if (d.recheck) {
      el.disabled = true;
      el.textContent = "刑部复勘中…";
      act(api(`/tasks/${d.recheck}/recheck`, {})).then(
        (r) =>
          r &&
          toast(
            `诏令 #${d.recheck} 复勘毕：误报 ${r.results.filter((x) => !x.upheld).length} 处，维持 ${r.results.filter((x) => x.upheld).length} 处`,
          ),
      );
    } else if (d.acquit) {
      act(api(`/tasks/${d.acquit}/acquit`, { index: Number(d.index) })).then((r) => r && toast(r.note));
    } else if (d.censor) {
      el.disabled = true;
      el.textContent = "御史复核中…";
      act(api(`/tasks/${d.censor}/censor`, {})).then((r) => r && toast(`诏令 #${d.censor} 都察院${r.label}`));
    } else if (d.diffLayout || d.diffEngine) {
      if (d.diffLayout) diffPrefs.layout = d.diffLayout;
      if (d.diffEngine) diffPrefs.engine = d.diffEngine;
      try { win.localStorage?.setItem("ziyuan-diff", JSON.stringify(diffPrefs)); } catch {}
      preserve(render);
    } else if (d.diffJump) {
      const target = $(d.diffJump);
      if (target) {
        target.open = true;
        target.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    } else if (d.uncheckRejected) {
      const boxes = [...doc.querySelectorAll(`.hunk-${d.uncheckRejected}`)];
      let count = 0;
      boxes.forEach((b) => {
        if (b.dataset.censure === "reject" && b.checked) {
          b.checked = false;
          count += 1;
        }
      });
      toast(count ? `已取消勾选 ${count} 段御史建议驳回的改动（尚未落盘）` : "御史建议驳回的段已全部取消勾选");
    } else if (d.revise) {
      const id = d.revise;
      const scope = parseCsvList(($("revise-scope-" + id) || {}).value, /[\n,，、]+/);
      const run_tests = !!($("revise-tests-" + id) || {}).checked;
      const note = (($("revise-note-" + id) || {}).value || "").trim();
      el.disabled = true;
      act(api(`/tasks/${id}/revise`, { scope, run_tests, note })).then((r) => {
        el.disabled = false;
        if (!r) return;
        setSelected(r.id);
        toast(`已打回诏令 #${id} 下发工部修订诏令 #${r.id}（范围：${r.scope.join("、")}）`);
        refresh();
      });
    } else if (d.fromPlan) {
      const id = d.fromPlan;
      const scope = parseCsvList(($("plan-scope-" + id) || {}).value, /[\n,，、]+/);
      const run_tests = !!($("plan-tests-" + id) || {}).checked;
      const extra = (($("plan-extra-" + id) || {}).value || "").trim();
      el.disabled = true;
      act(api(`/tasks/${id}/from-plan`, { scope, run_tests, extra })).then((r) => {
        el.disabled = false;
        if (!r) return;
        setSelected(r.id);
        toast(`已依条陈 #${id} 下发工部诏令 #${r.id}（范围：${r.scope.join("、")}）`);
        refresh();
      });
    } else if (d.followup) {
      const id = d.followup;
      const question = (($("followup-question-" + id) || {}).value || "").trim();
      if (!question) {
        toast("请先填写续问或追查内容", true);
        return;
      }
      const department = ($("followup-dept-" + id) || {}).value || "";
      const scope = parseCsvList(($("followup-scope-" + id) || {}).value, /[\n,，、]+/);
      el.disabled = true;
      const payload = { question, scope };
      if (department) payload.department = department;
      act(api(`/tasks/${id}/follow-up`, payload)).then((r) => {
        el.disabled = false;
        if (!r) return;
        setSelected(r.id);
        toast(`已基于诏令 #${id} 发起只读续问 #${r.id}`);
        refresh();
      });
    } else if (d.resumeFailed) {
      const id = d.resumeFailed;
      const note = (($("resume-note-" + id) || {}).value || "").trim();
      const scope = parseCsvList(($("resume-scope-" + id) || {}).value, /[\n,，、]+/);
      el.disabled = true;
      act(api(`/tasks/${id}/resume-failed`, { scope, note })).then((r) => {
        el.disabled = false;
        if (!r) return;
        setSelected(r.id);
        toast(`已续办中断诏令 #${id}，下发新诏令 #${r.id}`);
        refresh();
      });
    } else if (d.apply) {
      const skip = [...doc.querySelectorAll(`.hunk-${d.apply}`)]
        .filter((b) => !b.checked)
        .map((b) => Number(b.dataset.n));
      const what = skip.length ? `（驳回第 ${skip.join("、")} 段，其余落盘）` : "";
      const commit = d.commit === "1";
      if (win.confirm(`把诏令 #${d.apply} 的改动写入项目${what}${commit ? "，并记为一个提交" : ""}？`)) {
        act(api(`/tasks/${d.apply}/changes/apply`, { skip, commit, version: d.version })).then((r) => {
          if (!r) return;
          if (r.commit_error) toast(`已准奏落盘${what}，但未能提交：${r.commit_error}`, true);
          else toast(`已准奏，改动已落盘${what}` + (r.commit ? `，记为 ${r.vcs} 提交 ${r.commit}` : ""));
        });
      }
    } else if (d.discard) {
      act(api(`/tasks/${d.discard}/changes/discard`, {}), "已驳回改动");
    } else if (d.revert) {
      const id = d.revert;
      const version = d.version;
      el.disabled = true;
      act(api(`/tasks/${id}/changes/revert`)).then((j) => {
        el.disabled = false;
        if (!j) return;
        if (!j.safe) {
          const bad = j.files.filter((f) => f.status === "diverged").map((f) => f.path).join("、");
          toast(`拒绝回滚：以下文件在落盘后已被修改：${bad}`, true);
          return;
        }
        const ready = j.files.filter((f) => f.status === "ready");
        if (!ready.length) {
          toast(`诏令 #${id} 的改动均已与准奏前一致，无需回滚`);
          return;
        }
        const actLabel = { restore: "写回原文", delete_created: "删除新建", recreate_deleted: "恢复已删" };
        const lines = ready.map((f) => `- ${f.path}（${actLabel[f.action] || f.action}）`).join("\n");
        if (win.confirm(`确认安全回滚诏令 #${id} 的以下 ${ready.length} 个文件？\n${lines}`)) {
          act(api(`/tasks/${id}/changes/revert`, { version })).then((res) => {
            if (!res) return;
            toast(
              `已安全回滚诏令 #${id}：还原 ${res.reverted} 个文件` +
                (res.skipped ? `（跳过 ${res.skipped} 个已恢复文件）` : ""),
            );
          });
        }
      });
    } else if (d.approve) {
      act(api(`/tasks/${d.approve}/approve`, {}), `诏令 #${d.approve} 已批红`);
    } else if (d.exam) {
      el.disabled = true;
      el.textContent = "应试中…";
      act(api(`/officials/${d.exam}/exam`, {})).then(
        (r) => r && toast(`礼部判卷：${r.results.map((x) => `「${x.exam}」${x.score} 分`).join("，")}`),
      );
    } else if (d.crown) {
      act(api(`/officials/${d.crown}/crown`, {})).then((r) => r && chronicle(r.note));
    } else if (d.urgent) {
      act(api(`/tasks/${d.urgent}/urgent`, {}), `诏令 #${d.urgent} 八百里加急`);
    } else if (d.purge) {
      if (win.confirm(`革去官员 #${d.purge}？削去仕籍，永不叙用。`)) {
        act(api(`/officials/${d.purge}/purge`, {}), "已革职");
      }
    } else if (d.review) {
      const note = ($("note-" + d.review) || {}).value || "";
      act(api(`/tasks/${d.review}/review`, { verdict: d.verdict, note }), d.verdict === "accept" ? "已采纳" : "已驳回");
    } else if (d.cancel) {
      act(api(`/tasks/${d.cancel}/cancel`, {}), `诏令 #${d.cancel} 已撤销`);
    } else if (d.dismiss) {
      act(api(`/officials/${d.dismiss}/dismiss`, {}), "已罢免（身份与履历保留）");
    } else if (d.fillId) {
      if (win.confirm(`任命 #${d.fillId} ${d.fillName} 为${d.fillLabel}？`)) {
        act(api(`/officials/${d.fillId}/appoint`, { office: d.fillOffice }), "已任命").then(
          (r) => r && chronicle(r.note),
        );
      }
    } else if (d.appoint) {
      act(api(`/officials/${d.appoint}/appoint`, { office: $("appoint-" + d.appoint).value }), "已任命").then(
        (r) => r && chronicle(r.note),
      );
    } else if (d.cane) {
      if (win.confirm(`廷杖官员 #${d.cane}？降一级留用，收回写权。`)) {
        act(api(`/officials/${d.cane}/cane`, {})).then((r) => r && chronicle(r.note));
      }
    } else if (d.ghReply) {
      el.disabled = true;
      act(api(`/tasks/${d.ghReply}/github/reply`, {})).then((r) => r && toast(`已回报 GitHub #${r.number}`));
    } else if (d.ghPr) {
      el.disabled = true;
      act(api(`/tasks/${d.ghPr}/github/pr`, {})).then((r) => r && toast(`草稿 PR 已开：${r.url}`));
    } else if (d.rename) {
      const ask = (what, now) => {
        const v = win.prompt(`${what}（现为「${now}」）`, now);
        return v === null ? null : v.trim();
      };
      const name = ask("姓名", d.name);
      const courtesy = name === null ? null : ask("字", d.courtesy);
      const art = courtesy === null ? null : ask("号", d.art);
      if (art !== null) {
        const body = {};
        if (name && name !== d.name) body.name = name;
        if (courtesy && courtesy !== d.courtesy) body.courtesy = courtesy;
        if (art && art !== d.art) body.art = art;
        if (Object.keys(body).length) {
          act(api(`/officials/${d.rename}/rename`, body)).then((r) => r && chronicle(r.note));
        }
      }
    } else if (d.pardon) {
      act(api(`/officials/${d.pardon}/pardon`, {})).then((r) => r && chronicle(r.note));
    }
  });

  return { nominate };
}
