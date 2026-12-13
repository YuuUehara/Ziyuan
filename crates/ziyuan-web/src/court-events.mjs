// Live SSE events & tool execution trajectory pure DOM module (奉天门实时推送与工具执行轨迹).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/court-events.mjs` and `node --test`.

export function formatDurationMs(ms) {
  if (ms < 1000) return `${ms}ms`;
  if (ms < 60000) return `${(ms / 1000).toFixed(1)}s`;
  const mins = Math.floor(ms / 60000);
  const secs = ((ms % 60000) / 1000).toFixed(1);
  return `${mins}m${secs}s`;
}

export function renderToolHistoryList(doc, histEl, list) {
  if (!histEl) return;
  const sum = histEl.querySelector?.("summary");
  const ul = histEl.querySelector?.("ul");
  if (sum) sum.textContent = `工具执行轨迹（${list.length} 条记录）`;
  if (ul) {
    if (typeof ul.replaceChildren === "function") ul.replaceChildren();
    else ul.textContent = "";
    for (const tr of list) {
      const li = doc.createElement("li");
      const left = doc.createElement("span");
      left.className = tr.phase === "started" ? "" : tr.ok ? "ok" : "err";
      const mark = tr.phase === "started" ? "▸" : tr.ok ? "✓" : "✗";
      left.textContent = `[第 ${tr.step} 步] ${mark} ${tr.tool}${tr.summary ? " " + tr.summary : ""}`;
      const right = doc.createElement("span");
      right.textContent = tr.phase === "started" ? "运行中…" : formatDurationMs(tr.duration_ms || 0);
      li.appendChild(left);
      li.appendChild(right);
      ul.appendChild(li);
    }
  }
}

export function connectCourtEvents({
  doc,
  EventSourceCtor,
  $,
  streams,
  activeTools,
  toolHistory,
  debating,
  getPalaceLive,
  getSelected,
  refresh,
  preserve,
  render,
  toast,
}) {
  const source = new EventSourceCtor("api/events");
  let pending;
  const scheduleRefresh = () => {
    clearTimeout(pending);
    pending = setTimeout(refresh, 120);
  };
  source.addEventListener("changed", scheduleRefresh);
  source.addEventListener("run", scheduleRefresh);

  const appendLiveLine = (task, line) => {
    const prev = streams[task] || "";
    const sep = prev && !prev.endsWith("\n") ? "\n" : "";
    streams[task] = prev + sep + line + "\n";
  };

  source.addEventListener("text", (event) => {
    const { task, text } = JSON.parse(event.data);
    streams[task] = (streams[task] || "") + text;
    const el = $("stream-" + task);
    if (el) {
      el.textContent = streams[task];
      el.scrollTop = el.scrollHeight;
    } else if (String(task) === String(getSelected())) {
      scheduleRefresh();
    }
  });

  source.addEventListener("tool", (event) => {
    const d = JSON.parse(event.data);
    const task = d.task;
    const list = toolHistory[task] || (toolHistory[task] = []);
    if (d.phase === "started") {
      const label = d.summary ? `[第 ${d.step} 步] ${d.tool} ${d.summary}` : `[第 ${d.step} 步] ${d.tool}`;
      activeTools[task] = label;
      appendLiveLine(task, `[第 ${d.step} 步] ▸ ${d.tool}${d.summary ? " " + d.summary : ""}…`);
      list.push({ step: d.step, phase: "started", tool: d.tool, summary: d.summary || "", ok: null, duration_ms: null });
    } else if (d.phase === "finished") {
      delete activeTools[task];
      appendLiveLine(task, `[第 ${d.step} 步] ${d.ok ? "✓" : "✗"} ${d.tool} (${formatDurationMs(d.duration_ms || 0)})`);
      const existing = [...list]
        .reverse()
        .find((item) => item.step === d.step && item.tool === d.tool && item.phase === "started");
      if (existing) {
        existing.phase = "finished";
        existing.ok = !!d.ok;
        existing.duration_ms = d.duration_ms || 0;
      } else {
        list.push({ step: d.step, phase: "finished", tool: d.tool, summary: "", ok: !!d.ok, duration_ms: d.duration_ms || 0 });
      }
    }
    if (list.length > 200) list.splice(0, list.length - 200);
    renderToolHistoryList(doc, $("tool-history-" + task), list);
    const el = $("stream-" + task);
    const badge = $("tool-live-" + task);
    if (badge) {
      if (activeTools[task]) {
        badge.textContent = "当前工具：" + activeTools[task];
        badge.hidden = false;
      } else {
        badge.textContent = "";
        badge.hidden = true;
      }
    }
    if (el) {
      el.textContent = streams[task] || "";
      el.scrollTop = el.scrollHeight;
    } else if (String(task) === String(getSelected())) {
      scheduleRefresh();
    }
  });

  source.addEventListener("finished", (event) => {
    const { task } = JSON.parse(event.data);
    delete streams[task];
    delete activeTools[task];
    scheduleRefresh();
  });

  source.addEventListener("speech", (event) => {
    const sp = JSON.parse(event.data);
    if (!debating[sp.task]) return;
    debating[sp.task].push(sp);
    preserve(render);
  });

  source.addEventListener("palace", (event) => {
    const palaceLive = getPalaceLive();
    if (!palaceLive) return;
    palaceLive.push(JSON.parse(event.data));
    preserve(render);
  });

  source.addEventListener("run_error", (event) => toast(JSON.parse(event.data).error, true));
  source.addEventListener("notice", (event) => toast(JSON.parse(event.data).text));
  return source;
}
