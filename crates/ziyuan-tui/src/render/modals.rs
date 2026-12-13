//! 弹窗绘制：输入、选项列表、二次确认、史官记、安全回滚与脉案自检。

use ratatui::Frame;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Clear, List, ListItem, ListState, Paragraph, Wrap};
use ziyuan_app::{DoctorSeverity, RevertStatus};
use ziyuan_core::{Department, Verdict};

use super::{GOLD, centered, modal_block};
use crate::App;
use crate::app::{ChooseKind, ConfirmKind, InputKind, Modal};

impl App {
    pub(crate) fn draw_modal(&self, frame: &mut Frame, modal: &Modal) {
        let area = frame.area();
        match modal {
            Modal::Input {
                kind,
                text,
                department,
                scope,
                tools,
                field,
            } => {
                let (title, prompt, with_department) = match kind {
                    InputKind::Edict => ("下诏", "诏令内容：", true),
                    InputKind::FromPlan(_) => ("依条陈授写权（工部）", "补充指示（可空）：", false),
                    InputKind::Revise(_) => {
                        ("打回再改一轮（工部修订）", "修订指示（可空）：", false)
                    }
                    InputKind::FollowUp(_) => ("只读续问／追查", "追问内容：", true),
                    InputKind::ResumeFailed(_) => {
                        ("一键续办中断诏令", "续办补充指示（可空）：", false)
                    }
                    InputKind::Recruit => ("招募官员", "姓名（留空随机）：", true),
                    InputKind::Review(_, verdict) => (
                        if *verdict == Verdict::Accepted {
                            "采纳回奏"
                        } else {
                            "驳回回奏"
                        },
                        "备注（可空）：",
                        false,
                    ),
                    InputKind::Skip(_) => ("逐段准奏", "驳回第几段（如 1,3）：", false),
                    InputKind::Records => ("翰林院实录", "检索词（留空看最近）：", false),
                    InputKind::FilterEdicts => (
                        "筛选诏令",
                        "关键词（编号/部门/状态/正文，留空清除）：",
                        false,
                    ),
                    InputKind::Rename(_) => ("易名", "姓名 字 号：", false),
                    InputKind::HumanEdit => ("人工译文", "这一段的译文：", false),
                    InputKind::DagAdd(_) => ("运行中追加子诏令", "子诏令内容：", false),
                    InputKind::DagDeps(_) => {
                        ("修改前置依赖", "依赖子诏令 ID（如 2,3，留空清空）：", false)
                    }
                };
                let title = match kind {
                    InputKind::Review(task, _)
                    | InputKind::Skip(task)
                    | InputKind::FromPlan(task)
                    | InputKind::Revise(task)
                    | InputKind::FollowUp(task)
                    | InputKind::ResumeFailed(task)
                    | InputKind::DagAdd(task)
                    | InputKind::DagDeps(task) => {
                        format!("{title} · 诏令 #{}", task.0)
                    }
                    InputKind::Rename(agent) => format!("{title} · 官员 #{}", agent.0),
                    _ => title.to_owned(),
                };
                let edict = matches!(
                    kind,
                    InputKind::Edict | InputKind::FromPlan(_) | InputKind::Revise(_)
                );
                let follow_up = matches!(kind, InputKind::FollowUp(_));
                let resume_failed = matches!(kind, InputKind::ResumeFailed(_));
                let dag_add = matches!(kind, InputKind::DagAdd(_));
                let multi = edict || dag_add || follow_up || resume_failed;
                let popup = centered(
                    area,
                    72,
                    if matches!(kind, InputKind::Edict) {
                        11
                    } else if multi {
                        10
                    } else if with_department {
                        6
                    } else {
                        5
                    },
                );
                let mut lines = Vec::new();
                if with_department {
                    let label = if matches!(kind, InputKind::Recruit) {
                        "专长"
                    } else {
                        "部门"
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("{label}："), Style::new().fg(GOLD)),
                        Span::styled(
                            format!("◀ {} ▶", Department::ALL[*department].label()),
                            Style::new().bold(),
                        ),
                        Span::raw("  Tab 切换").dim(),
                    ]));
                }
                let mut fields = vec![(prompt, text.as_str(), 0u8)];
                if edict {
                    fields.push(("范围（空为整个项目）：", scope.as_str(), 1));
                    fields.push(("工具（空为只读，none 为不授）：", tools.as_str(), 2));
                } else if follow_up {
                    fields.push(("范围（留空沿用前件，仅只读玉玺）：", scope.as_str(), 1));
                } else if resume_failed {
                    fields.push(("范围（留空沿用前件，沿用原玉玺）：", scope.as_str(), 1));
                } else if dag_add {
                    fields.push(("承办官 ID（如 2，留空自动）：", scope.as_str(), 1));
                    fields.push(("前置依赖 ID（逗号分隔，可空）：", tools.as_str(), 2));
                }
                let mut cursor_line = 0;
                let mut cursor_width = 0;
                for (label, value, id) in fields {
                    lines.push(Line::default());
                    let active = id == *field || !multi;
                    let input = if multi {
                        let marker = if active { "▶ " } else { "  " };
                        let label_style = if active {
                            Style::new().fg(GOLD).bold()
                        } else {
                            Style::new().fg(GOLD).dim()
                        };
                        Line::from(vec![
                            Span::styled(marker, label_style),
                            Span::styled(label, label_style),
                            Span::raw(value.to_owned()),
                        ])
                    } else {
                        Line::from(vec![
                            Span::styled(label, Style::new().fg(GOLD)),
                            Span::raw(value.to_owned()),
                        ])
                    };
                    if active {
                        cursor_line = lines.len();
                        cursor_width = input.width();
                    }
                    lines.push(input);
                }
                if multi {
                    lines.push(Line::default());
                    let submit_hint = if dag_add {
                        "↑↓ 换项 · Enter 追加子诏 · Esc 取消"
                    } else {
                        "↑↓ 换项 · Enter 下诏 · Esc 取消"
                    };
                    lines.push(Line::from(Span::raw(submit_hint).dim()));
                }
                let cursor_x = popup.x + 2 + cursor_width as u16;
                let cursor_y =
                    (popup.y + 1 + cursor_line as u16).min(popup.bottom().saturating_sub(2));
                frame.render_widget(Clear, popup);
                frame.render_widget(Paragraph::new(lines).block(modal_block(title)), popup);
                frame
                    .set_cursor_position((cursor_x.min(popup.right().saturating_sub(2)), cursor_y));
            }
            Modal::Choose { kind, selected } => {
                let options = self.options(*kind);
                let title = match kind {
                    ChooseKind::Reform => "改制".to_owned(),
                    ChooseKind::Appoint(agent) => {
                        let name = self.court().agent(*agent).map_or("", |a| a.name.as_str());
                        format!("任命 #{} {name}", agent.0)
                    }
                    ChooseKind::Redraft(task) => format!("御笔改票 · 诏令 #{}", task.0),
                    ChooseKind::Abolish => "罢中书省，丞相如何处置？".to_owned(),
                    ChooseKind::Template => "翰林院模板 · 选定即入队".to_owned(),
                    ChooseKind::Nominate => "廷推 · 九卿会推出缺之职".to_owned(),
                    ChooseKind::Lots => "枚卜 · 金瓯覆名，掣签即任".to_owned(),
                };
                let popup = centered(area, 36, options.len() as u16 + 2);
                frame.render_widget(Clear, popup);
                let mut state = ListState::default().with_selected(Some(*selected));
                frame.render_stateful_widget(
                    List::new(options)
                        .block(modal_block(title))
                        .highlight_style(Style::new().fg(Color::Black).bg(GOLD).bold())
                        .highlight_symbol("▶ "),
                    popup,
                    &mut state,
                );
            }
            Modal::Confirm(kind) => {
                let text = match kind {
                    ConfirmKind::Purge(agent) => {
                        let name = self.court().agent(*agent).map_or("", |a| a.name.as_str());
                        format!("革去官员 #{} {name}？削去仕籍，永不叙用。", agent.0)
                    }
                    ConfirmKind::Cane(agent) => {
                        let name = self.court().agent(*agent).map_or("", |a| a.name.as_str());
                        format!("廷杖官员 #{} {name}？降一级留用，收回写权。", agent.0)
                    }
                    ConfirmKind::HumanSubmit { project, block } => {
                        format!("送审 {project} / {block}？现在不会写入正式译稿，也不准奏。")
                    }
                    ConfirmKind::HumanApprove { project, block } => format!(
                        "准奏并落盘 {project} / {block}？请确认没有旧版紫垣正在写这个目录。这一步不会定稿。"
                    ),
                    ConfirmKind::HumanFinalize { project, block } => format!(
                        "把 {project} / {block} 定为定稿？正式译稿必须已经是这次准奏写下的内容。这一步不改译文。"
                    ),
                };
                let paragraph = Paragraph::new(vec![
                    Line::from(text),
                    Line::default(),
                    Line::from("按 y 确认，其他键取消").dim(),
                ])
                .wrap(Wrap { trim: false })
                .block(modal_block("圣裁".into()));
                let height = paragraph.line_count(50) as u16; // 已含边框
                let popup = centered(area, 50, height);
                frame.render_widget(Clear, popup);
                frame.render_widget(paragraph, popup);
            }
            Modal::Notice(note) => {
                let width = 72u16.min(area.width);
                let paragraph = Paragraph::new(Text::from(
                    note.lines()
                        .map(|l| Line::from(l.to_owned()))
                        .collect::<Vec<_>>(),
                ))
                .wrap(Wrap { trim: false })
                .block(modal_block("史官记".into()));
                let height = (paragraph.line_count(width) as u16).min(area.height);
                let popup = centered(area, width, height);
                frame.render_widget(Clear, popup);
                frame.render_widget(paragraph, popup);
            }
            Modal::Revert(report) => {
                let ready = report
                    .files
                    .iter()
                    .filter(|f| f.status == RevertStatus::Ready)
                    .count();
                let skipped = report
                    .files
                    .iter()
                    .filter(|f| f.status == RevertStatus::AlreadyReverted)
                    .count();
                let diverged = report
                    .files
                    .iter()
                    .filter(|f| f.status == RevertStatus::Diverged)
                    .count();
                let actionable = report.safe && ready > 0;
                let mut lines = Vec::new();
                if !report.safe {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "存在 {diverged} 处磁盘冲突，已阻断回滚（fail-closed，不会修改任何文件）"
                        ),
                        Style::new().fg(Color::Red).bold(),
                    )));
                } else if ready == 0 {
                    lines.push(Line::from(Span::styled(
                        "全部文件均已与准奏前原文一致，无需回滚",
                        Style::new().fg(Color::Cyan),
                    )));
                } else {
                    let skip_note = if skipped > 0 {
                        format!("，幂等跳过 {skipped} 个已恢复文件")
                    } else {
                        String::new()
                    };
                    lines.push(Line::from(Span::styled(
                        format!("核验通过：可安全回滚 {ready} 个文件{skip_note}"),
                        Style::new().fg(Color::Green).bold(),
                    )));
                }
                lines.push(Line::default());
                const MAX_ROWS: usize = 16;
                for file in report.files.iter().take(MAX_ROWS) {
                    let status_style = match file.status {
                        RevertStatus::Ready => Style::new().fg(Color::Green).bold(),
                        RevertStatus::AlreadyReverted => Style::new().dim(),
                        RevertStatus::Diverged => Style::new().fg(Color::Red).bold(),
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("  [{}] ", file.status.label()), status_style),
                        Span::styled(format!("{} ", file.action.label()), Style::new().fg(GOLD)),
                        Span::raw(file.path.clone()),
                    ]));
                }
                if report.files.len() > MAX_ROWS {
                    lines.push(
                        Line::from(format!("  ……另余 {} 个文件", report.files.len() - MAX_ROWS))
                            .dim(),
                    );
                }
                lines.push(Line::default());
                lines.push(
                    Line::from(if actionable {
                        "按 y 确认安全回滚，其他键取消"
                    } else {
                        "按任意键关闭"
                    })
                    .dim(),
                );
                let width = 76u16.min(area.width);
                let paragraph = Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal_block(format!("安全回滚预览 · 诏令 #{}", report.task)));
                let height = (paragraph.line_count(width) as u16).min(area.height);
                let popup = centered(area, width, height);
                frame.render_widget(Clear, popup);
                frame.render_widget(paragraph, popup);
            }
            Modal::Doctor(report) => {
                let overall_style = match report.overall {
                    DoctorSeverity::Ok => Style::new().fg(Color::Green).bold(),
                    DoctorSeverity::Warn => Style::new().fg(Color::Yellow).bold(),
                    DoctorSeverity::Error => Style::new().fg(Color::Red).bold(),
                };
                let mut lines = vec![
                    Line::from(vec![
                        Span::styled(
                            format!("紫垣 v{} ({}/{})  ", report.version, report.os, report.arch),
                            Style::new().fg(GOLD).bold(),
                        ),
                        Span::styled(
                            format!(
                                "总评：{}（正常 {} · 提示 {} · 错误 {}）",
                                report.overall.label(),
                                report.ok_count,
                                report.warn_count,
                                report.error_count
                            ),
                            overall_style,
                        ),
                    ]),
                    Line::from(format!("工作区：{}", report.workspace)).dim(),
                    Line::default(),
                ];
                for check in &report.checks {
                    let sev_style = match check.severity {
                        DoctorSeverity::Ok => Style::new().fg(Color::Green).bold(),
                        DoctorSeverity::Warn => Style::new().fg(Color::Yellow).bold(),
                        DoctorSeverity::Error => Style::new().fg(Color::Red).bold(),
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("[{}] ", check.severity.label()), sev_style),
                        Span::styled(format!("{}：", check.title), Style::new().fg(GOLD)),
                        Span::raw(check.summary.clone()),
                    ]));
                }
                lines.push(Line::default());
                lines.push(
                    Line::from("严格只读，不创建 .ziyuan/ 且绝不回显密文 · 按 r 刷新，其他键关闭")
                        .dim(),
                );
                let width = 86u16.min(area.width);
                let paragraph = Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal_block("脉案自检 · 环境与配置诊断".into()));
                // `Paragraph::line_count` 在中英文混排折行时可能少计 1-2 行，预留余量避免末行被裁切。
                let height = (paragraph.line_count(width) as u16)
                    .saturating_add(2)
                    .min(area.height);
                let popup = centered(area, width, height);
                frame.render_widget(Clear, popup);
                frame.render_widget(paragraph, popup);
            }
            Modal::QaJump {
                project,
                issues,
                selected,
            } => {
                let items: Vec<ListItem> = issues
                    .iter()
                    .map(|issue| {
                        let loc = if issue.paragraph.is_empty() {
                            issue.block.clone()
                        } else {
                            format!("{} / {}", issue.block, issue.paragraph)
                        };
                        ListItem::new(format!("[{loc}] {} — {}", issue.code, issue.message))
                    })
                    .collect();
                let width = 86u16.min(area.width);
                let height = (items.len() as u16 + 2).clamp(5, 22).min(area.height);
                let popup = centered(area, width, height);
                frame.render_widget(Clear, popup);
                let mut state = ListState::default().with_selected(Some(*selected));
                frame.render_stateful_widget(
                    List::new(items)
                        .block(modal_block(format!(
                            "整书确定性 QA 问题跳转 · {project}（共 {} 条 · Enter 定位）",
                            issues.len()
                        )))
                        .highlight_style(Style::new().fg(Color::Black).bg(GOLD).bold())
                        .highlight_symbol("▶ "),
                    popup,
                    &mut state,
                );
            }
            Modal::BatchEnqueue {
                project,
                limit,
                preview,
                ..
            } => {
                let mut lines = vec![
                    Line::from(vec![
                        Span::styled("类型：", Style::new().fg(GOLD)),
                        Span::styled(format!("◀ {} ▶", preview.kind_label), Style::new().bold()),
                        Span::raw(format!("   单次上限：{limit} 块（-/+ 调整，Tab 切换类型）"))
                            .dim(),
                    ]),
                    Line::from(vec![
                        Span::styled("预览：", Style::new().fg(GOLD)),
                        Span::raw(format!(
                            "符合 {} 块，本次拟入队 {} 块{} · 预计 {} 件诏令 · 原文 {} 字",
                            preview.total_matching,
                            preview.selected_count,
                            if preview.truncated {
                                "（已按上限截断）"
                            } else {
                                ""
                            },
                            preview.estimated_tasks,
                            preview.total_source_chars
                        )),
                    ]),
                    Line::from(vec![
                        Span::styled("估算：", Style::new().fg(GOLD)),
                        Span::raw(format!(
                            "输入约 {} / 输出约 {} tokens（粗略参考，非账单）",
                            preview.estimated_input_tokens, preview.estimated_output_tokens
                        )),
                    ]),
                    Line::from(vec![
                        Span::styled("指纹：", Style::new().fg(GOLD)),
                        Span::styled(
                            preview.fingerprint.clone(),
                            Style::new().fg(Color::Cyan).bold(),
                        ),
                    ]),
                    Line::default(),
                ];
                if preview.candidates.is_empty() {
                    lines.push(Line::from(Span::styled(
                        "当前筛选条件下没有可入队的空闲块（按 Tab 可切换批量初译 / 双路审校）。",
                        Style::new().fg(Color::Yellow),
                    )));
                } else {
                    const MAX_PREVIEW_ROWS: usize = 10;
                    for cand in preview.candidates.iter().take(MAX_PREVIEW_ROWS) {
                        lines.push(Line::from(vec![
                            Span::styled(format!("  {} ", cand.block), Style::new().fg(GOLD)),
                            Span::raw(format!(
                                "[{}] {} · {} 段 / {} 字",
                                cand.state_label,
                                cand.chapter_title,
                                cand.paragraphs,
                                cand.source_chars
                            )),
                        ]));
                    }
                    if preview.candidates.len() > MAX_PREVIEW_ROWS {
                        lines.push(
                            Line::from(format!(
                                "  ……另余 {} 块",
                                preview.candidates.len() - MAX_PREVIEW_ROWS
                            ))
                            .dim(),
                        );
                    }
                }
                lines.push(Line::default());
                lines.push(
                    Line::from(
                        "仅将常规译书诏令入队，绝不自动执行或准奏；仍须批红、执行、审阅准奏与定稿。",
                    )
                    .dim(),
                );
                lines.push(
                    Line::from(if preview.candidates.is_empty() {
                        "Tab 切换类型 · -/+ 调上限 · r 刷新 · Esc 关闭"
                    } else {
                        "按 y 凭预览指纹确认入队 · Tab 切换类型 · -/+ 调上限 · Esc 关闭"
                    })
                    .dim(),
                );
                let width = 88u16.min(area.width);
                let paragraph = Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal_block(format!("受控批量译书推演 · {project}")));
                let height = (paragraph.line_count(width) as u16)
                    .saturating_add(2)
                    .min(area.height);
                let popup = centered(area, width, height);
                frame.render_widget(Clear, popup);
                frame.render_widget(paragraph, popup);
            }
        }
    }
}
