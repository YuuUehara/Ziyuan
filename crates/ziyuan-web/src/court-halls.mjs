// Court Halls pure DOM rendering module (华盖殿百官、政体流转、起居注、实录、九卿会推与官职配置).
// Shared between `/assets/court-halls.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function buildRecordBadge(doc, r) {
  const wrap = el(doc, "span", "record");
  if (!r) {
    wrap.textContent = "—";
    return wrap;
  }
  wrap.appendChild(el(doc, "span", "a", `采纳 ${r.accepted ?? 0}`));
  wrap.appendChild(doc.createTextNode(" · "));
  wrap.appendChild(el(doc, "span", "r", `驳回 ${r.rejected ?? 0}`));
  wrap.appendChild(
    doc.createTextNode(` · 失败 ${r.failed ?? 0} · 待评定 ${r.unreviewed ?? 0}`),
  );
  wrap.appendChild(el(doc, "br"));
  wrap.appendChild(
    doc.createTextNode(
      `御史背书 ${r.endorsed ?? 0} · 弹劾 ${r.impeached ?? 0} · 实证 ${r.verified ?? 0} · 考成 `,
    ),
  );
  wrap.appendChild(el(doc, "b", "", r.grade ?? ""));
  if (r.nominated || r.caned) {
    wrap.appendChild(el(doc, "br"));
    wrap.appendChild(doc.createTextNode(`廷推得票 ${r.nominated ?? 0}`));
    if (r.caned) {
      wrap.appendChild(doc.createTextNode(" · "));
      wrap.appendChild(el(doc, "b", "r", `受廷杖 ${r.caned}`));
    }
  }
  if (r.exams) {
    wrap.appendChild(el(doc, "br"));
    wrap.appendChild(
      doc.createTextNode(`科举及格 ${r.exams_passed ?? 0}/${r.exams}`),
    );
    if (r.zhuangyuan) {
      wrap.appendChild(doc.createTextNode(" · "));
      wrap.appendChild(el(doc, "b", "a", `状元 ${r.zhuangyuan}`));
    }
  }
  return wrap;
}

export function renderTemplatesSelect(doc, selectEl, templates = []) {
  if (!selectEl) return;
  selectEl.replaceChildren();
  const empty = el(doc, "option", "", "（不用模板）");
  empty.value = "";
  selectEl.appendChild(empty);
  for (const t of templates) {
    const opt = el(doc, "option", "", `${t.name}${t.builtin ? "（内置）" : ""}`);
    opt.value = t.name;
    selectEl.appendChild(opt);
  }
}

export function renderTemplateCriteria(doc, listEl, template) {
  if (!listEl) return;
  listEl.hidden = !template;
  listEl.replaceChildren();
  if (!template) return;
  for (const c of template.criteria || []) {
    listEl.appendChild(el(doc, "li", "", c));
  }
}

export function renderModesButtons(doc, container, modes = [], currentCode = "") {
  if (!container) return;
  container.replaceChildren();
  for (const m of modes) {
    const btn = el(doc, "button", m.code === currentCode ? "current" : "", m.label);
    btn.dataset.mode = String(m.code || "");
    container.appendChild(btn);
  }
}

export function renderSelectOptions(doc, selectEl, items = [], selectedValue = null) {
  if (!selectEl) return;
  selectEl.replaceChildren();
  for (const item of items) {
    const opt = el(doc, "option", "", item.label);
    opt.value = String(item.value ?? "");
    if (selectedValue !== null && opt.value === String(selectedValue)) {
      opt.selected = true;
    }
    selectEl.appendChild(opt);
  }
}

export function renderRoutesPanel(doc, container, departments = []) {
  if (!container) return;
  container.replaceChildren();
  for (const d of departments) {
    const row = el(doc, "div", "route");
    row.appendChild(el(doc, "span", "dept", d.label));
    const chain = el(doc, "div", "chain");
    if (Array.isArray(d.route) && d.route.length) {
      d.route.forEach((p, idx) => {
        const step = el(doc, "span", "step");
        if (idx > 0) step.appendChild(el(doc, "span", "arrow", "▸"));
        step.appendChild(el(doc, "span", idx === 0 ? "chip emperor" : "chip", p));
        chain.appendChild(step);
      });
    } else {
      chain.appendChild(el(doc, "span", "vacancy", d.vacancy || "缺位"));
    }
    row.appendChild(chain);
    container.appendChild(row);
  }
}

export function renderVacanciesPanel(doc, container, vacancies = [], viewer = false) {
  if (!container) return;
  container.hidden = !vacancies.length;
  container.replaceChildren();
  if (!vacancies.length) return;
  container.appendChild(el(doc, "h3", "", "朝堂缺位"));
  const ul = el(doc, "ul");
  for (const v of vacancies) {
    const li = el(doc, "li");
    li.appendChild(doc.createTextNode(`${v.impact}。`));
    const c = v.candidate;
    if (c) {
      li.appendChild(doc.createTextNode(`吏部荐 #${c.id} ${c.name}`));
      if (!viewer) {
        li.appendChild(doc.createTextNode(" "));
        const btn = el(doc, "button", "small", "任命");
        btn.dataset.fillId = String(c.id);
        btn.dataset.fillOffice = String(v.office || "");
        btn.dataset.fillLabel = String(v.office_label || "");
        btn.dataset.fillName = String(c.name || "");
        li.appendChild(btn);
      }
    } else {
      li.appendChild(doc.createTextNode("无人可荐，须先招募"));
    }
    ul.appendChild(li);
  }
  container.appendChild(ul);
  if (!viewer) {
    container.appendChild(el(doc, "p", "hint", "荐举只是建议；也可在文华殿招募、任命。"));
  }
}

export function renderOfficialsTable(doc, tbody, state, fmt) {
  if (!tbody || !state) return;
  tbody.replaceChildren();
  const costText = (c) => (c ? `（${c}）` : "");
  const offices = Array.isArray(state.offices) ? state.offices : [];
  for (const o of state.officials || []) {
    const tr = el(doc, "tr");
    tr.appendChild(el(doc, "td", "", o.id));

    const nameTd = el(doc, "td", "name");
    nameTd.appendChild(doc.createTextNode(`${o.name} `));
    const ren = el(doc, "button", "small rename", "易名");
    ren.title = "改名、改字或改号";
    ren.dataset.rename = String(o.id);
    ren.dataset.name = String(o.name || "");
    ren.dataset.courtesy = String(o.courtesy || "");
    ren.dataset.art = String(o.art || "");
    nameTd.appendChild(ren);
    nameTd.appendChild(el(doc, "br"));
    nameTd.appendChild(el(doc, "span", "persona", `字${o.courtesy} · 号${o.art || "无"}`));
    nameTd.appendChild(el(doc, "br"));
    nameTd.appendChild(el(doc, "span", "persona", o.persona || ""));
    tr.appendChild(nameTd);

    tr.appendChild(el(doc, "td", "", o.speciality?.label || ""));

    const offTd = el(doc, "td");
    if (o.office) {
      offTd.appendChild(doc.createTextNode(`${o.office.label} `));
      offTd.appendChild(el(doc, "span", "hint", o.office.rank || ""));
      if (o.demotion) {
        offTd.appendChild(el(doc, "br"));
        const dem = el(doc, "span", "badge failed", o.demotion);
        dem.title = "廷杖";
        offTd.appendChild(dem);
      }
    } else if (o.purged) {
      offTd.appendChild(el(doc, "span", "badge failed", "已革职"));
    } else {
      offTd.appendChild(el(doc, "span", "hint", "未任官职"));
    }
    tr.appendChild(offTd);

    const modTd = el(doc, "td", "record");
    if (o.model) modTd.appendChild(doc.createTextNode(o.model));
    else modTd.appendChild(el(doc, "span", "hint", "演示"));
    if (o.ceiling) {
      modTd.appendChild(el(doc, "br"));
      modTd.appendChild(el(doc, "span", "hint", `上限 ${o.ceiling}`));
    }
    tr.appendChild(modTd);

    const recTd = el(doc, "td");
    recTd.appendChild(buildRecordBadge(doc, o.record));
    tr.appendChild(recTd);

    const usage = (o.record?.usage?.input || 0) + (o.record?.usage?.output || 0);
    tr.appendChild(el(doc, "td", "record", usage ? fmt(usage) + costText(o.cost) : "—"));

    const actTd = el(doc, "td");
    if (!o.purged) {
      const row = el(doc, "div", "row");
      if (o.office) {
        const dis = el(doc, "button", "small", "罢免");
        dis.dataset.dismiss = String(o.id);
        row.appendChild(dis);
        const cane = el(doc, "button", "small reject", "廷杖");
        cane.dataset.cane = String(o.id);
        cane.title = "廷杖：自上次受杖以来遭弹劾两次以上者，降一级留用、收回写权";
        row.appendChild(cane);
        if (o.demotion) {
          const par = el(doc, "button", "small", "宽宥");
          par.dataset.pardon = String(o.id);
          row.appendChild(par);
        }
      } else {
        const sel = el(doc, "select");
        sel.id = `appoint-${o.id}`;
        sel.dataset.keep = "";
        for (const ofItem of offices) {
          if (!ofItem.department || ofItem.department === o.speciality?.code) {
            const opt = el(doc, "option", "", ofItem.label);
            opt.value = ofItem.code;
            sel.appendChild(opt);
          }
        }
        row.appendChild(sel);
        const appBtn = el(doc, "button", "small shrink", "任命");
        appBtn.dataset.appoint = String(o.id);
        row.appendChild(appBtn);
      }
      const exam = el(doc, "button", "small", "应试");
      exam.dataset.exam = String(o.id);
      exam.title = "礼部科举：应试 .ziyuan/exam/ 下的考题";
      row.appendChild(exam);
      const purge = el(doc, "button", "small reject", "革职");
      purge.dataset.purge = String(o.id);
      row.appendChild(purge);
      actTd.appendChild(row);
    }
    tr.appendChild(actTd);
    tbody.appendChild(tr);
  }
}

export function renderPalacePanel(doc, container, palace, palaceLive) {
  if (!container) return;
  container.replaceChildren();
  const buildAnswer = (a, p) => {
    const para = el(doc, "p");
    para.appendChild(el(doc, "span", "who", `${a.office || ""}${a.name || "?"}`));
    para.appendChild(doc.createTextNode(" "));
    para.appendChild(el(doc, "span", "persona", a.persona || ""));
    if (p && p.zhuangyuan === a.id) {
      para.appendChild(doc.createTextNode(" "));
      para.appendChild(el(doc, "span", "badge accept", "状元"));
    }
    para.appendChild(doc.createTextNode(`：${a.text || ""}`));
    if (p && p.zhuangyuan === null) {
      para.appendChild(doc.createTextNode(" "));
      const btn = el(doc, "button", "small", "钦点状元");
      btn.dataset.crown = String(a.id);
      para.appendChild(btn);
    }
    return para;
  };
  if (palaceLive) {
    const box = el(doc, "div", "debate live");
    box.appendChild(el(doc, "b", "", "殿试进行中…"));
    for (const a of palaceLive) box.appendChild(buildAnswer(a, null));
    container.appendChild(box);
  } else if (palace) {
    const box = el(doc, "div", "debate");
    box.appendChild(el(doc, "b", "", "殿试策问"));
    box.appendChild(doc.createTextNode(`：${palace.question || ""}`));
    for (const a of palace.answers || []) box.appendChild(buildAnswer(a, palace));
    container.appendChild(box);
  } else {
    container.appendChild(el(doc, "p", "hint", "尚未举行殿试。"));
  }
}

export function renderOfficeConfigPanel(doc, $, state, fmt) {
  if (!state) return;
  const offices = Array.isArray(state.offices) ? state.offices : [];
  const office = offices.find((o) => o.code === $("config-office")?.value) || offices[0];
  if (!office) return;
  const cur = $("config-current");
  if (cur) {
    cur.textContent =
      `模型：${office.model || (state.model ? `默认（${state.model}）` : "演示后端")}；玉玺上限：${office.ceiling || "无"}；每件度支：${office.budget ? fmt(office.budget) + " tokens" : "不限"}`;
  }
  const deptBtn = $("model-dept-set");
  if (deptBtn) {
    deptBtn.hidden = !office.department;
    deptBtn.dataset.dept = office.department || "";
  }
  const list = $("model-profiles-list");
  const hint = $("model-profiles-hint");
  const profiles = Array.isArray(state.model_profiles) ? state.model_profiles : [];
  if (list) {
    list.replaceChildren();
    for (const p of profiles) {
      const opt = doc.createElement("option");
      opt.value = p.name;
      opt.label = `${p.provider_label} · ${p.model}${p.api_key_ready ? "" : "（未设凭据）"}`;
      list.appendChild(opt);
    }
  }
  if (hint) {
    if (profiles.length > 0) {
      hint.hidden = false;
      hint.textContent =
        "models.json 配置：" +
        profiles
          .map((p) => `${p.name}（${p.provider}${p.api_key_ready ? "" : "·缺凭据"}）`)
          .join("、");
    } else {
      hint.hidden = true;
      hint.textContent = "";
    }
  }
}

export function renderRecommendList(doc, container, ranked = []) {
  if (!container) return;
  container.replaceChildren();
  if (!ranked.length) {
    container.appendChild(el(doc, "p", "hint", "无人可任此职。"));
    return;
  }
  const ol = el(doc, "ol", "ranking");
  for (const c of ranked) {
    const li = el(doc, "li");
    li.appendChild(el(doc, "b", "", c.name || ""));
    li.appendChild(
      doc.createTextNode(`（#${c.id}，${c.office ? c.office.label : "未任官职"}）`),
    );
    li.appendChild(el(doc, "br"));
    li.appendChild(buildRecordBadge(doc, c.record));
    ol.appendChild(li);
  }
  container.appendChild(ol);
}

export function renderNominateResult(doc, container, result) {
  if (!container) return;
  container.replaceChildren();
  const tally = (result?.tally || [])
    .map((c) => `${c.name || "#" + c.id}（#${c.id}）${c.votes} 票`)
    .join("、");
  const p = el(doc, "p");
  p.appendChild(el(doc, "b", "", "廷推得票"));
  p.appendChild(doc.createTextNode(`：${tally || "无"}`));
  container.appendChild(p);
  const ol = el(doc, "ol", "ranking");
  for (const v of result?.votes || []) {
    const li = el(doc, "li");
    li.appendChild(el(doc, "b", "", v.voter || ""));
    li.appendChild(doc.createTextNode(" 举 "));
    li.appendChild(el(doc, "b", "", v.candidate_name || "#" + v.candidate));
    if (v.note) li.appendChild(doc.createTextNode(`：${v.note}`));
    ol.appendChild(li);
  }
  container.appendChild(ol);
}

export function renderHistoryEntries(doc, listEl, entries = []) {
  if (!listEl) return;
  listEl.replaceChildren();
  for (const e of entries) {
    const li = el(doc, "li");
    li.value = e.seq;
    const t = el(doc, "span", "hint", e.time ? String(e.time).slice(5) : "");
    li.appendChild(t);
    li.appendChild(doc.createTextNode(` ${e.text || ""}`));
    listEl.appendChild(li);
  }
}

export function renderRecordsEntries(doc, listEl, records = [], query = "") {
  if (!listEl) return;
  listEl.replaceChildren();
  if (!records.length) {
    listEl.appendChild(el(doc, "li", "hint", query ? "无相符的实录" : "尚无实录"));
    return;
  }
  for (const x of records) {
    const li = el(doc, "li");
    li.appendChild(el(doc, "b", "", `#${x.task}`));
    li.appendChild(
      doc.createTextNode(` ${x.handler || "已削籍"} · ${x.verdict || ""}：${x.edict || ""}`),
    );
    li.appendChild(el(doc, "br"));
    const sum = String(x.summary || "");
    li.appendChild(
      el(doc, "span", "hint", sum.length > 160 ? `${sum.slice(0, 160)}…` : sum),
    );
    listEl.appendChild(li);
  }
}

export async function downloadDuzhiReport({ doc, fetchFn, toast, format, bom }) {
  const qs = format === "csv" ? `format=csv${bom ? "&bom=1" : ""}` : "format=json";
  try {
    const res = await fetchFn(`api/duzhi/export?${qs}`);
    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      throw new Error(err.error || `导出失败（HTTP ${res.status}）`);
    }
    const blob = await res.blob();
    const url = URL.createObjectURL(blob);
    const a = doc.createElement("a");
    a.href = url;
    a.download = format === "json" ? "duzhi-report.json" : "duzhi-report.csv";
    doc.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    toast(`已导出度支报表（${format.toUpperCase()}）`);
  } catch (e) {
    toast(e.message || "导出度支报表失败", true);
  }
}
