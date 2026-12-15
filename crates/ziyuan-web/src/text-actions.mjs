// Hanlin Translation Workbench block-level write action dispatcher (朱批、上下文批准、译校下诏、御览定稿与退回重修).
// Shared between `/assets/text-actions.mjs` and `node --test`.

export function createTextActionDispatcher({
  $,
  api,
  isAuthed,
  isViewer,
  getBlock,
  getMemoryRef,
  formatLocation,
  selectWorkspaceTab,
  promptAction,
  loadTextProject,
  loadTextVersions,
  onZhupiSaved = () => {},
}) {
  let busy = false;

  function setMessage(text, error = false) {
    const out = $("text-action-result");
    if (!out) return;
    out.textContent = text;
    out.classList.toggle("error", error);
  }

  async function runAction(path, body, done) {
    if (busy || !isAuthed() || isViewer()) return false;
    busy = true;
    setMessage("正在处理…");
    try {
      const result = await api(path, body);
      setMessage(done(result));
      await loadTextProject();
      loadTextVersions();
      return true;
    } catch (e) {
      setMessage(`操作失败：${e.message}`, true);
      return false;
    } finally {
      busy = false;
    }
  }

  async function onTextAction(action) {
    const b = getBlock();
    if (!b || !isAuthed() || isViewer()) return false;
    const memRef = getMemoryRef();
    if (["translate", "revise"].includes(action) && memRef?.hasPending()) {
      selectWorkspaceTab("materials");
      $("reference-panel")?.scrollIntoView?.({ block: "nearest" });
      setMessage("已有保存的参考确认；请先查询／重试同一次确认，不要重复下诏。", true);
      return false;
    }
    if (["translate", "revise"].includes(action) && (memRef?.getSelectionCount() || 0) > 0) {
      selectWorkspaceTab("materials");
      if (action !== memRef.getReferenceKind()) {
        memRef.resetForKindMismatch(action);
        setMessage("用途已变化，已清除旧选择；请重新选择参考并预览。", true);
      } else {
        memRef.triggerPreview();
      }
      return false;
    }
    const base = `/text/${encodeURIComponent(b.project)}/blocks/${encodeURIComponent(b.block)}`;
    const ids = (r) => (r.tasks || []).map((t) => "#" + t).join("、");
    switch (action) {
      case "zhupi-save":
      case "zhupi-clear": {
        const select = $("text-zhupi-para");
        const input = $("text-zhupi-input");
        if (!select || !input) return false;
        const paragraph = select.value;
        const text = action === "zhupi-clear" ? "" : input.value;
        if (action === "zhupi-save" && !text.trim()) {
          setMessage("朱批为空：要清除请按「清除此段朱批」。", true);
          return false;
        }
        const ok = await runAction(
          `${base}/zhupi`,
          { paragraph, text },
          () =>
            action === "zhupi-clear"
              ? `已清除${formatLocation(paragraph)}的朱批。`
              : `已记下${formatLocation(paragraph)}的朱批。`,
        );
        if (ok) onZhupiSaved(paragraph);
        return ok;
      }
      case "context-approve":
        return runAction(
          `/text/${encodeURIComponent(b.project)}/context/approve`,
          {},
          (r) => `上下文已批准为 v${r.version}；此后下诏用此版本。`,
        );
      case "translate":
        return runAction(
          `${base}/issue`,
          { kind: "translate" },
          (r) => `已下初译诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
      case "review":
        return runAction(
          `${base}/issue`,
          { kind: "review" },
          (r) => `已下审校诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
      case "revise":
        return runAction(
          `${base}/issue`,
          { kind: "revise" },
          (r) => `已下修订诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
      case "finalize":
        return runAction(
          `${base}/finalize`,
          {},
          (r) => `已御览定稿（译稿 ${String(r.translation_hash).slice(0, 12)}…）。`,
        );
      case "reopen": {
        const reason = promptAction("退回重修的理由（单行；此后须下修订诏令）");
        if (reason === null) return false;
        if (!reason.trim()) {
          setMessage("退回须写明理由。", true);
          return false;
        }
        return runAction(
          `${base}/reopen`,
          { reason: reason.trim() },
          () => "已退回重修：此后须下修订诏令。",
        );
      }
      default:
        return false;
    }
  }

  return { onTextAction, setMessage };
}
