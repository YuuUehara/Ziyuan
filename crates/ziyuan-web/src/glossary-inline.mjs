// Inline source glossary highlights & quick-insert popover for the manual translation editor.
// Pure DOM API (`createElement` / `createTextNode` / `textContent`) for XSS safety;
// shared between `/assets/glossary-inline.mjs` and `node --test`.

const MAX_HIGHLIGHTS_PER_PARAGRAPH = 40;
const STATUS_LABELS = Object.freeze({
  confirmed: "已确认",
  tentative: "暂定",
});

function isAsciiWord(str) {
  return /^[\x20-\x7e]+$/.test(str);
}

function isAsciiWordChar(ch) {
  return !!ch && /[A-Za-z0-9_]/.test(ch);
}

/**
 * Extract deduplicated, longest-first lookup entries from a project's structured material
 * (or legacy glossary array). Entries shorter than 2 code points are skipped to avoid noise.
 */
export function extractInlineGlossaryEntries(material) {
  const byKey = new Map();
  const addEntry = (rawKey, entry) => {
    const key = String(rawKey || "").trim();
    if (!key || Array.from(key).length < 2) return;
    const norm = isAsciiWord(key) ? key.toLowerCase() : key;
    const existing = byKey.get(norm);
    if (!existing) {
      byKey.set(norm, { ...entry, key, norm });
      return;
    }
    const mergedTargets = [...existing.targets];
    for (const t of entry.targets || []) {
      if (t && !mergedTargets.includes(t)) mergedTargets.push(t);
    }
    existing.targets = mergedTargets;
    if (!existing.note && entry.note) existing.note = entry.note;
    if (!existing.reading && entry.reading) existing.reading = entry.reading;
  };

  if (Array.isArray(material)) {
    for (const item of material) {
      if (!item || typeof item !== "object") continue;
      const targets = (Array.isArray(item.allowed) ? item.allowed : [])
        .map((s) => String(s || "").trim())
        .filter(Boolean);
      addEntry(item.source, {
        kind: "term",
        label: String(item.source || "").trim(),
        targets,
        reading: "",
        note: String(item.note || "").trim(),
        status: "confirmed",
      });
    }
  } else if (material && typeof material === "object") {
    for (const term of material.terms || []) {
      if (!term || typeof term !== "object") continue;
      const targets = (Array.isArray(term.allowed) ? term.allowed : [])
        .map((s) => String(s || "").trim())
        .filter(Boolean);
      addEntry(term.source, {
        kind: "term",
        label: String(term.source || "").trim(),
        targets,
        reading: "",
        note: String(term.note || "").trim(),
        status: term.status === "confirmed" ? "confirmed" : "tentative",
      });
    }
    for (const person of material.persons || []) {
      if (!person || typeof person !== "object") continue;
      const name = String(person.name || "").trim();
      const reading = String(person.reading || "").trim();
      const aliases = (Array.isArray(person.aliases) ? person.aliases : [])
        .map((s) => String(s || "").trim())
        .filter(Boolean);
      const targets = [name, ...aliases].filter((v, i, a) => v && a.indexOf(v) === i);
      const note = String(person.voice?.description || "").trim();
      const status = person.status === "confirmed" ? "confirmed" : "tentative";
      const base = { kind: "person", label: name || reading, targets, reading, note, status };
      if (name) addEntry(name, base);
      if (reading) addEntry(reading, base);
      for (const alias of aliases) addEntry(alias, base);
    }
  }

  return [...byKey.values()].sort((a, b) => b.key.length - a.key.length || a.key.localeCompare(b.key));
}

/**
 * Partition `text` into plain runs and non-overlapping longest-first glossary matches.
 */
export function segmentSourceWithGlossary(text, entries) {
  const src = String(text ?? "");
  if (!src || !Array.isArray(entries) || !entries.length) {
    return src ? [{ text: src, entry: null }] : [];
  }
  const lowerSrc = src.toLowerCase();
  const segments = [];
  let cursor = 0;
  let plainStart = 0;
  let highlights = 0;

  while (cursor < src.length && highlights < MAX_HIGHLIGHTS_PER_PARAGRAPH) {
    let matched = null;
    for (const entry of entries) {
      const k = entry.key;
      if (!k || cursor + k.length > src.length) continue;
      const ascii = isAsciiWord(k);
      const hit = ascii
        ? lowerSrc.startsWith(entry.norm, cursor)
        : src.startsWith(k, cursor);
      if (!hit) continue;
      if (ascii) {
        const before = cursor > 0 ? src[cursor - 1] : "";
        const after = cursor + k.length < src.length ? src[cursor + k.length] : "";
        if ((isAsciiWordChar(k[0]) && isAsciiWordChar(before)) ||
            (isAsciiWordChar(k[k.length - 1]) && isAsciiWordChar(after))) {
          continue;
        }
      }
      matched = entry;
      break;
    }
    if (matched) {
      if (cursor > plainStart) {
        segments.push({ text: src.slice(plainStart, cursor), entry: null });
      }
      segments.push({ text: src.slice(cursor, cursor + matched.key.length), entry: matched });
      cursor += matched.key.length;
      plainStart = cursor;
      highlights++;
    } else {
      cursor += 1;
    }
  }

  if (plainStart < src.length) {
    segments.push({ text: src.slice(plainStart), entry: null });
  }
  return segments;
}

/**
 * Render source paragraph text with subtle classical dotted glossary marks and a click popover.
 */
export function renderSourceWithGlossary({
  doc = globalThis.document,
  sourceEl,
  popoverEl,
  text,
  entries,
  viewer = false,
  canInsert = true,
  onInsert = () => {},
}) {
  if (!sourceEl || !doc) return 0;
  const segments = segmentSourceWithGlossary(text, entries);
  const hasMatch = segments.some((s) => s.entry);
  if (!hasMatch) {
    sourceEl.textContent = String(text ?? "");
    if (popoverEl) {
      popoverEl.hidden = true;
      popoverEl.replaceChildren();
    }
    return 0;
  }

  sourceEl.replaceChildren();
  let count = 0;

  const showPopover = (entry, matchedText) => {
    if (!popoverEl) return;
    popoverEl.replaceChildren();
    popoverEl.hidden = false;

    const head = doc.createElement("div");
    head.className = "source-gloss-head";

    const title = doc.createElement("strong");
    const kindLabel = entry.kind === "person" ? "人物" : "术语";
    const statusLabel = STATUS_LABELS[entry.status] || "暂定";
    title.textContent = `${matchedText} · ${kindLabel}（${statusLabel}）`;
    head.append(title);

    const closeBtn = doc.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "small";
    closeBtn.textContent = "收起";
    closeBtn.addEventListener("click", () => {
      popoverEl.hidden = true;
      popoverEl.replaceChildren();
    });
    head.append(closeBtn);
    popoverEl.append(head);

    if (entry.reading || entry.note) {
      const meta = doc.createElement("p");
      meta.className = "hint source-gloss-meta";
      meta.textContent = [entry.reading ? `读音：${entry.reading}` : "", entry.note].filter(Boolean).join(" · ");
      popoverEl.append(meta);
    }

    const isViewer = typeof viewer === "function" ? !!viewer() : !!viewer;
    const allowInsert = typeof canInsert === "function" ? !!canInsert() : !!canInsert;
    const targetsRow = doc.createElement("div");
    targetsRow.className = "source-gloss-targets";
    const targets = entry.targets || [];
    if (!targets.length) {
      const none = doc.createElement("span");
      none.className = "hint";
      none.textContent = "尚未登记允许译法";
      targetsRow.append(none);
    } else {
      for (const target of targets) {
        if (!isViewer && allowInsert) {
          const btn = doc.createElement("button");
          btn.type = "button";
          btn.className = "small source-gloss-insert";
          btn.textContent = `插入：${target}`;
          btn.title = "插入到右侧人工译文光标处（不自动保存）";
          btn.addEventListener("click", () => {
            onInsert(target);
            popoverEl.hidden = true;
            popoverEl.replaceChildren();
          });
          targetsRow.append(btn);
        } else {
          const pill = doc.createElement("span");
          pill.className = "source-gloss-pill";
          pill.textContent = target;
          targetsRow.append(pill);
        }
      }
    }
    popoverEl.append(targetsRow);
  };

  for (const seg of segments) {
    if (!seg.entry) {
      sourceEl.append(doc.createTextNode(seg.text));
      continue;
    }
    count++;
    const btn = doc.createElement("button");
    btn.type = "button";
    btn.className = "source-gloss-mark";
    btn.dataset.glossKind = seg.entry.kind;
    btn.textContent = seg.text;
    const previewTargets = (seg.entry.targets || []).slice(0, 3).join(" / ");
    btn.title = previewTargets
      ? `${seg.entry.kind === "person" ? "人物" : "术语"}：${previewTargets}（点击查看或插入）`
      : `${seg.entry.kind === "person" ? "人物" : "术语"}（点击查看）`;
    btn.addEventListener("click", () => showPopover(seg.entry, seg.text));
    sourceEl.append(btn);
  }
  return count;
}
