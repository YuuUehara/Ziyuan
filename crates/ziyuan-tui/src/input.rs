//! 按键处理：各标签页与弹窗的按键、输入与选择。

mod modals;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ziyuan_app::{
    HunkVerdict, diagnose_workspace, draft_follow_up, draft_plan_execution, draft_resume_failed,
    draft_revision, duzhi_report, kaocheng_report, parse_hunk_reviews, total_hunks,
};
use ziyuan_core::{Department, GovernanceMode, Verdict};
use ziyuan_governance::TaskStatus;
use ziyuan_runtime::Outcome;
use ziyuan_runtime::tools::temp_cleanup::Problem;

use crate::App;
use crate::app::{
    ChooseKind, ConfirmKind, DiffView, InputKind, Message, Modal, TABS, Tab, text_input,
};
use modals::default_subordinate;

/// 清理诊断的条数后缀；没有诊断时是空串。
///
/// 全屏画面里往 stderr 写一行会被下一次重绘抹掉，所以诊断的**条数**进状态栏那一行
/// （它随画面一起重绘，留得住）；路径与原因仍只在 `ziyuan text recovery temps` 这类
/// 显式入口的完整报告里给出。
fn cleanup_note(problems: &[Problem]) -> String {
    match problems.len() {
        0 => String::new(),
        count => format!("（{count} 项临时文件未能清理）"),
    }
}

/// 成功提示加清理后缀：写入成功与“清理跳过了几项”是两件事，同一行一起说清。
pub(crate) fn apply_note(message: String, problems: &[Problem]) -> String {
    format!("{message}{}", cleanup_note(problems))
}

fn format_duration_ms(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1_000.0)
    } else {
        let mins = ms / 60_000;
        let secs = (ms % 60_000) as f64 / 1_000.0;
        format!("{mins}m{secs:.1}s")
    }
}

fn append_live_line(buf: &mut String, line: &str) {
    if !buf.is_empty() && !buf.ends_with('\n') {
        buf.push('\n');
    }
    buf.push_str(line);
    buf.push('\n');
}

impl App {
    pub fn handle(&mut self, message: Message) {
        match message {
            Message::Input(Event::Key(key)) if key.kind == KeyEventKind::Press => self.key(key),
            Message::Input(_) => {}
            Message::Assigned(_) => self.reload(),
            Message::Text(task, text) => self.live.entry(task).or_default().push_str(&text),
            Message::ToolStarted {
                task,
                step,
                tool,
                summary,
            } => {
                let label = if summary.is_empty() {
                    format!("[第 {step} 步] {tool}")
                } else {
                    format!("[第 {step} 步] {tool} {summary}")
                };
                let line = if summary.is_empty() {
                    format!("[第 {step} 步] ▸ {tool}…")
                } else {
                    format!("[第 {step} 步] ▸ {tool} {summary}…")
                };
                append_live_line(self.live.entry(task).or_default(), &line);
                self.active_tool.insert(task, label);
            }
            Message::ToolFinished {
                task,
                step,
                tool,
                ok,
                duration_ms,
            } => {
                let mark = if ok { "✓" } else { "✗" };
                let dur = format_duration_ms(duration_ms);
                let line = format!("[第 {step} 步] {mark} {tool} ({dur})");
                append_live_line(self.live.entry(task).or_default(), &line);
                self.active_tool.remove(&task);
            }
            Message::Finished { task, outcome } => {
                self.live.remove(&task);
                self.active_tool.remove(&task);
                self.reload();
                match outcome {
                    Outcome::Completed(_) => self.info(format!("诏令 #{} 已回奏", task.0)),
                    Outcome::Failed(reason) => {
                        self.error(format!("诏令 #{} 失败：{reason}", task.0))
                    }
                    Outcome::Cancelled => self.info(format!("诏令 #{} 已撤销", task.0)),
                    Outcome::NotStarted => {}
                }
            }
            Message::Split(task, result) => {
                self.reload();
                match result {
                    Ok(n) => self.info(format!("诏令 #{} 已分办为 {n} 件（按 r 执行）", task.0)),
                    Err(e) => self.error(format!("分办失败：{e}")),
                }
            }
            Message::Drafted(task, result) => {
                self.reload();
                match result {
                    Ok(worker) => {
                        let name = self.court().agent(worker).map_or("?", |a| a.name.as_str());
                        let message =
                            format!("诏令 #{} 票拟：拟派 {name}（按 b 批红、e 改票）", task.0);
                        self.info(message);
                    }
                    Err(e) => self.error(format!("票拟失败：{e}")),
                }
            }
            Message::Speech(task, line) => {
                if let Some(speeches) = self.debating.get_mut(&task) {
                    speeches.push(line);
                }
            }
            Message::Debated(task, result) => {
                self.debating.remove(&task);
                self.reload();
                match result {
                    Ok(None) => self.info(format!("诏令 #{} 廷议毕，纪要已记入事件簿", task.0)),
                    Ok(Some(reason)) => self.error(format!("廷议中止：{reason}；已有发言照记")),
                    Err(e) => self.error(format!("廷议失败：{e}")),
                }
            }
            Message::Examined(agent, result) => {
                self.reload();
                match result {
                    Ok(scores) => {
                        self.info(format!("礼部判卷 #{}：{}", agent.0, scores.join("，")))
                    }
                    Err(e) => self.error(format!("科举未成：{e}")),
                }
            }
            Message::Nominated(office, result) => {
                self.reload();
                match result {
                    Ok(note) => {
                        self.info(format!("廷推{}毕，按 p 任命或 L 枚卜", office.label()));
                        self.modal = Some(Modal::Notice(note));
                    }
                    Err(e) => self.error(format!("廷推未成：{e}")),
                }
            }
            Message::Censured(task, result) => {
                self.reload();
                match result {
                    Ok(label) => self.info(format!("诏令 #{} 都察院{label}", task.0)),
                    Err(e) => self.error(format!("复核失败：{e}")),
                }
            }
            Message::Rechecked(task, result) => {
                self.reload();
                match result {
                    Ok((cleared, upheld)) => self.info(format!(
                        "诏令 #{} 复勘毕：误报 {cleared} 处，维持 {upheld} 处（按 X 平反误报）",
                        task.0
                    )),
                    Err(e) => self.error(format!("复勘失败：{e}")),
                }
            }
            Message::RunDone(error) => {
                self.run = None;
                self.live.clear();
                self.active_tool.clear();
                self.reload();
                match error {
                    Some(e) => self.error(format!("执行出错：{e}")),
                    None if self.court().open_tasks().is_empty() => self.info("诏令已全部结束"),
                    None => self.info("已停止；未开始的诏令仍在队列中"),
                }
            }
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.modal.is_some() {
            self.modal_key(key);
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.modal = Some(Modal::Help { scroll: 0 }),
            KeyCode::Tab | KeyCode::Right => self.switch_tab(1),
            KeyCode::BackTab | KeyCode::Left => self.switch_tab(TABS.len() - 1),
            KeyCode::Char(c @ '1'..='4') => {
                self.tab = TABS[c as usize - '1' as usize].0;
                if self.tab == Tab::Human {
                    self.ensure_human();
                }
            }
            _ if self.tab == Tab::Human => self.human_key(key),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(5),
            KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(5),
            KeyCode::Char('r') => self.start_run(),
            KeyCode::Char('s') => self.stop_run(),
            KeyCode::Char('D') => {
                let on = !self.court().in_retreat();
                let done = if on {
                    "陛下移居西苑修道"
                } else {
                    "陛下回朝亲政"
                };
                if let Some(note) = self.mutate(|s| s.retreat(on), |_| done.into()) {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            KeyCode::Char('M') => {
                self.modal = Some(Modal::Doctor(diagnose_workspace(&self.config.root)));
            }
            KeyCode::Char('K') => {
                self.modal = Some(Modal::Notice(kaocheng_report(self.court())));
            }
            KeyCode::Char('H') => {
                let backend = &self.config.backend;
                let report =
                    duzhi_report(self.court(), self.model.as_deref(), |m| backend.price(m));
                self.modal = Some(Modal::Notice(report));
            }
            KeyCode::Char('B') => {
                self.modal = Some(Modal::Notice(self.translation_overview_report()));
            }
            KeyCode::Char('g') => {
                let selected = GovernanceMode::ALL
                    .iter()
                    .position(|&m| m == self.court().mode())
                    .unwrap_or(0);
                self.modal = Some(Modal::Choose {
                    kind: ChooseKind::Reform,
                    selected,
                });
            }
            KeyCode::Char('R') => {
                self.modal = Some(text_input(InputKind::Records, String::new(), 0));
            }
            KeyCode::Char('/') if self.tab == Tab::Edicts => {
                self.modal = Some(text_input(
                    InputKind::FilterEdicts,
                    self.edict_filter.clone(),
                    0,
                ));
            }
            KeyCode::Esc if self.tab == Tab::Edicts && !self.edict_filter.is_empty() => {
                self.set_edict_filter(String::new());
                self.info("已清除诏令筛选");
            }
            KeyCode::Char('T') if self.tab == Tab::Edicts => {
                self.modal = Some(Modal::Choose {
                    kind: ChooseKind::Template,
                    selected: 0,
                });
            }
            KeyCode::Char('n') => {
                let kind = match self.tab {
                    Tab::Officials => InputKind::Recruit,
                    _ => InputKind::Edict,
                };
                let works = Department::ALL.iter().position(|&d| d == Department::Works);
                self.modal = Some(text_input(kind, String::new(), works.unwrap_or(0)));
            }
            code => match self.tab {
                Tab::Edicts => self.edict_key(code),
                Tab::Officials => self.official_key(code),
                Tab::History | Tab::Human => {}
            },
        }
    }

    /// 改动显示：内置 → delta → delta 并排 → 内置；找不到 git-delta 时留在内置。
    pub(crate) fn cycle_diff_view(&mut self) {
        let next = match self.diff_view {
            DiffView::Builtin => DiffView::Delta,
            DiffView::Delta => DiffView::DeltaSide,
            DiffView::DeltaSide => DiffView::Builtin,
        };
        if next != DiffView::Builtin && ziyuan_app::delta().is_none() {
            self.status = Some((
                "未找到可用的 git-delta：设 ZIYUAN_DELTA 为其可执行文件路径".into(),
                true,
            ));
            return;
        }
        self.diff_view = next;
        let label = match next {
            DiffView::Builtin => "改动以内置预览显示",
            DiffView::Delta => "改动经 git-delta 显示",
            DiffView::DeltaSide => "改动经 git-delta 左右并排显示",
        };
        self.status = Some((label.into(), false));
    }

    pub(crate) fn edict_key(&mut self, code: KeyCode) {
        let Some(task) = self.selected_task else {
            return;
        };
        match code {
            KeyCode::Char('c') => {
                self.mutate(|s| s.cancel(task), |_| format!("诏令 #{} 已撤销", task.0));
            }
            KeyCode::Char('t') => self.start_draft(task),
            KeyCode::Char('U') => {
                self.mutate(
                    |s| s.expedite(task),
                    |_| format!("诏令 #{} 八百里加急：插队先行，时限加倍", task.0),
                );
            }
            KeyCode::Char('i') => self.start_censor(task),
            KeyCode::Char('V') => {
                let Some(entry) = self.court().task(task) else {
                    return;
                };
                match draft_revision(entry, &self.config.root) {
                    Ok(draft) => {
                        let works = Department::ALL
                            .iter()
                            .position(|&d| d == Department::Works)
                            .unwrap_or(0);
                        let tools = if draft.run_tests {
                            "read_file,search_code,write_file,run_tests"
                        } else {
                            "read_file,search_code,write_file"
                        };
                        let censor_flagged: Vec<u32> = entry
                            .censure
                            .as_ref()
                            .zip(entry.changes.as_ref())
                            .map(|(censure, changes)| {
                                parse_hunk_reviews(&censure.note, total_hunks(&changes.files))
                                    .into_iter()
                                    .filter(|(_, r)| {
                                        matches!(r.verdict, HunkVerdict::Reject | HunkVerdict::Warn)
                                    })
                                    .map(|(n, _)| n)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let mut parts = Vec::new();
                        if !draft.rejected_hunks.is_empty() {
                            let list = draft
                                .rejected_hunks
                                .iter()
                                .map(u32::to_string)
                                .collect::<Vec<_>>()
                                .join("、");
                            parts.push(format!("被驳回第 {list} 段"));
                        }
                        if !censor_flagged.is_empty() {
                            let list = censor_flagged
                                .iter()
                                .map(u32::to_string)
                                .collect::<Vec<_>>()
                                .join("、");
                            parts.push(format!("都察院批注第 {list} 段"));
                        }
                        if !parts.is_empty() {
                            self.info(format!(
                                "将附带上轮{}意见与 diff（输入修订指示）",
                                parts.join("及")
                            ));
                        }
                        self.modal = Some(Modal::Input {
                            kind: InputKind::Revise(task),
                            text: String::new(),
                            department: works,
                            scope: draft.scope.join(","),
                            tools: tools.into(),
                            field: 0,
                        });
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            KeyCode::Char('Q') => {
                let Some(entry) = self.court().task(task) else {
                    return;
                };
                match draft_follow_up(entry, &self.config.root) {
                    Ok(draft) => {
                        let dept_idx = Department::ALL
                            .iter()
                            .position(|&d| d == draft.department)
                            .unwrap_or(0);
                        self.modal = Some(Modal::Input {
                            kind: InputKind::FollowUp(task),
                            text: String::new(),
                            department: dept_idx,
                            scope: draft.scope.join(","),
                            tools: "read_file,search_code（只读固定）".into(),
                            field: 0,
                        });
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            KeyCode::Char('C') => {
                let Some(entry) = self.court().task(task) else {
                    return;
                };
                match draft_resume_failed(entry, &self.config.root) {
                    Ok(draft) => {
                        let dept_idx = Department::ALL
                            .iter()
                            .position(|&d| d == draft.department)
                            .unwrap_or(0);
                        let caps: Vec<&str> = draft.capabilities.iter().map(|c| c.code()).collect();
                        self.modal = Some(Modal::Input {
                            kind: InputKind::ResumeFailed(task),
                            text: String::new(),
                            department: dept_idx,
                            scope: draft.scope.join(","),
                            tools: caps.join(","),
                            field: 0,
                        });
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            KeyCode::Char('P') => {
                let Some(entry) = self.court().task(task) else {
                    return;
                };
                match draft_plan_execution(entry, &self.config.root) {
                    Ok(draft) => {
                        let works = Department::ALL
                            .iter()
                            .position(|&d| d == Department::Works)
                            .unwrap_or(0);
                        if draft.fallback_scope {
                            self.info(format!(
                                "未识别出具体路径，暂沿用原范围：{}（可编辑收窄）",
                                draft.scope.join("、")
                            ));
                        } else if !draft.new_paths.is_empty() {
                            self.info(format!(
                                "拟新建文件 {} 已收拢至父目录：{}",
                                draft.new_paths.join("、"),
                                draft.scope.join("、")
                            ));
                        }
                        self.modal = Some(Modal::Input {
                            kind: InputKind::FromPlan(task),
                            text: String::new(),
                            department: works,
                            scope: draft.scope.join(","),
                            tools: "read_file,search_code,write_file,run_tests".into(),
                            field: 0,
                        });
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            KeyCode::Char('x') => self.start_recheck(task),
            KeyCode::Char('X') => {
                // 不指定序号：平反刑部复勘判为误报的各处；规则在治理层。
                if let Some(note) = self.mutate(
                    |s| s.acquit(task, None),
                    |(done, _)| format!("诏令 #{} 平反 {} 处", task.0, done.len()),
                ) {
                    self.modal = Some(Modal::Notice(note.1.to_owned()));
                }
            }
            KeyCode::Char('f') => self.start_split(task),
            KeyCode::Char('F') => self.start_split_with_options(task, true),
            KeyCode::Char('A') => {
                let parent = self
                    .court()
                    .task(task)
                    .and_then(|t| t.parent)
                    .unwrap_or(task);
                let Some(parent_entry) = self.court().task(parent) else {
                    return;
                };
                if parent_entry.split.is_none() {
                    self.error("该诏令尚未分办，请先按 f 或 F 分办后再追加子诏令");
                    return;
                }
                if matches!(
                    parent_entry.status,
                    TaskStatus::Completed { .. }
                        | TaskStatus::Failed { .. }
                        | TaskStatus::Cancelled
                ) {
                    self.error(format!("原诏令 #{} 已结束，不能再追加子诏令", parent.0));
                    return;
                }
                let dept = parent_entry.edict.department;
                let default_worker = default_subordinate(self.court(), dept)
                    .map(|id| id.0.to_string())
                    .unwrap_or_default();
                self.modal = Some(Modal::Input {
                    kind: InputKind::DagAdd(parent),
                    text: String::new(),
                    department: 0,
                    scope: default_worker,
                    tools: String::new(),
                    field: 0,
                });
            }
            KeyCode::Char('E') => {
                let Some(entry) = self.court().task(task) else {
                    return;
                };
                if entry.parent.is_none() {
                    self.error("只有已分办出的子诏令可修改前置依赖");
                    return;
                }
                if entry.status != TaskStatus::Pending {
                    self.error(format!(
                        "子诏令 #{} 非待办状态，仅未开办的子诏令可修改前置依赖",
                        task.0
                    ));
                    return;
                }
                let current_deps = entry
                    .dag
                    .as_ref()
                    .map(|d| {
                        d.dependencies
                            .iter()
                            .map(|id| id.0.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default();
                self.modal = Some(text_input(InputKind::DagDeps(task), current_deps, 0));
            }
            KeyCode::Char('v') => self.start_debate(task),
            KeyCode::Char('z') => self.cycle_diff_view(),
            KeyCode::Char('Z') => match self.session.preview_revert(task, &self.config.root) {
                Ok(report) => self.modal = Some(Modal::Revert(report)),
                Err(e) => self.error(e.to_string()),
            },
            KeyCode::Char('w') => {
                let root = self.config.root.clone();
                self.mutate(
                    |s| s.apply_changes(task, &root, Vec::new()),
                    |problems| {
                        // 清理诊断进状态栏：全屏画面里写 stderr 会被下一次重绘抹掉，
                        // 也不能就这样丢掉——自动入口必须说明这一轮跳过了几项。
                        apply_note(format!("诏令 #{} 准奏，改动已写入项目", task.0), problems)
                    },
                );
            }
            KeyCode::Char('m') => {
                let root = self.config.root.clone();
                // 落盘成功后提交；提交失败只报告，改动仍已落盘。
                if let Some(problems) = self.mutate(
                    |s| s.apply_changes(task, &root, Vec::new()),
                    |_| String::new(),
                ) {
                    let note = cleanup_note(&problems);
                    match self.session.commit_applied(task, &root) {
                        Ok(made) => self.info(format!(
                            "诏令 #{} 准奏，改动已写入项目，记为 {} 提交 {}{note}",
                            task.0, made.vcs, made.id
                        )),
                        Err(e) => self.error(format!(
                            "诏令 #{} 已准奏落盘，但未能提交：{e}{note}",
                            task.0
                        )),
                    }
                }
            }
            KeyCode::Char('W') => {
                self.modal = Some(text_input(InputKind::Skip(task), String::new(), 0));
            }
            KeyCode::Char('u') => {
                self.mutate(
                    |s| s.discard_changes(task),
                    |_| format!("诏令 #{} 的改动已驳回", task.0),
                );
            }
            KeyCode::Char('e') => {
                self.modal = Some(Modal::Choose {
                    kind: ChooseKind::Redraft(task),
                    selected: 0,
                })
            }
            KeyCode::Char('b') => {
                self.mutate(
                    |s| s.approve(task),
                    |_| format!("诏令 #{} 已批红（按 r 执行）", task.0),
                );
            }
            KeyCode::Char('a' | 'd') => {
                let verdict = if code == KeyCode::Char('a') {
                    Verdict::Accepted
                } else {
                    Verdict::Rejected
                };
                self.modal = Some(text_input(
                    InputKind::Review(task, verdict),
                    String::new(),
                    0,
                ));
            }
            _ => {}
        }
    }

    pub(crate) fn official_key(&mut self, code: KeyCode) {
        let Some(agent) = self
            .court()
            .agents()
            .nth(self.selected_official)
            .map(|a| a.id)
        else {
            return;
        };
        match code {
            KeyCode::Char('p') => {
                self.modal = Some(Modal::Choose {
                    kind: ChooseKind::Appoint(agent),
                    selected: 0,
                })
            }
            KeyCode::Char('x') => self.modal = Some(Modal::Confirm(ConfirmKind::Purge(agent))),
            KeyCode::Char('c') => self.modal = Some(Modal::Confirm(ConfirmKind::Cane(agent))),
            KeyCode::Char('P') => {
                if let Some(note) =
                    self.mutate(|s| s.pardon(agent), |_| format!("官员 #{} 蒙宽宥", agent.0))
                {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            KeyCode::Char(c @ ('N' | 'L')) => {
                let kind = if c == 'N' {
                    ChooseKind::Nominate
                } else {
                    ChooseKind::Lots
                };
                if self.options(kind).is_empty() {
                    self.error(if c == 'N' {
                        "无可廷推的官职：须有出缺之职，且吏部尚书在任"
                    } else {
                        "尚无廷推，无从枚卜：先按 N 廷推"
                    });
                } else {
                    self.modal = Some(Modal::Choose { kind, selected: 0 });
                }
            }
            KeyCode::Char('e') => self.start_exam(agent),
            KeyCode::Char('m') => {
                let court = self.court();
                let text = format!(
                    "{} {} {}",
                    court.agent(agent).map_or("", |a| a.name.as_str()),
                    court.courtesy_name(agent),
                    court.art_name(agent)
                );
                self.modal = Some(text_input(InputKind::Rename(agent), text, 0));
            }
            KeyCode::Char('d') => {
                self.mutate(
                    |s| s.dismiss(agent),
                    |_| format!("官员 #{} 已罢免现职", agent.0),
                );
            }
            _ => {}
        }
    }

    pub(crate) fn human_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('[') => self.shift_human_project(-1),
            KeyCode::Char(']') => self.shift_human_project(1),
            KeyCode::Char(',') => self.shift_human_block(-1),
            KeyCode::Char('.') => self.shift_human_block(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Enter => {
                let text = self
                    .human
                    .paragraphs
                    .get(self.human.selected)
                    .map(|paragraph| paragraph.text.clone())
                    .unwrap_or_default();
                self.modal = Some(text_input(InputKind::HumanEdit, text, 0));
            }
            KeyCode::Char('s') => self.save_human(),
            KeyCode::Char('u') => self.confirm_human(ConfirmKind::HumanSubmit {
                project: self.current_human_project().unwrap_or_default(),
                block: self.current_human_block().unwrap_or_default(),
            }),
            KeyCode::Char('a') => self.confirm_human(ConfirmKind::HumanApprove {
                project: self.current_human_project().unwrap_or_default(),
                block: self.current_human_block().unwrap_or_default(),
            }),
            KeyCode::Char('f') => self.confirm_human(ConfirmKind::HumanFinalize {
                project: self.current_human_project().unwrap_or_default(),
                block: self.current_human_block().unwrap_or_default(),
            }),
            KeyCode::Char('p') => self.apply_human(),
            KeyCode::Char('g') => self.open_human_glossary(),
            KeyCode::Char('Q') => self.open_human_qa_jump(),
            KeyCode::Char('b') => self.open_human_batch_preview(),
            KeyCode::Char('v') => self.open_human_versions(),
            KeyCode::Char('i') => self.open_human_issues(),
            KeyCode::Char('E') => self.open_human_review_report(),
            KeyCode::Char('r') => self.reload_human(),
            _ => {}
        }
    }

    fn confirm_human(&mut self, kind: ConfirmKind) {
        if self.current_human_project().is_none() {
            self.error("尚无文本项目");
            return;
        }
        if self.current_human_block().is_none() {
            self.error("这一项目还没有块");
            return;
        }
        self.modal = Some(Modal::Confirm(kind));
    }
}
