// 武英殿 · 作品关注面板模块（syosetu / Kakuyomu / RSS Feed）
// Shared between `/assets/subscriptions-panel.mjs` and `node --test`.
// Pure DOM API (`createElement` / `textContent`): no HTML string injection, links strictly derived from validated codes.

export function subscriptionLink(doc, code, title) {
  const mk = (tag, text) => {
    const node = doc.createElement(tag);
    node.textContent = text;
    return node;
  };
  // Never trust a URL or HTML from a source response.
  if (/^n[0-9]{4}[a-z]{1,6}$/.test(code)) {
    const link = mk("a", title);
    link.href = "https://ncode.syosetu.com/" + code + "/";
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    return link;
  }
  if (/^kakuyomu:[0-9]{10,24}$/.test(code)) {
    const link = mk("a", title);
    link.href = "https://kakuyomu.jp/works/" + code.slice(9);
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    return link;
  }
  return mk("span", title);
}

export function subscriptionTime(seconds) {
  return seconds ? new Date(seconds * 1000).toLocaleString("zh-CN") : "尚未检查";
}

export function subscriptionCourier(c) {
  if (!c || c.status === "disabled") return "";
  if (c.status === "not_founded") return "朝廷尚未建立，未入队（ziyuan init 后下次检查再入队）。";
  if (c.status === "error") return `未入队：${c.message || "未知错误"}；提醒保留，下次检查再试。`;
  const parts = [];
  if (c.queued?.length) parts.push(`驿站入队 ${c.queued.map((q) => "#" + q.task).join("、")}（交工部，只入队不执行）`);
  if (c.already_queued) parts.push(`已入队过 ${c.already_queued} 件`);
  for (const e of c.errors || []) parts.push(`${e.station} 未入队：${e.message}`);
  return parts.length ? parts.join("；") + "。" : "";
}

export function subscriptionCheckText(r) {
  if (r.failed) return `检查失败 ${r.failed} 部；成功 ${r.checked - r.failed} 部，新增提醒 ${r.notices} 条。未能判断失败作品是否更新，请查看列表错误。`;
  if (r.status === "empty") return "尚未关注作品，请先添加。";
  if (r.status === "not_due") return "本次未检查：作品在 60 秒冷却中或已有检查进行，请稍后重试。";
  return `已检查 ${r.checked} 部，新增提醒 ${r.notices} 条；首次记录不提醒，之后无变化不重复提醒。跳过 ${r.skipped} 部（冷却中或已有检查），可稍后重试。`;
}

export function mountSubscriptionsPanel({
  doc = globalThis.document,
  api,
  isAuthed = () => false,
  isViewer = () => true,
  confirmAction = (msg) => globalThis.confirm(msg),
}) {
  const $ = (id) => doc.getElementById(id);
  let settingsDirty = false;
  let subscriptionBusy = false;
  let subscriptionLoad = null;
  let subscriptionGeneration = 0;
  let subscriptionsLoaded = false;

  const textNode = (tag, text, className = "") => {
    const node = doc.createElement(tag);
    node.textContent = text;
    node.className = className;
    return node;
  };

  function syncControls() {
    const canWrite = isAuthed() && !isViewer();
    const writes = $("subscription-writes");
    if (writes) writes.disabled = subscriptionBusy || !subscriptionsLoaded || !canWrite;
    const panel = $("subscription-panel");
    if (panel) {
      panel.querySelectorAll("[data-subscription-write]").forEach((button) => {
        button.disabled = subscriptionBusy || !canWrite;
      });
      panel.setAttribute("aria-busy", String(subscriptionBusy || !!subscriptionLoad));
    }
  }

  function makeButton(label, action, variant = "") {
    const button = textNode("button", label, variant ? `small ${variant}` : "small");
    button.type = "button";
    button.dataset.subscriptionWrite = "";
    button.addEventListener("click", action);
    return button;
  }

  function render(list, updates) {
    const items = $("subscription-items");
    const notices = $("subscription-updates");
    if (!items || !notices) return;
    const positions = [items.scrollTop || 0, notices.scrollTop || 0];
    items.replaceChildren();
    notices.replaceChildren();
    const canWrite = isAuthed() && !isViewer();

    if (!list.items.length) {
      items.append(textNode("p", "尚未关注作品，添加链接或代码后手动检查。", "empty"));
    }
    for (const item of list.items) {
      const card = textNode("article", "", "subscription-entry");
      card.append(subscriptionLink(doc, item.code, item.title || item.code));
      card.append(textNode("p", `${item.code} · 作者：${item.author || "待首次检查"} · 章节：${item.chapter_count ?? "未知"}`));
      card.append(textNode("p", `上次尝试：${subscriptionTime(item.last_attempt)}；下次可定时检查：${subscriptionTime(item.next_check)}`, "hint"));
      if (item.first_check) card.append(textNode("p", "首次检查：记录当前状态，之后变化才提醒。", "hint"));
      if (item.last_error) card.append(textNode("p", `检查失败：${item.last_error}`, "error"));
      if (canWrite) {
        const actions = textNode("div", "", "actions");
        actions.append(makeButton("取消关注", () => {
          if (confirmAction(`取消关注 ${item.code}？其提醒也将移除。`)) {
            subscriptionAction("/subscriptions/remove", { code: item.code }, (r) => r.found ? "已取消关注" : "作品已不在关注列表");
          }
        }, "reject"));
        card.append(actions);
      }
      items.append(card);
    }

    if (!updates.updates.length) {
      notices.append(textNode("p", "暂无未读提醒。检查失败不代表没有更新，请查看每部作品的检查状态。", "empty"));
    }
    for (const notice of updates.updates) {
      const card = textNode("article", "", "subscription-entry");
      card.append(subscriptionLink(doc, notice.code, notice.observation.title));
      const increase = notice.kind?.new_chapters?.observed_increase;
      card.append(textNode("p", increase ? `观察到章节增加 ${increase} 章（当前 ${notice.observation.chapter_count} 章）` : "作品信息有变化（不一定新增章节）"));
      card.append(textNode("p", `作者：${notice.observation.author} · ${notice.code}`));
      card.append(textNode("p", `提醒 ID：${notice.id} · ${subscriptionTime(notice.observed_at)}`, "hint"));
      if (canWrite) {
        card.append(makeButton("标为已读", () =>
          subscriptionAction("/subscriptions/read", { id: notice.id }, (r) => r.found ? "已标为已读" : "提醒已不存在")));
      }
      notices.append(card);
    }

    items.scrollTop = positions[0];
    notices.scrollTop = positions[1];
    if (!settingsDirty) {
      if ($("subscription-enabled")) $("subscription-enabled").checked = list.settings.enabled;
      if ($("subscription-interval")) $("subscription-interval").value = list.settings.interval_seconds / 60;
      if ($("subscription-queue")) $("subscription-queue").checked = !!list.settings.queue_new_chapters;
    }
    if ($("subscription-schedule")) {
      $("subscription-schedule").textContent = (list.settings.enabled
        ? `服务器定时检查已开启，间隔 ${list.settings.interval_seconds / 60} 分钟；失败时会延后重试。`
        : "服务器定时检查已关闭，不会自动联网；可手动检查。")
        + (list.settings.queue_new_chapters ? "新章节自动入兵部驿站（交工部，只入队不执行）。" : "新章节不自动入队。");
    }
    if ($("subscription-status")) {
      $("subscription-status").textContent = `已关注 ${list.items.length} 部 · 未读提醒 ${updates.updates.length} 条`;
      $("subscription-status").classList?.remove?.("error");
    }
  }

  function loadSubscriptions() {
    if (subscriptionLoad) return subscriptionLoad;
    if (subscriptionBusy) return Promise.resolve();
    const generation = subscriptionGeneration;
    if (!subscriptionsLoaded && $("subscription-status")) {
      $("subscription-status").textContent = "正在加载作品关注…";
    }
    subscriptionLoad = Promise.all([api("/subscriptions"), api("/subscriptions/updates")])
      .then(([list, updates]) => {
        if (generation !== subscriptionGeneration) return;
        render(list, updates);
        subscriptionsLoaded = true;
      })
      .catch((e) => {
        if ($("subscription-status")) {
          $("subscription-status").textContent = `无法加载作品关注：${e.message}。保留已显示内容，请稍后重试。`;
          $("subscription-status").classList?.add?.("error");
        }
      })
      .finally(() => {
        subscriptionLoad = null;
        syncControls();
      });
    syncControls();
    return subscriptionLoad;
  }

  async function subscriptionAction(path, body, message) {
    if (subscriptionBusy || !isAuthed() || isViewer()) return;
    subscriptionBusy = true;
    subscriptionGeneration++;
    syncControls();
    const result = $("subscription-result");
    if (result) {
      result.textContent = path.endsWith("/check") ? "正在向官方接口检查，请稍候…" : "正在保存…";
      result.classList?.remove?.("error");
    }
    try {
      const response = await api(path, body);
      if (result) {
        result.textContent = message(response);
        result.classList?.toggle?.("error", !!response.failed);
      }
      if (path === "/subscriptions" && $("subscription-input")) $("subscription-input").value = "";
      if (path.endsWith("/settings")) settingsDirty = false;
    } catch (e) {
      if (result) {
        result.textContent = `操作失败：${e.message}`;
        result.classList?.add?.("error");
      }
    } finally {
      await subscriptionLoad;
      subscriptionBusy = false;
      await loadSubscriptions();
      syncControls();
    }
  }

  $("subscription-add-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    subscriptionAction(
      "/subscriptions",
      { input: $("subscription-input")?.value?.trim() || "" },
      () => "已关注；首次检查记录当前状态，之后变化才提醒。",
    );
  });
  $("subscription-check")?.addEventListener("click", () =>
    subscriptionAction("/subscriptions/check", {}, (r) =>
      [subscriptionCheckText(r), subscriptionCourier(r.courier)].filter(Boolean).join(" ")));
  for (const id of ["subscription-enabled", "subscription-interval", "subscription-queue"]) {
    $(id)?.addEventListener("input", () => { settingsDirty = true; });
  }
  $("subscription-settings-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const minutes = Number($("subscription-interval")?.value);
    if (!Number.isSafeInteger(minutes) || minutes < 15 || !Number.isSafeInteger(minutes * 60)) {
      const result = $("subscription-result");
      if (result) {
        result.textContent = "检查间隔须为至少 15 分钟的整数";
        result.classList?.add?.("error");
      }
      return;
    }
    subscriptionAction(
      "/subscriptions/settings",
      {
        enabled: !!$("subscription-enabled")?.checked,
        interval_seconds: minutes * 60,
        queue_new_chapters: !!$("subscription-queue")?.checked,
      },
      () => "检查设置已保存",
    );
  });

  return { load: loadSubscriptions, syncControls };
}
