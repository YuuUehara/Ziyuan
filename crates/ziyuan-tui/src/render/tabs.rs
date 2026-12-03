//! 主标签页绘制：诏令列表与详情（含内置/delta diff）、百官考绩、起居注与人工译稿。

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Cell, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap};
use ziyuan_app::{
    DeltaStyle, HistoryEntry, HistoryFilter, HunkVerdict, ansi_lines, can_execute_from_plan,
    can_revise_task, changes_version, describe_record, format_time, history_entries,
    parse_hunk_reviews, preview_changes, seal_note, skipped_note, stale_files, suspicion_status,
    total_hunks, tz_offset, unified_hunks,
};
use ziyuan_core::{
    AgentId, CensorVerdict, Department, FileChange, NO_ART, Office, Persona, Seal, TaskId,
    missing_sections,
};
use ziyuan_governance::{ChangeState, Task, TaskStatus};

use super::{
    DELTA_MAX_HUNKS, GOLD, HISTORY_LIMIT, VERMILION, ansi_style, panel, speech_line, status_badge,
    token_color,
};
use crate::App;
use crate::app::DiffView;

impl App {
    pub(crate) fn draw_edicts(&self, frame: &mut Frame, area: Rect) {
        let [list_area, detail_area] =
            Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)])
                .areas(area);
        let order = self.task_order();
        let items: Vec<ListItem> = order
            .iter()
            .map(|task| {
                let (label, style) = status_badge(self.court(), task);
                let indent = if task.parent.is_some() { "↳" } else { "" };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("#{:<3}{indent}", task.edict.id.0),
                        Style::new().dim(),
                    ),
                    Span::styled(format!("{:<6}", label), style),
                    Span::styled(
                        if task.urgent { " 急" } else { "" },
                        Style::new().fg(Color::LightRed).bold(),
                    ),
                    Span::styled(
                        if task.courier.is_some() { " 驿" } else { "" },
                        Style::new().fg(Color::Cyan),
                    ),
                    Span::raw(format!(
                        " {} {}",
                        task.edict.department.label(),
                        task.edict.text
                    )),
                ]))
            })
            .collect();
        let mut state = ListState::default().with_selected(
            order
                .iter()
                .position(|t| Some(t.edict.id) == self.selected_task),
        );
        let empty = items.is_empty();
        let list_title = if self.edict_filter.is_empty() {
            format!("诏令（{}）", order.len())
        } else {
            format!(
                "诏令（{}/{} · 筛：{}）",
                order.len(),
                self.court().tasks().count(),
                self.edict_filter
            )
        };
        frame.render_stateful_widget(
            List::new(items)
                .block(panel(list_title))
                .highlight_style(Style::new().bg(Color::DarkGray).bold())
                .highlight_symbol("▌"),
            list_area,
            &mut state,
        );
        if empty {
            let empty_text = if self.edict_filter.is_empty() {
                "尚无诏令。按 n 下诏。"
            } else {
                "无相符的诏令。按 / 修改或按 Esc 清除筛选。"
            };
            let hint = Paragraph::new(empty_text).dim();
            frame.render_widget(hint, list_area.inner(ratatui::layout::Margin::new(2, 1)));
        }

        let selected = self.selected_task.and_then(|id| self.court().task(id));
        let Some(task) = selected else {
            frame.render_widget(Paragraph::new("").block(panel("详情".into())), detail_area);
            return;
        };
        self.detail_width.set(detail_area.width.saturating_sub(2));
        let (text, following) = self.task_detail(task);
        let paragraph = Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(panel(format!(
                "诏令 #{} · {}",
                task.edict.id.0,
                task.edict.department.label()
            )));
        let inner_height = detail_area.height.saturating_sub(2) as usize;
        let lines = paragraph.line_count(detail_area.width.saturating_sub(2));
        let max_scroll = lines.saturating_sub(inner_height) as u16;
        let scroll = if following {
            max_scroll
        } else {
            self.detail_scroll.min(max_scroll)
        };
        frame.render_widget(paragraph.scroll((scroll, 0)), detail_area);
    }

    /// 按 [`DiffView`] 经 git-delta 渲染的各段（按段号排）；内置预览、找不到 delta、段太多或
    /// 渲染出错时为 `None`。按改动版本与宽度缓存。
    fn delta_hunks(&self, task: TaskId, files: &[FileChange]) -> Option<Vec<Vec<Line<'static>>>> {
        let side_by_side = match self.diff_view {
            DiffView::Builtin => return None,
            DiffView::Delta => false,
            DiffView::DeltaSide => true,
        };
        let width = self.detail_width.get().max(40);
        let key = (task, changes_version(files), side_by_side, width);
        if let Some(hit) = self.delta_cache.borrow().get(&key) {
            return hit.clone();
        }
        let render = || {
            let delta = ziyuan_app::delta()?;
            let hunks: Vec<String> = unified_hunks(files).into_iter().flatten().collect();
            if hunks.len() > DELTA_MAX_HUNKS {
                return None;
            }
            let style = DeltaStyle {
                side_by_side,
                width,
                light: false,
                theme: Default::default(),
            };
            hunks
                .iter()
                .map(|diff| {
                    let out = delta.render(diff, style).ok()?;
                    Some(
                        ansi_lines(&out)
                            .into_iter()
                            .map(|l| {
                                Line::from(
                                    l.into_iter()
                                        .map(|(t, s)| Span::styled(t, ansi_style(s)))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .collect(),
                    )
                })
                .collect::<Option<Vec<_>>>()
        };
        let rendered = render();
        self.delta_cache.borrow_mut().insert(key, rendered.clone());
        rendered
    }

    /// 诏令详情，以及是否应跟随末尾（正在流式输出）。
    pub(crate) fn task_detail(&self, task: &Task) -> (Text<'static>, bool) {
        let court = self.court();
        let name = |id: AgentId| court.agent(id).map_or("?".to_owned(), |a| a.name.clone());
        let label = |s: &str| Span::styled(format!("{s}　"), Style::new().fg(GOLD));
        let (status, style) = status_badge(court, task);
        let mut lines = vec![Line::from(task.edict.text.clone()).bold(), Line::default()];
        let seal = seal_note(&task.edict.seal);
        lines.push(Line::from(vec![
            label("玉玺"),
            Span::raw(if seal.is_empty() {
                "默认（全部只读工具，整个项目）".into()
            } else {
                seal
            }),
        ]));
        let worker = match &task.status {
            TaskStatus::Assigned(w) | TaskStatus::Completed { worker: w, .. } => Some(*w),
            TaskStatus::Failed { worker, .. } => *worker,
            _ => None,
        };
        let mut status_line = vec![label("状态"), Span::styled(status, style)];
        if let Some(w) = worker {
            status_line.push(Span::raw(format!("  承办 {}", name(w))));
        }
        lines.push(Line::from(status_line));
        if let Some(link) = &task.translation {
            // 译书：只读显示关联的块与译稿现况。逐块状态（待御览、版本失效等）须回放事件簿并核对
            // 磁盘上的译稿，TUI 不另算，只看诏令本身。
            let state = if !link.kind.writes() {
                "只读审校"
            } else {
                match (&task.changes, &task.status) {
                    (Some(changes), _) => match changes.state {
                        ChangeState::Proposed => "译稿待准奏",
                        ChangeState::Applied => "已准奏",
                        ChangeState::Discarded => "译稿已驳回",
                    },
                    (None, TaskStatus::Failed { .. }) => "失败",
                    (None, TaskStatus::Cancelled) => "已撤销",
                    (None, _) => "未呈报译稿",
                }
            };
            let project: String = format!("{}…", link.project.chars().take(8).collect::<String>());
            lines.push(Line::from(vec![
                label("译书"),
                Span::raw(format!(
                    "{} · {project} · {} · {state}",
                    link.kind.label(),
                    link.block
                )),
            ]));
        }
        if let Some(used) = &task.template {
            lines.push(Line::from(vec![
                label("翰林院"),
                Span::raw(format!("模板「{}」，都察院复核时逐条核验：", used.name)),
            ]));
            for (i, c) in used.criteria.iter().enumerate() {
                lines.push(Line::from(format!("  {}. {c}", i + 1)).dim());
            }
        }
        if task.urgent || task.courier.is_some() {
            let mut military = vec![label("兵部")];
            if task.urgent {
                military.push(Span::styled(
                    "八百里加急（插队先行，时限加倍）",
                    Style::new().fg(Color::LightRed).bold(),
                ));
            }
            if let Some(station) = &task.courier {
                military.push(Span::raw(format!("  驿传自「{station}」")));
            }
            lines.push(Line::from(military));
        }
        if let Some(parent) = task.parent {
            lines.push(Line::from(vec![
                label("分办"),
                Span::raw(format!("自诏令 #{}", parent.0)),
            ]));
        }
        if let Some(split) = &task.split {
            lines.push(Line::from(vec![
                label("分办"),
                Span::raw(split.note.clone()),
            ]));
            for id in &split.subtasks {
                let Some(sub) = court.task(*id) else {
                    continue;
                };
                let (badge, style) = status_badge(court, sub);
                let who = sub.handler().or(sub.assignee).map_or("?".to_owned(), name);
                let mut line = vec![
                    Span::raw(format!("  #{} ", id.0)),
                    Span::styled(badge, style),
                    Span::raw(format!(" {who}：{}", sub.edict.text)),
                ];
                // 排程：先办的依赖（写子诏令自动串行时即前一件）。
                let deps = sub
                    .dag
                    .as_ref()
                    .map(|d| d.dependencies.as_slice())
                    .unwrap_or_default();
                if !deps.is_empty() {
                    let deps = deps
                        .iter()
                        .map(|d| format!("#{}", d.0))
                        .collect::<Vec<_>>()
                        .join("、");
                    line.push(Span::raw(format!("（先办 {deps}）")).dim());
                }
                lines.push(Line::from(line));
            }
        }
        if task.usage.total() > 0 || task.tool_calls > 0 {
            lines.push(Line::from(vec![
                label("用量"),
                Span::raw(format!(
                    "{}{}；工具调用 {} 次（失败 {}）",
                    task.usage,
                    self.cost_note([task]),
                    task.tool_calls,
                    task.tool_failures
                )),
            ]));
        }
        if let Some((verdict, note)) = &task.review {
            let note = if note.is_empty() {
                String::new()
            } else {
                format!("：{note}")
            };
            lines.push(Line::from(vec![
                label("评定"),
                Span::raw(format!(
                    "{}{}{note}",
                    if task.proxied { "司礼监代批" } else { "" },
                    verdict.label()
                )),
            ]));
        }
        let speeches: Vec<String> = match self.debating.get(&task.edict.id) {
            Some(live) => live.clone(),
            None => task.debates.last().map_or_else(Vec::new, |last| {
                last.iter()
                    .map(|sp| speech_line(&name(sp.speaker), sp.speaker, sp))
                    .collect()
            }),
        };
        if self.debating.contains_key(&task.edict.id) || !speeches.is_empty() {
            let title = if self.debating.contains_key(&task.edict.id) {
                "廷议进行中…".to_owned()
            } else {
                format!(
                    "廷议纪要（第 {} 场，供参考，不改派工与玉玺）",
                    task.debates.len()
                )
            };
            lines.push(Line::default());
            lines.push(Line::styled(title, Style::new().fg(Color::Magenta).bold()));
            lines.extend(speeches.into_iter().map(Line::from));
        }
        if let TaskStatus::Completed { summary, .. } = &task.status {
            let missing = missing_sections(summary);
            if !missing.is_empty() {
                lines.push(Line::default());
                lines.push(Line::styled(
                    format!(
                        "礼部：回奏体例不合，缺「{}」（发回重写后照收）",
                        missing.join("」「")
                    ),
                    Style::new().fg(Color::Yellow).bold(),
                ));
            }
        }
        if !task.suspicions.is_empty() {
            lines.push(Line::default());
            lines.push(Line::styled(
                "刑部与锦衣卫密报（关键词检出，可能误报；`ziyuan recheck` 复勘、`acquit` 平反）",
                Style::new().fg(Color::Red).bold(),
            ));
            for s in &task.suspicions {
                let source = s.origin();
                lines.push(Line::from(format!(
                    "  {}（{source}）{}：「{}」{}",
                    s.bureau(),
                    s.threat.label(),
                    s.excerpt,
                    suspicion_status(s)
                )));
            }
        }
        if let Some(c) = &task.censure {
            let censor = self
                .court()
                .agent(c.censor)
                .map_or("?", |a| a.name.as_str());
            let color = match c.verdict {
                CensorVerdict::Endorsed => Color::Cyan,
                CensorVerdict::Impeached => Color::Red,
            };
            lines.push(Line::default());
            lines.push(Line::from(vec![
                Span::styled(
                    format!("都察院{}　", c.verdict.label()),
                    Style::new().fg(color).bold(),
                ),
                Span::raw(format!("左都御史{censor}；复核时记录：{}", c.evidence)),
            ]));
            lines.extend(c.note.lines().map(|l| Line::from(l.to_owned())));
        }
        if let Some(changes) = &task.changes {
            let tests = self
                .session
                .history()
                .map(|history| ziyuan_app::test_evidence(task, history).to_string())
                .unwrap_or_else(|error| format!("读取失败：{error}"));
            lines.push(Line::from(format!("验功所据：{tests}")));
            let state = match changes.state {
                ChangeState::Proposed => "待准奏（w 全部落盘，m 落盘并提交，W 逐段驳回，u 驳回）",
                ChangeState::Applied => "已落盘（Z 安全回滚）",
                ChangeState::Discarded => "已驳回",
            };
            lines.push(Line::default());
            lines.push(Line::from(vec![
                Span::styled("工部奏本　", Style::new().fg(GOLD).bold()),
                Span::raw(format!(
                    "改动 {} 个文件，{state}{}",
                    changes.files.len(),
                    skipped_note(&changes.skipped)
                )),
            ]));
            // 原文已被别处改动的文件，准奏必被拒，先标出来。
            let stale = match changes.state {
                ChangeState::Proposed => stale_files(&self.config.root, &changes.files),
                _ => vec![false; changes.files.len()],
            };
            let delta = self.delta_hunks(task.edict.id, &changes.files);
            if self.diff_view != DiffView::Builtin && delta.is_none() {
                lines.push(Line::from("git-delta 未能渲染，改用内置预览（z 切换）").dim());
            }
            let hunk_reviews = task
                .censure
                .as_ref()
                .map(|c| parse_hunk_reviews(&c.note, total_hunks(&changes.files)))
                .unwrap_or_default();
            // 与 Web 同一份预览：行号、按语言着色，成对删增行中改动的字词加底色。
            for (file, stale) in preview_changes(&changes.files).into_iter().zip(stale) {
                let badge = if file.deleted {
                    "（删除）"
                } else if file.created {
                    "（新建）"
                } else {
                    ""
                };
                let mut head = vec![Span::raw(format!("▸ {}{badge}", file.path)).bold()];
                if stale {
                    head.push(Span::styled(
                        "　原文已变，准奏会被拒（u 驳回）",
                        Style::new().fg(Color::Red),
                    ));
                }
                lines.push(Line::from(head));
                for hunk in &file.hunks {
                    lines.push(Line::from(format!("@@ 第 {} 段 @@", hunk.number)).dim());
                    if let Some(review) = hunk_reviews.get(&hunk.number) {
                        let color = match review.verdict {
                            HunkVerdict::Reject => Color::Red,
                            HunkVerdict::Warn => Color::Yellow,
                            HunkVerdict::Ok => Color::Cyan,
                        };
                        lines.push(Line::from(vec![
                            Span::styled(
                                format!("  [御史·{}] ", review.verdict.label()),
                                Style::new().fg(color).bold(),
                            ),
                            Span::styled(review.note.clone(), Style::new().fg(color)),
                        ]));
                    }
                    if let Some(rendered) =
                        delta.as_ref().and_then(|d| d.get(hunk.number as usize - 1))
                    {
                        lines.extend(rendered.iter().cloned());
                        continue;
                    }
                    for line in &hunk.lines {
                        // (记号, 记号色, 行底色, 改动字词的底色)
                        let (sign, tint, back, mark) = match line.kind {
                            '+' => (
                                "+",
                                Color::Green,
                                Color::Rgb(20, 45, 25),
                                Color::Rgb(40, 105, 55),
                            ),
                            '-' => (
                                "-",
                                Color::Red,
                                Color::Rgb(55, 20, 18),
                                Color::Rgb(125, 40, 35),
                            ),
                            _ => (" ", Color::Reset, Color::Reset, Color::Reset),
                        };
                        let number =
                            |n: Option<usize>| n.map_or("    ".into(), |n| format!("{n:>4}"));
                        let mut spans = vec![
                            Span::styled(
                                format!("{} {} ", number(line.old), number(line.new)),
                                Style::new().dim(),
                            ),
                            Span::styled(format!("{sign} "), Style::new().fg(tint)),
                        ];
                        spans.extend(line.spans.iter().map(|s| {
                            let fg = token_color(s.token).unwrap_or(Color::Reset);
                            let style = if s.changed {
                                Style::new().fg(fg).bg(mark).bold()
                            } else {
                                Style::new().fg(fg).bg(back)
                            };
                            Span::styled(s.text.clone(), style)
                        }));
                        lines.push(Line::from(spans));
                    }
                }
            }
        }
        lines.push(Line::default());
        let mut following = false;
        match &task.status {
            TaskStatus::Completed { summary, .. } => {
                lines.push(Line::from("回奏").fg(GOLD).bold());
                lines.extend(summary.lines().map(|l| Line::from(l.to_owned())));
                if task.review.is_none() {
                    lines.push(Line::default());
                    lines.push(Line::from("按 a 采纳、d 驳回").dim());
                }
                if task.censure.is_none() {
                    lines.push(Line::from("按 i 请都察院复核").dim());
                }
                if can_execute_from_plan(task) {
                    lines.push(Line::from("按 P 依此条陈授写权（下发工部）").dim());
                }
                if can_revise_task(task) {
                    lines.push(
                        Line::from("按 V 打回再改一轮（携带上轮 diff 与复核意见下发工部）").dim(),
                    );
                }
            }
            TaskStatus::Failed { reason, .. } => {
                lines.push(Line::from(format!("失败：{reason}")).fg(Color::Red));
            }
            TaskStatus::Pending | TaskStatus::Assigned(_) => {
                let active = self.active_tool.get(&task.edict.id);
                if let Some(live) = self.live.get(&task.edict.id) {
                    if let Some(tool) = active {
                        lines.push(Line::from(vec![
                            Span::styled("当前工具　", Style::new().fg(Color::Yellow).bold()),
                            Span::styled(tool.clone(), Style::new().fg(Color::Yellow)),
                        ]));
                    }
                    lines.push(Line::from("实时输出").fg(GOLD).bold());
                    lines.extend(live.lines().map(|l| Line::from(l.to_owned())));
                    following = true;
                } else if court.needs_approval(task) {
                    let heading = Style::new().fg(VERMILION).bold();
                    match &task.draft {
                        Some(draft) => {
                            let model = draft
                                .model
                                .as_ref()
                                .map_or(String::new(), |m| format!("（{m}）"));
                            lines.push(Line::from(vec![
                                Span::styled("内阁票拟　", heading),
                                Span::raw(format!("拟派 {}{model}", name(draft.worker))),
                            ]));
                            lines.extend(draft.note.lines().map(|l| Line::from(l.to_owned())));
                        }
                        None => lines.push(Line::from(vec![
                            Span::styled("内阁票拟　", heading),
                            Span::raw("尚未票拟；未票拟即批红为中旨，按旧例派工。"),
                        ])),
                    }
                    lines.push(Line::from(vec![
                        label("路线"),
                        Span::raw(match court.route_task(task) {
                            Ok(route) => route.path.join(" → "),
                            Err(e) => e.to_string(),
                        }),
                    ]));
                    lines.push(Line::default());
                    lines.push(
                        Line::from("待批红。按 t 内阁票拟，e 御笔改票，b 朱笔批红，c 撤销。").dim(),
                    );
                } else if matches!(task.status, TaskStatus::Pending) {
                    lines.push(Line::from("排队中。按 r 执行，c 撤销。").dim());
                }
            }
            TaskStatus::Cancelled => {}
        }
        (Text::from(lines), following)
    }

    pub(crate) fn draw_officials(&self, frame: &mut Frame, area: Rect) {
        let court = self.court();
        // 各部的缺位已见于派工路线；另列中枢与都察院的缺位及其影响。
        let vacancies: Vec<String> = ziyuan_app::vacancies(court)
            .into_iter()
            .filter(|v| !matches!(v.office, Office::Minister(_)))
            // 只留缺位与影响的头一句，附吏部荐举的人选，一行放得下。
            .map(|v| {
                let head = v.impact.split('（').next().unwrap_or(&v.impact).to_owned();
                match v.candidate {
                    Some((id, name)) => format!("{head}；吏部荐 #{} {name}", id.0),
                    None => format!("{head}；无人可荐"),
                }
            })
            .collect();
        let [table_area, routes_area] = Layout::vertical([
            Constraint::Min(5),
            Constraint::Length((Department::ALL.len() + vacancies.len()) as u16 + 2),
        ])
        .areas(area);
        let rows: Vec<Row> = court
            .agents()
            .map(|a| {
                let demoted = court.demotion(a.id);
                let office = court.office_of(a.id).map(|o| {
                    let mut label = format!("{}·{}", o.label(), o.rank(court.mode()));
                    if demoted > 0 {
                        label.push_str(&format!("（降{demoted}级）"));
                    }
                    label
                });
                let record = court.service_record(a.id);
                // 无号官员作「无」，字号旁不空缺。
                let art = court.art_name(a.id);
                let art = if art.is_empty() {
                    NO_ART.to_owned()
                } else {
                    art
                };
                Row::new(vec![
                    Cell::from(format!("#{}", a.id.0)).dim(),
                    Cell::from(a.name.clone()),
                    Cell::from(format!("{} {}", court.courtesy_name(a.id), art)).dim(),
                    match office {
                        Some(o) if demoted > 0 => Cell::from(o).fg(Color::Red),
                        Some(o) => Cell::from(o).fg(GOLD),
                        None if court.is_purged(a.id) => Cell::from("已革职").fg(Color::Red),
                        None => Cell::from("未任官职").dim(),
                    },
                    Cell::from(a.speciality.label()),
                    Cell::from(Persona::of(a.id).label()).fg(Color::Magenta),
                    Cell::from(
                        court
                            .model_of(a.id)
                            .unwrap_or(self.model_label())
                            .to_owned(),
                    )
                    .dim(),
                    Cell::from(describe_record(&record)),
                    Cell::from(record.usage.total().to_string()),
                ])
            })
            .collect();
        let count = rows.len();
        let table = Table::new(
            rows,
            [
                Constraint::Length(4),
                Constraint::Length(8),
                Constraint::Length(12),
                Constraint::Length(20),
                Constraint::Length(6),
                Constraint::Length(10),
                Constraint::Length(16),
                Constraint::Min(30),
                Constraint::Length(8),
            ],
        )
        .header(
            Row::new([
                "ID",
                "姓名",
                "字 号",
                "官职·品级",
                "专长",
                "人格",
                "模型",
                "考绩",
                "tokens",
            ])
            .fg(GOLD)
            .bold(),
        )
        .row_highlight_style(Style::new().bg(Color::DarkGray).bold())
        .highlight_symbol("▌")
        .block(panel(format!("百官（{count}）")));
        let mut state = TableState::default().with_selected(Some(self.selected_official));
        frame.render_stateful_widget(table, table_area, &mut state);

        let routes: Vec<Line> = Department::ALL
            .iter()
            .map(|&d| {
                let route = court
                    .new_edict(d, "预览".into(), Seal::default())
                    .and_then(|edict| court.route(&edict));
                let mut spans = vec![Span::styled(
                    format!("{}　", d.label()),
                    Style::new().fg(GOLD),
                )];
                spans.push(match route {
                    Ok(route) => Span::raw(route.path.join(" → ")),
                    Err(e) => Span::styled(e.to_string(), Style::new().fg(Color::Red)),
                });
                Line::from(spans)
            })
            .chain(vacancies.into_iter().map(|n| {
                Line::from(vec![
                    Span::styled("缺位　", Style::new().fg(GOLD)),
                    Span::styled(n, Style::new().fg(Color::Red)),
                ])
            }))
            .collect();
        frame.render_widget(
            Paragraph::new(routes).block(panel(format!("派工路线 · {}", court.mode().label()))),
            routes_area,
        );
    }

    /// 起居注最近的 [`HISTORY_LIMIT`] 条（时辰并入各条的时间，不单列）；更早的用 `ziyuan history` 筛选。
    pub(crate) fn history(&self) -> Vec<HistoryEntry> {
        let filter = HistoryFilter {
            limit: Some(HISTORY_LIMIT),
            ..HistoryFilter::default()
        };
        self.session
            .history()
            .ok()
            .and_then(|h| history_entries(h, &filter).ok())
            .unwrap_or_default()
    }

    pub(crate) fn draw_history(&self, frame: &mut Frame, area: Rect) {
        let history = self.history();
        let offset = tz_offset();
        let items: Vec<ListItem> = history
            .iter()
            .map(|e| {
                let at =
                    e.at.map_or(String::new(), |t| format_time(t, offset)[5..].to_owned());
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:>4} {at:<11} ", e.seq), Style::new().dim()),
                    Span::raw(e.text.clone()),
                ]))
            })
            .collect();
        let selected = self
            .selected_event
            .unwrap_or(history.len().saturating_sub(1));
        let mut state = ListState::default().with_selected(Some(selected));
        frame.render_stateful_widget(
            List::new(items)
                .block(panel(if history.len() < HISTORY_LIMIT {
                    format!("起居注（{} 条事件）", history.len())
                } else {
                    format!("起居注（最近 {HISTORY_LIMIT} 条；更早的用 ziyuan history 筛选）")
                }))
                .highlight_style(Style::new().bg(Color::DarkGray)),
            area,
            &mut state,
        );
    }

    pub(crate) fn draw_human(&self, frame: &mut Frame, area: Rect) {
        let project = self
            .human
            .projects
            .get(self.human.project)
            .map(String::as_str)
            .unwrap_or("（尚无文本项目）");
        let block = self
            .human
            .blocks
            .get(self.human.block)
            .map(String::as_str)
            .unwrap_or("（无块）");
        let revision = self.human.revision.as_deref().unwrap_or("尚无草稿（只读）");
        let mut lines = vec![
            Line::from(format!("项目 {project}")),
            Line::from(format!("块 {block}　修订 {revision}")),
            Line::from("保存只改草稿。送审、准奏、定稿都要再按 y。").dim(),
            Line::default(),
        ];
        if self.human.paragraphs.is_empty() {
            lines.push(Line::from(
                "没有可读的段落。请先导入原文，或按 r 重新读取。",
            ));
        }
        for (index, paragraph) in self.human.paragraphs.iter().enumerate() {
            let mark = if index == self.human.selected {
                "▶ "
            } else {
                "  "
            };
            let draft = if paragraph.text.is_empty() {
                "（空）"
            } else {
                paragraph.text.as_str()
            };
            lines.push(Line::from(format!(
                "{mark}{}　原文 {}",
                paragraph.id, paragraph.source
            )));
            lines.push(Line::from(format!("    译文 {draft}")));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
    }
}
