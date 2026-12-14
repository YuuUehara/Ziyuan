//! 人工译稿终端入口。业务判断全部调用应用层，与命令行同一组方法。
use ziyuan_app::translation::{
    BatchKind, BatchRequest, BlockState, DEFAULT_BATCH_LIMIT, DraftParagraph, DraftSave,
    MAX_BATCH_LIMIT, TargetMark, Translations, VersionState, human_submit_request_id,
};
use ziyuan_storage::{LockScope, Workspace};

use crate::App;

#[derive(Clone)]
pub(crate) struct HumanParagraph {
    pub id: String,
    pub source: String,
    pub text: String,
    pub marks: Vec<TargetMark>,
}

#[derive(Default)]
pub(crate) struct HumanPanel {
    pub projects: Vec<String>,
    pub project: usize,
    pub blocks: Vec<String>,
    pub block: usize,
    pub paragraphs: Vec<HumanParagraph>,
    pub selected: usize,
    pub revision: Option<String>,
    pub basis: Option<ziyuan_core::DraftBasis>,
    loaded: bool,
}

impl App {
    pub(crate) fn ensure_human(&mut self) {
        if !self.human.loaded {
            self.reload_human();
        }
    }

    pub(crate) fn reload_human(&mut self) {
        let root = self.config.root.clone();
        let translations = Translations::new(&root);
        let projects = match translations.texts().list() {
            Ok(projects) => projects.into_iter().map(|project| project.id).collect(),
            Err(error) => {
                self.error(error.to_string());
                self.human.projects.clear();
                self.human.loaded = true;
                return;
            }
        };
        self.human.projects = projects;
        if self.human.project >= self.human.projects.len() {
            self.human.project = 0;
        }
        self.human.loaded = true;
        self.load_human_block();
    }

    pub(crate) fn load_human_block(&mut self) {
        let Some(project) = self.human.projects.get(self.human.project).cloned() else {
            self.human.blocks.clear();
            self.human.paragraphs.clear();
            self.human.revision = None;
            self.human.basis = None;
            return;
        };
        let translations = Translations::new(&self.config.root);
        let stored = match translations.project(&project) {
            Ok(project) => project,
            Err(error) => {
                self.error(error.to_string());
                return;
            }
        };
        self.human.blocks = stored
            .chapters
            .iter()
            .flat_map(|chapter| chapter.blocks.iter().map(|block| block.block_id.clone()))
            .collect();
        if self.human.block >= self.human.blocks.len() {
            self.human.block = 0;
        }
        let Some(block) = self.human.blocks.get(self.human.block).cloned() else {
            self.human.paragraphs.clear();
            return;
        };
        let source = stored
            .chapters
            .iter()
            .flat_map(|chapter| chapter.blocks.iter())
            .find(|item| item.block_id == block);
        let Some(source) = source else {
            self.error("找不到这一块");
            return;
        };
        let view = match translations.peek_human_draft(&project, &block) {
            Ok(view) => view,
            Err(error) => {
                self.error(error.to_string());
                return;
            }
        };
        self.human.basis = Some(view.basis);
        self.human.revision = view.draft.as_ref().map(|draft| draft.revision.clone());
        self.human.paragraphs = source
            .paragraphs
            .iter()
            .map(|paragraph| {
                let saved = view
                    .draft
                    .as_ref()
                    .and_then(|draft| draft.paragraphs.iter().find(|item| item.id == paragraph.id));
                HumanParagraph {
                    id: paragraph.id.clone(),
                    source: paragraph.text.clone(),
                    text: saved.map(|item| item.text.clone()).unwrap_or_default(),
                    marks: saved.map(|item| item.marks.clone()).unwrap_or_default(),
                }
            })
            .collect();
        if self.human.selected >= self.human.paragraphs.len() {
            self.human.selected = 0;
        }
    }

    pub(crate) fn shift_human_project(&mut self, delta: isize) {
        if self.human.projects.is_empty() {
            return;
        }
        self.human.project = shift(self.human.project, self.human.projects.len(), delta);
        self.human.block = 0;
        self.load_human_block();
    }

    pub(crate) fn shift_human_block(&mut self, delta: isize) {
        if self.human.blocks.is_empty() {
            return;
        }
        self.human.block = shift(self.human.block, self.human.blocks.len(), delta);
        self.load_human_block();
    }

    pub(crate) fn set_human_paragraph(&mut self, text: String) {
        let Some(paragraph) = self.human.paragraphs.get_mut(self.human.selected) else {
            return;
        };
        if paragraph.text != text {
            paragraph.text = text;
            paragraph.marks.clear();
        }
    }

    pub(crate) fn save_human(&mut self) {
        let Some(project) = self.current_human_project() else {
            self.error("尚无文本项目");
            return;
        };
        let Some(block) = self.current_human_block() else {
            self.error("这一项目还没有块");
            return;
        };
        let Some(basis) = self.human.basis.clone() else {
            self.error("还没有读到这一块，请按 r 重新读取");
            return;
        };
        let request_id = match fresh_save_id() {
            Ok(id) => id,
            Err(error) => {
                self.error(error);
                return;
            }
        };
        let save = DraftSave {
            request_id,
            expected_revision: self.human.revision.clone(),
            basis,
            paragraphs: self
                .human
                .paragraphs
                .iter()
                .map(|paragraph| DraftParagraph {
                    id: paragraph.id.clone(),
                    text: paragraph.text.clone(),
                    marks: paragraph.marks.clone(),
                })
                .collect(),
        };
        match Translations::new(&self.config.root).save_human_draft(&project, &block, &save) {
            Ok(receipt) => {
                self.info(format!(
                    "已保存人工草稿：{project} / {block}（修订号 {}）。下一步按 u 送审",
                    receipt.revision
                ));
                self.load_human_block();
            }
            Err(error) => self.error(error.to_string()),
        }
    }

    pub(crate) fn submit_human(&mut self) {
        let Some((project, block)) = self.human_target() else {
            return;
        };
        let root = self.config.root.clone();
        let outcome = (|| {
            let translations = Translations::new(&root);
            let view = translations.peek_human_draft(&project, &block)?;
            let draft = view.draft.ok_or_else(|| {
                ziyuan_app::translation::TranslationError::Invalid(
                    "尚无人工草稿，请先按 s 保存".into(),
                )
            })?;
            let request_id = human_submit_request_id(&draft.revision);
            let binding = translations.prepare_human_submission(
                &project,
                &block,
                &request_id,
                &request_id,
                &draft.revision,
            )?;
            let workspace =
                Workspace::open(&root).map_err(|error| invalid_text(error.to_string()))?;
            let mut guard = workspace
                .lock(LockScope::Workspace)
                .map_err(|error| invalid_text(error.to_string()))?;
            guard
                .upgrade_write_protocol()
                .map_err(|error| invalid_text(error.to_string()))?;
            translations
                .texts()
                .upgrade_project_protocol(&project, &guard)
                .map_err(|error| invalid_text(error.to_string()))?;
            let published = translations.publish_human_binding(&guard, &binding)?;
            Ok::<_, ziyuan_app::translation::TranslationError>(published)
        })();
        match outcome {
            Ok(true) => self.info(format!("已送审：{project} / {block}。下一步按 a 准奏")),
            Ok(false) => self.info(format!(
                "这次送审此前已入簿，未重复追加：{project} / {block}"
            )),
            Err(error) => self.error(error.to_string()),
        }
        self.reload();
        self.load_human_block();
    }

    pub(crate) fn approve_human(&mut self) {
        self.finish_human(true);
    }

    pub(crate) fn finalize_human(&mut self) {
        self.finish_human(false);
    }

    fn finish_human(&mut self, approve: bool) {
        let Some((project, block)) = self.human_target() else {
            return;
        };
        let root = self.config.root.clone();
        let outcome = (|| {
            let translations = Translations::new(&root);
            let workspace =
                Workspace::open(&root).map_err(|error| invalid_text(error.to_string()))?;
            let mut guard = workspace
                .lock(LockScope::Workspace)
                .map_err(|error| invalid_text(error.to_string()))?;
            guard
                .upgrade_write_protocol()
                .map_err(|error| invalid_text(error.to_string()))?;
            translations
                .texts()
                .upgrade_project_protocol(&project, &guard)
                .map_err(|error| invalid_text(error.to_string()))?;
            let changed = if approve {
                translations.approve_human_submission(&mut guard, &project, &block)?
            } else {
                translations.finalize_human_translation(&guard, &project, &block)?
            };
            let _ = translations.auto_snapshot(
                &project,
                &block,
                if approve {
                    VersionState::Approved
                } else {
                    VersionState::Finalized
                },
            );
            Ok::<_, ziyuan_app::translation::TranslationError>(changed)
        })();
        match (approve, outcome) {
            (true, Ok(true)) => self.info(format!(
                "已准奏并落盘：{project} / {block}。下一步按 f 定稿"
            )),
            (true, Ok(false)) => self.info(format!(
                "这次准奏此前已入簿并落盘，未重复追加：{project} / {block}"
            )),
            (false, Ok(true)) => self.info(format!("已定稿：{project} / {block}")),
            (false, Ok(false)) => self.info(format!(
                "这次定稿此前已入簿，未重复追加：{project} / {block}"
            )),
            (_, Err(error)) => self.error(error.to_string()),
        }
        self.reload();
        self.load_human_block();
    }

    pub(crate) fn apply_human(&mut self) {
        let Some((project, block)) = self.human_target() else {
            return;
        };
        match Translations::new(&self.config.root).apply_human_target(&project, &block) {
            Ok(approval) => self.info(format!(
                "准奏时已落盘，本命令只作核对、未写任何文件：{project} / {block}（准奏 {approval}）。下一步按 f 定稿"
            )),
            Err(error) => self.error(error.to_string()),
        }
    }

    /// 翰林院译书项目概览（供全局 `B` 键弹窗查看，不写盘、不入事件簿）。
    pub(crate) fn translation_overview_report(&self) -> String {
        let translations = Translations::new(&self.config.root);
        let projects = match translations.texts().list() {
            Ok(list) => list,
            Err(error) => return format!("翰林院译书概览读取失败：{error}"),
        };
        if projects.is_empty() {
            return "翰林院译书概览\n\n当前项目下尚未建立译书项目。\n可用 `ziyuan text init --title <书名> --language <ja|en|ko|fr|de|ru|es|it> --source <来源> --rights <声明>` 建立，或按 4 切至译稿页查看。".into();
        }
        let mut out = format!("翰林院译书概览　共 {} 个译书项目\n", projects.len());
        for project in projects {
            let chapters = project.chapters.len();
            let blocks = project
                .chapters
                .iter()
                .map(|c| c.blocks.len())
                .sum::<usize>();
            let mut finalized = 0usize;
            let mut approved = 0usize;
            let mut pending = 0usize;
            let mut stale = 0usize;
            let mut not_started = 0usize;
            let mut other = 0usize;
            let statuses = self
                .session
                .translation_status(&self.config.root, &project.id)
                .ok();
            if let Some(statuses) = statuses.as_deref() {
                for item in statuses {
                    match item.state {
                        BlockState::Finalized { .. } | BlockState::HumanFinalized { .. } => {
                            finalized += 1
                        }
                        BlockState::Applied { .. }
                        | BlockState::AwaitingYulan { .. }
                        | BlockState::HumanApproved { .. } => approved += 1,
                        BlockState::Running { .. } | BlockState::AwaitingApproval { .. } => {
                            pending += 1
                        }
                        BlockState::Stale { .. } | BlockState::HumanStale { .. } => stale += 1,
                        BlockState::NotStarted => not_started += 1,
                        BlockState::Failed { .. }
                        | BlockState::Cancelled { .. }
                        | BlockState::Uncertain { .. } => other += 1,
                    }
                }
            }
            out.push_str(&format!(
                "\n• 《{}》（{} · {}）  {} 章 / {} 块\n  已定稿 {finalized} · 已准奏/待御览 {approved} · 进行中/待准奏 {pending} · 失效 {stale} · 未开始 {not_started}",
                project.metadata.title,
                project.id,
                project.metadata.source_language,
                chapters,
                blocks
            ));
            if other > 0 {
                out.push_str(&format!(" · 失败/撤销 {other}"));
            }
            if let Ok(qa) = translations.project_qa_report(&project.id, statuses.as_deref()) {
                let ignored_note = if qa.summary.ignored_issues > 0 {
                    format!("，已忽略 {} 处", qa.summary.ignored_issues)
                } else {
                    String::new()
                };
                if qa.summary.translated_blocks == 0 {
                    out.push_str("\n  质检：尚无已译块");
                } else if qa.summary.total_issues == 0 {
                    out.push_str(&format!(
                        "\n  质检：已核对 {} 块，未发现确定性问题{ignored_note}（不代表语义正确）",
                        qa.summary.checked_blocks
                    ));
                } else {
                    let mut top_codes: Vec<(&String, &usize)> = qa.by_code.iter().collect();
                    top_codes.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                    let breakdown = top_codes
                        .into_iter()
                        .take(3)
                        .map(|(code, count)| format!("{} {count}", qa_code_label(code)))
                        .collect::<Vec<_>>()
                        .join("、");
                    out.push_str(&format!(
                        "\n  质检：已核对 {} 块，发现 {} 处问题（{} 块：{}）{ignored_note}",
                        qa.summary.checked_blocks,
                        qa.summary.total_issues,
                        qa.summary.blocks_with_issues,
                        breakdown
                    ));
                }
            }
            if let Ok(usage) = self.session.translation_usage(&project.id, |m| {
                self.config.backend.price(m).map(|p| (p, "内置参考价"))
            }) && usage.totals.tasks > 0
            {
                let recorded = match usage.totals.recorded_usage {
                    Some(u) => format!("输入 {} / 输出 {}", u.input, u.output),
                    None => "用量未知".to_owned(),
                };
                let unknown_note = if usage.totals.tasks_without_execution_usage > 0 {
                    format!(
                        "（{} 件未报用量）",
                        usage.totals.tasks_without_execution_usage
                    )
                } else {
                    String::new()
                };
                let stages: Vec<String> = usage
                    .stages
                    .iter()
                    .filter(|s| s.totals.tasks > 0)
                    .map(|s| format!("{} {}件", s.kind.label(), s.totals.tasks))
                    .collect();
                let stage_note = if stages.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", stages.join(" / "))
                };
                out.push_str(&format!(
                    "\n  度支：{} 件关联诏令 · {recorded}{unknown_note}{stage_note}",
                    usage.totals.tasks
                ));
            }
            out.push('\n');
        }
        out.push_str("\n按 4 切至「译稿」页可逐段编辑、送审、准奏与定稿。");
        out
    }

    pub(crate) fn current_human_project(&self) -> Option<String> {
        self.human.projects.get(self.human.project).cloned()
    }

    pub(crate) fn current_human_block(&self) -> Option<String> {
        self.human.blocks.get(self.human.block).cloned()
    }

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

    fn human_target(&mut self) -> Option<(String, String)> {
        let project = self.current_human_project();
        let block = self.current_human_block();
        match (project, block) {
            (Some(project), Some(block)) => Some((project, block)),
            _ => {
                self.error("请先选择项目和块");
                None
            }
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

fn shift(index: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    let next = index as isize + delta;
    if next < 0 {
        len - 1
    } else if next as usize >= len {
        0
    } else {
        next as usize
    }
}

fn invalid_text(message: String) -> ziyuan_app::translation::TranslationError {
    ziyuan_app::translation::TranslationError::Invalid(message)
}

fn fresh_save_id() -> Result<String, String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 16];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "无法生成保存编号".to_owned())?;
    let mut id = String::from("tui-save-");
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

fn qa_code_label(code: &str) -> &str {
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
