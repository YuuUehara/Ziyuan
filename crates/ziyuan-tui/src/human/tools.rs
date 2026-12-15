//! 人工译稿辅助弹窗：原文术语速查、整书 QA 跳转、受控批量推演、版本快照对比与跨章待查。

use ziyuan_app::translation::{
    BatchKind, BatchRequest, DEFAULT_BATCH_LIMIT, MAX_BATCH_LIMIT, Translations,
};

use crate::App;

impl App {
    /// `4 人工译稿` 原文术语速查（按 `g` 打开，严格只读）：
    /// 优先列出命中当前段原文的本地资料草稿与已批准上下文术语／人物，无命中时列出项目词表摘录。
    pub(crate) fn open_human_glossary(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let source_text = self
            .human
            .paragraphs
            .get(self.human.selected)
            .map(|p| p.source.as_str())
            .unwrap_or("");
        let para_id = self
            .human
            .paragraphs
            .get(self.human.selected)
            .map(|p| p.id.as_str())
            .unwrap_or("—");
        let translations = Translations::new(&self.config.root);
        let mut entries: Vec<(String, String, String)> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();

        if let Ok(Some(draft)) = translations.material_draft(&project) {
            for t in &draft.material.terms {
                let src = t.source.trim();
                if src.is_empty() {
                    continue;
                }
                let allowed = t.allowed.join(" / ");
                let note = t
                    .note
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| format!("（{s}）"))
                    .unwrap_or_default();
                if seen.insert(("term", src.to_owned())) {
                    entries.push((
                        src.to_owned(),
                        format!("{allowed}{note}"),
                        "草稿术语".into(),
                    ));
                }
            }
            for p in &draft.material.persons {
                let name = p.name.trim();
                if !name.is_empty() && seen.insert(("person", name.to_owned())) {
                    let aliases = if p.aliases.is_empty() {
                        String::new()
                    } else {
                        format!("（别名：{}）", p.aliases.join(" / "))
                    };
                    entries.push((
                        name.to_owned(),
                        format!("{name}{aliases}"),
                        "草稿人物".into(),
                    ));
                }
                for alias in &p.aliases {
                    let alias = alias.trim();
                    if !alias.is_empty() && seen.insert(("person", alias.to_owned())) {
                        entries.push((
                            alias.to_owned(),
                            format!("{name}（别名）"),
                            "草稿人物".into(),
                        ));
                    }
                }
            }
        }
        if let Ok(Some(ctx)) = translations.current_context(&project) {
            match ctx.glossary {
                ziyuan_app::translation::Glossary::Legacy(list) => {
                    for g in list {
                        let src = g.source.trim();
                        if !src.is_empty() && seen.insert(("ctx", src.to_owned())) {
                            entries.push((
                                src.to_owned(),
                                g.allowed.join(" / "),
                                format!("已批 v{}", ctx.version),
                            ));
                        }
                    }
                }
                ziyuan_app::translation::Glossary::Structured(sg) => {
                    for t in sg.terms {
                        let src = t.source.trim();
                        if !src.is_empty() && seen.insert(("term", src.to_owned())) {
                            entries.push((
                                src.to_owned(),
                                t.allowed.join(" / "),
                                format!("已批 v{}", ctx.version),
                            ));
                        }
                    }
                    for p in sg.persons {
                        let name = p.name.trim();
                        if !name.is_empty() && seen.insert(("person", name.to_owned())) {
                            entries.push((
                                name.to_owned(),
                                name.to_owned(),
                                format!("已批 v{}", ctx.version),
                            ));
                        }
                    }
                }
            }
        }

        let mut out = format!("原文术语速查 · 项目 {project} · 当前段 {para_id}\n");
        if entries.is_empty() {
            out.push_str("\n当前项目尚未登记术语或人物资料（草稿与已批准上下文均为空）。\n可在 Web「资料」页或 CLI `ziyuan text termbase import` 导入术语表。");
            self.modal = Some(crate::app::Modal::Notice(out));
            return;
        }
        let hits: Vec<&(String, String, String)> = entries
            .iter()
            .filter(|(src, _, _)| !source_text.is_empty() && source_text.contains(src.as_str()))
            .collect();
        if !hits.is_empty() {
            out.push_str(&format!("\n命中当前段原文（{} 条）：\n", hits.len()));
            for (src, target, origin) in hits.into_iter().take(20) {
                out.push_str(&format!("  · {src} → {target}  [{origin}]\n"));
            }
        } else {
            out.push_str(&format!(
                "\n当前段原文未命中专名；项目共有 {} 条词表，前 15 条：\n",
                entries.len()
            ));
            for (src, target, origin) in entries.iter().take(15) {
                out.push_str(&format!("  · {src} → {target}  [{origin}]\n"));
            }
        }
        out.push_str("\n（严格只读速查，不改译稿，也不代表上下文已批准）");
        self.modal = Some(crate::app::Modal::Notice(out));
    }

    /// `4 人工译稿` 整书确定性 QA 问题跳转列表（按 `Q` 打开，严格只读）。
    pub(crate) fn open_human_qa_jump(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let translations = Translations::new(&self.config.root);
        let statuses = self
            .session
            .translation_status(&self.config.root, &project)
            .ok();
        match translations.project_qa_report(&project, statuses.as_deref()) {
            Ok(report) => {
                if report.issues.is_empty() {
                    self.info(format!(
                        "整书确定性 QA 通过：已核对 {} 块，0 条待处理问题（已忽略 {} 条）",
                        report.summary.checked_blocks, report.summary.ignored_issues
                    ));
                } else {
                    self.modal = Some(crate::app::Modal::QaJump {
                        project,
                        issues: report.issues,
                        selected: 0,
                    });
                }
            }
            Err(error) => self.error(format!("整书质检失败：{error}")),
        }
    }

    /// 定位到指定块与段（用于整书 QA 问题跳转）。
    pub(crate) fn jump_human_to(&mut self, block: &str, paragraph: &str) {
        let Some(block_idx) = self.human.blocks.iter().position(|b| b == block) else {
            self.error(format!("未找到块 {block}"));
            return;
        };
        self.human.block = block_idx;
        self.load_human_block();
        if !paragraph.is_empty()
            && let Some(para_idx) = self.human.paragraphs.iter().position(|p| p.id == paragraph)
        {
            self.human.selected = para_idx;
        }
        let target = if paragraph.is_empty() {
            block.to_owned()
        } else {
            format!("{block} / {paragraph}")
        };
        self.info(format!("已跳转至 {target}（按 Enter 编辑该段）"));
    }

    /// `4 人工译稿` 打开受控批量译书推演只读预览（按 `b` 触发，默认批量初译、上限 20 块）。
    pub(crate) fn open_human_batch_preview(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        self.refresh_human_batch_preview(project, BatchKind::Translate, DEFAULT_BATCH_LIMIT);
    }

    /// 按类型与上限刷新受控批量译书预览（纯只读，生成最新确认指纹）。
    pub(crate) fn refresh_human_batch_preview(
        &mut self,
        project: String,
        kind: BatchKind,
        limit: usize,
    ) {
        let limit = limit.clamp(1, MAX_BATCH_LIMIT);
        let req = BatchRequest {
            kind: Some(kind),
            chapter: None,
            states: Vec::new(),
            limit: Some(limit),
        };
        match self
            .session
            .preview_translation_batch(&self.config.root, &project, &req)
        {
            Ok(preview) => {
                self.modal = Some(crate::app::Modal::BatchEnqueue {
                    project,
                    kind,
                    limit,
                    preview,
                });
            }
            Err(error) => self.error(format!("批量推演预览失败：{error}")),
        }
    }

    /// 凭预览指纹确认将批量清单中的空闲块入队（只入队常规译书诏令，绝不自动执行或准奏）。
    pub(crate) fn confirm_human_batch_issue(
        &mut self,
        project: String,
        kind: BatchKind,
        limit: usize,
        fingerprint: String,
    ) {
        let req = BatchRequest {
            kind: Some(kind),
            chapter: None,
            states: Vec::new(),
            limit: Some(limit.clamp(1, MAX_BATCH_LIMIT)),
        };
        let root = self.config.root.clone();
        match self
            .session
            .issue_translation_batch(&root, &project, &req, &fingerprint)
        {
            Ok(outcome) => {
                self.reload();
                let task_count: usize = outcome.issued.iter().map(|(_, ids)| ids.len()).sum();
                if outcome.errors.is_empty() {
                    self.info(format!(
                        "{}已入队：{} 块（共 {} 件诏令，按 1 回诏令页按 r 执行）",
                        outcome.kind_label,
                        outcome.issued.len(),
                        task_count
                    ));
                } else {
                    self.info(format!(
                        "{}部分入队：成功 {} 块（{} 件诏令），跳过/失败 {} 块",
                        outcome.kind_label,
                        outcome.issued.len(),
                        task_count,
                        outcome.errors.len()
                    ));
                }
            }
            Err(error) => self.error(format!("批量入队失败：{error}")),
        }
    }

    /// `4 人工译稿` 按 `v` 打开当前块版本快照列表与逐段差异对比（纯只读）。
    pub(crate) fn open_human_versions(&mut self) {
        let Some((project, block)) = self.human_target() else {
            return;
        };
        let translations = Translations::new(&self.config.root);
        let mut versions = match translations.list_translation_versions(&project, &block) {
            Ok(list) => list,
            Err(error) => {
                self.error(format!("读取版本快照失败：{error}"));
                return;
            }
        };
        versions.reverse();
        if versions.is_empty() {
            self.modal = Some(crate::app::Modal::Notice(format!(
                "当前块 {project} / {block} 尚无版本快照。\n保存草稿（s）、准奏（a）或定稿（f）后会自动生成三态快照。"
            )));
            return;
        }
        let first_id = versions[0].id.clone();
        let (diff_title, diff_lines) = self.build_human_version_diff(&project, &block, &first_id);
        self.modal = Some(crate::app::Modal::BlockVersions {
            project,
            block,
            versions,
            selected: 0,
            diff_title: Some(diff_title),
            diff_lines,
        });
    }

    pub(crate) fn build_human_version_diff(
        &self,
        project: &str,
        block: &str,
        version_id: &str,
    ) -> (String, Vec<String>) {
        let translations = Translations::new(&self.config.root);
        let old_bytes = match translations.read_translation_version(project, block, version_id) {
            Ok(b) => b,
            Err(e) => return (format!("对比失败：{version_id}"), vec![e.to_string()]),
        };
        let (basis_label, changes) = match translations.compare_draft(project, block, &old_bytes) {
            Ok(c) => ("当前人工草稿", c),
            Err(_) => match translations.compare_translation(project, block, &old_bytes) {
                Ok(c) => ("当前已准奏译稿", c),
                Err(e) => return (format!("对比失败：{version_id}"), vec![e.to_string()]),
            },
        };
        let title = format!("{basis_label} 对比快照 {version_id}");
        if changes.is_empty() {
            return (title, vec!["与所选快照内容与标记完全一致。".into()]);
        }
        let mut lines = Vec::new();
        for ch in changes.iter().take(12) {
            match ch.kind {
                "changed" => {
                    lines.push(format!("[{}] 已修改：", ch.paragraph));
                    if let Some(old) = &ch.old {
                        lines.push(format!("  - {}", clip_line(old, 72)));
                    }
                    if let Some(new) = &ch.new {
                        lines.push(format!("  + {}", clip_line(new, 72)));
                    }
                }
                "added" => {
                    lines.push(format!(
                        "[{}] + {}",
                        ch.paragraph,
                        clip_line(ch.new.as_deref().unwrap_or(""), 72)
                    ));
                }
                "removed" => {
                    lines.push(format!(
                        "[{}] - {}",
                        ch.paragraph,
                        clip_line(ch.old.as_deref().unwrap_or(""), 72)
                    ));
                }
                "markup" => {
                    lines.push(format!(
                        "[{}] 仅行内标记（注音/着重/样式）有变化",
                        ch.paragraph
                    ));
                }
                other => {
                    lines.push(format!("[{}] {other}", ch.paragraph));
                }
            }
        }
        if changes.len() > 12 {
            lines.push(format!("……另余 {} 段差异", changes.len() - 12));
        }
        (title, lines)
    }

    /// `4 人工译稿` 按 `i` 打开当前项目跨章待查列表与快速登记／解决弹窗。
    pub(crate) fn open_human_issues(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let translations = Translations::new(&self.config.root);
        let list = match translations.issues(&project) {
            Ok(list) => list,
            Err(error) => {
                self.error(format!("读取跨章待查失败：{error}"));
                return;
            }
        };
        self.modal = Some(crate::app::Modal::CrossIssues {
            project,
            issues: list.issues,
            selected: 0,
        });
    }

    pub(crate) fn add_human_issue(&mut self, body: String) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let Some(para_id) = self
            .human
            .paragraphs
            .get(self.human.selected)
            .map(|p| p.id.clone())
        else {
            self.error("请先选中一个段落再登记跨章待查");
            return;
        };
        let trimmed = body.trim();
        if trimmed.is_empty() {
            self.error("待查说明不能为空");
            return;
        }
        let translations = Translations::new(&self.config.root);
        let list = match translations.issues(&project) {
            Ok(list) => list,
            Err(error) => {
                self.error(format!("读取材料指纹失败：{error}"));
                return;
            }
        };
        let input = ziyuan_app::translation::IssueInput {
            paragraph: para_id.clone(),
            related: Vec::new(),
            rule: "终端巡检待查".into(),
            body: trimmed.to_owned(),
        };
        match translations.add_issue(&project, &input, &list.fingerprint) {
            Ok(rec) => {
                self.info(format!(
                    "已登记跨章待查 #{}（锚定段 {para_id}）",
                    rec.issue_id
                ));
                self.open_human_issues();
            }
            Err(error) => self.error(format!("登记跨章待查失败：{error}")),
        }
    }

    pub(crate) fn resolve_human_issue(
        &mut self,
        project: &str,
        issue: &ziyuan_app::translation::IssueView,
    ) {
        if !issue.current {
            self.error("该条待查所涉材料已变化，请先在网页或 CLI 重新核对后再解决");
            return;
        }
        if issue.record.state == ziyuan_app::translation::IssueState::Resolved {
            self.info(format!("跨章待查 #{} 已为解决状态", issue.record.issue_id));
            return;
        }
        let translations = Translations::new(&self.config.root);
        let review = ziyuan_app::translation::IssueReview {
            version: issue.record.version,
            fingerprint: issue.fingerprint.clone(),
            state: ziyuan_app::translation::IssueState::Resolved,
            reason: "终端人工核对已解决".into(),
            recheck: false,
        };
        match translations.review_issue(project, issue.record.issue_id, &review) {
            Ok(rec) => {
                self.info(format!("跨章待查 #{} 已标为已解决", rec.issue_id));
                self.open_human_issues();
            }
            Err(error) => self.error(format!("更新跨章待查失败：{error}")),
        }
    }

    /// `4 人工译稿` 整书审校报告导出弹窗（按 `E` 打开）：先汇总只读统计，再按确认路径写出 MD / CSV。
    pub(crate) fn open_human_review_report(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let translations = Translations::new(&self.config.root);
        let statuses = self
            .session
            .translation_status(&self.config.root, &project)
            .ok();
        match translations.project_review_report(&project, statuses.as_deref()) {
            Ok(report) => {
                let s = &report.qa.summary;
                let summary_lines = vec![
                    format!(
                        "进度：总块 {} · 已译 {} · 未译 {} · 已定稿 {}",
                        s.total_blocks,
                        s.translated_blocks,
                        s.untranslated_blocks,
                        s.finalized_blocks
                    ),
                    format!(
                        "质检：无问题块 {} · 有问题块 {} · 确定性 QA {} 条（已忽略 {} 条）",
                        s.clean_blocks, s.blocks_with_issues, s.total_issues, s.ignored_issues
                    ),
                    format!(
                        "补充：跨章待查 {} 条 · 字数比例异常段 {} 条",
                        report.cross_chapter_issues.len(),
                        report.length_anomalies.len()
                    ),
                ];
                let short_id: String = project.chars().take(8).collect();
                self.modal = Some(crate::app::Modal::ReviewReportExport {
                    project,
                    title: report.title,
                    summary_lines,
                    mode: crate::app::ReviewExportMode::Markdown,
                    path: format!("review-report-{short_id}.md"),
                });
            }
            Err(error) => self.error(format!("生成审校报告预览失败：{error}")),
        }
    }

    /// 将整书审校报告（MD / CSV / CSV+BOM）安全写出到工作区内指定相对路径，拒绝控制目录、越界与覆盖。
    pub(crate) fn export_human_review_report(
        &mut self,
        project: &str,
        mode: crate::app::ReviewExportMode,
        raw_path: &str,
    ) {
        use std::io::Write;
        use std::path::{Component, Path};

        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            self.error("导出路径不能为空");
            return;
        }
        let rel = Path::new(trimmed);
        if rel.is_absolute() {
            self.error("导出路径须为工作区内的相对路径");
            return;
        }
        let mut clean_components = 0usize;
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => {
                    let s = part.to_string_lossy();
                    let lower = s.to_ascii_lowercase();
                    if lower == ".ziyuan"
                        || lower == ".git"
                        || lower == ".jj"
                        || lower == "translations"
                        || lower.starts_with(".env")
                    {
                        self.error(format!("拒绝写入控制或敏感目录：{s}"));
                        return;
                    }
                    clean_components += 1;
                }
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    self.error("导出路径不得越出当前工作区");
                    return;
                }
            }
        }
        if clean_components == 0 {
            self.error("请填写有效的导出文件名");
            return;
        }
        let target = self.config.root.join(rel);
        let mut cur = self.config.root.clone();
        for comp in rel.components() {
            if let Component::Normal(part) = comp {
                cur.push(part);
                if let Ok(meta) = std::fs::symlink_metadata(&cur)
                    && meta.file_type().is_symlink()
                {
                    self.error("拒绝经符号链接或重解析点写出审校报告");
                    return;
                }
            }
        }
        if target.exists() {
            self.error(format!(
                "目标文件已存在（{trimmed}），请换用新文件名避免覆盖"
            ));
            return;
        }

        let translations = Translations::new(&self.config.root);
        let statuses = self
            .session
            .translation_status(&self.config.root, project)
            .ok();
        let rendered = match mode {
            crate::app::ReviewExportMode::Markdown => {
                translations.render_review_report_markdown(project, statuses.as_deref())
            }
            crate::app::ReviewExportMode::Csv => {
                translations.render_review_report_csv(project, statuses.as_deref(), false)
            }
            crate::app::ReviewExportMode::CsvBom => {
                translations.render_review_report_csv(project, statuses.as_deref(), true)
            }
        };
        let content = match rendered {
            Ok(text) => text,
            Err(error) => {
                self.error(format!("生成审校报告失败：{error}"));
                return;
            }
        };
        if let Some(parent) = target.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            self.error(format!("创建导出目录失败：{error}"));
            return;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .and_then(|mut file| file.write_all(content.as_bytes()))
        {
            Ok(()) => self.info(format!(
                "已导出整书审校报告（{}）：{trimmed}（{} 字节）",
                mode.label(),
                content.len()
            )),
            Err(error) => self.error(format!("写出审校报告失败：{error}")),
        }
    }
}

fn clip_line(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim().replace('\n', " ");
    let mut out: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars {
        out.push('…');
    }
    out
}

pub(super) fn qa_code_label(code: &str) -> &str {
    match code {
        "missing_paragraph" => "缺段",
        "paragraph_id_mismatch" => "段号不符",
        "duplicate_paragraph" => "重复段号",
        "empty_translation" => "空译文",
        "untranslated" => "疑似未译",
        "number_mismatch" => "数字不一致",
        "extra_paragraph" => "多余段落",
        "duplicate_text" => "重复译文",
        "term_inconsistent" => "术语不一致",
        "source_script_leak" => "源语残留",
        "punctuation_mismatch" => "标点异常",
        "ellipsis_dash_style" => "省略号/破折号",
        "quote_nesting" => "引号嵌套",
        "cjk_spacing_anomaly" => "中排空格异常",
        "unregistered_term_variant" => "未收录专名变体",
        other => other,
    }
}
