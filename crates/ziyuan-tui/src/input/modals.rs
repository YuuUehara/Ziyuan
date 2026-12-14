//! 弹窗按键处理：输入提交、选项列表、二次确认、安全回滚与脉案自检刷新。

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::collections::BTreeSet;
use std::path::Path;
use ziyuan_app::{ABOLITION_NOTE, AddedSubtask, RevertStatus, diagnose_workspace, skipped_note};
use ziyuan_core::{AgentId, Capability, Department, GovernanceMode, Office, Seal, TaskId};

use super::apply_note;
use crate::App;
use crate::app::{
    ChooseKind, ConfirmKind, InputKind, Modal, appointable, drawable, nominable, text_input,
};

impl App {
    pub(crate) fn modal_key(&mut self, key: KeyEvent) {
        match self.modal {
            Some(Modal::BlockVersions { .. }) => {
                let Some(Modal::BlockVersions {
                    project,
                    block,
                    versions,
                    mut selected,
                    mut diff_title,
                    mut diff_lines,
                }) = self.modal.take()
                else {
                    return;
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {}
                    KeyCode::Up | KeyCode::Char('k') => {
                        if !versions.is_empty() {
                            selected = selected.saturating_sub(1);
                            let vid = versions[selected].id.clone();
                            let (t, l) = self.build_human_version_diff(&project, &block, &vid);
                            diff_title = Some(t);
                            diff_lines = l;
                        }
                        self.modal = Some(Modal::BlockVersions {
                            project,
                            block,
                            versions,
                            selected,
                            diff_title,
                            diff_lines,
                        });
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if !versions.is_empty() {
                            selected = (selected + 1).min(versions.len() - 1);
                            let vid = versions[selected].id.clone();
                            let (t, l) = self.build_human_version_diff(&project, &block, &vid);
                            diff_title = Some(t);
                            diff_lines = l;
                        }
                        self.modal = Some(Modal::BlockVersions {
                            project,
                            block,
                            versions,
                            selected,
                            diff_title,
                            diff_lines,
                        });
                    }
                    KeyCode::Enter => {
                        if let Some(v) = versions.get(selected) {
                            let (t, l) = self.build_human_version_diff(&project, &block, &v.id);
                            diff_title = Some(t);
                            diff_lines = l;
                        }
                        self.modal = Some(Modal::BlockVersions {
                            project,
                            block,
                            versions,
                            selected,
                            diff_title,
                            diff_lines,
                        });
                    }
                    _ => {
                        self.modal = Some(Modal::BlockVersions {
                            project,
                            block,
                            versions,
                            selected,
                            diff_title,
                            diff_lines,
                        });
                    }
                }
                return;
            }
            Some(Modal::CrossIssues { .. }) => {
                let Some(Modal::CrossIssues {
                    project,
                    issues,
                    mut selected,
                }) = self.modal.take()
                else {
                    return;
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {}
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = selected.saturating_sub(1);
                        self.modal = Some(Modal::CrossIssues {
                            project,
                            issues,
                            selected,
                        });
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if !issues.is_empty() {
                            selected = (selected + 1).min(issues.len() - 1);
                        }
                        self.modal = Some(Modal::CrossIssues {
                            project,
                            issues,
                            selected,
                        });
                    }
                    KeyCode::Char('a') => {
                        self.modal = Some(text_input(InputKind::HumanIssueAdd, String::new(), 0));
                    }
                    KeyCode::Char('x') => {
                        if let Some(issue) = issues.get(selected).cloned() {
                            self.resolve_human_issue(&project, &issue);
                        } else {
                            self.modal = Some(Modal::CrossIssues {
                                project,
                                issues,
                                selected,
                            });
                        }
                    }
                    KeyCode::Char('r' | 'R') => self.open_human_issues(),
                    _ => {
                        self.modal = Some(Modal::CrossIssues {
                            project,
                            issues,
                            selected,
                        });
                    }
                }
                return;
            }
            Some(Modal::Help { ref mut scroll }) => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('?' | 'q') => self.modal = None,
                    KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(8),
                    KeyCode::PageDown => *scroll = scroll.saturating_add(8),
                    KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                    _ => {}
                }
                return;
            }
            Some(Modal::Notice(_)) => {
                self.modal = None;
                return;
            }
            Some(Modal::Doctor(_)) => {
                if matches!(key.code, KeyCode::Char('r' | 'R')) {
                    let report = diagnose_workspace(&self.config.root);
                    self.modal = Some(Modal::Doctor(report));
                    self.info("脉案自检已刷新（严格只读）");
                } else {
                    self.modal = None;
                }
                return;
            }
            Some(Modal::Confirm(_)) => {
                let Some(Modal::Confirm(kind)) = self.modal.take() else {
                    return;
                };
                if matches!(key.code, KeyCode::Char('y' | 'Y')) {
                    self.confirm(kind);
                }
                return;
            }
            Some(Modal::Revert(_)) => {
                let Some(Modal::Revert(report)) = self.modal.take() else {
                    return;
                };
                let actionable =
                    report.safe && report.files.iter().any(|f| f.status == RevertStatus::Ready);
                if actionable && matches!(key.code, KeyCode::Char('y' | 'Y')) {
                    let root = self.config.root.clone();
                    let task = TaskId(report.task);
                    let version = report.version;
                    self.mutate(
                        |s| s.revert_changes(task, &root, Some(&version)),
                        |done| {
                            let base = if done.skipped > 0 {
                                format!(
                                    "诏令 #{} 安全回滚完成：恢复 {} 个文件，跳过 {} 个已恢复文件",
                                    done.task, done.reverted, done.skipped
                                )
                            } else {
                                format!(
                                    "诏令 #{} 安全回滚完成：已恢复 {} 个文件",
                                    done.task, done.reverted
                                )
                            };
                            apply_note(base, &done.problems)
                        },
                    );
                }
                return;
            }
            Some(Modal::BatchEnqueue { .. }) => {
                let Some(Modal::BatchEnqueue {
                    project,
                    kind,
                    limit,
                    preview,
                }) = self.modal.take()
                else {
                    return;
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {}
                    KeyCode::Tab | KeyCode::Char('t' | 'T') => {
                        let next_kind = match kind {
                            ziyuan_app::translation::BatchKind::Translate => {
                                ziyuan_app::translation::BatchKind::Review
                            }
                            ziyuan_app::translation::BatchKind::Review => {
                                ziyuan_app::translation::BatchKind::Translate
                            }
                        };
                        self.refresh_human_batch_preview(project, next_kind, limit);
                    }
                    KeyCode::Char('-') | KeyCode::Left | KeyCode::Char('h') => {
                        let next_limit = if limit <= 5 { 1 } else { limit - 5 };
                        self.refresh_human_batch_preview(project, kind, next_limit);
                    }
                    KeyCode::Char('+' | '=') | KeyCode::Right | KeyCode::Char('l') => {
                        let next_limit = if limit == 1 {
                            5
                        } else {
                            (limit + 5).min(ziyuan_app::translation::MAX_BATCH_LIMIT)
                        };
                        self.refresh_human_batch_preview(project, kind, next_limit);
                    }
                    KeyCode::Char('r' | 'R') => {
                        self.refresh_human_batch_preview(project, kind, limit);
                    }
                    KeyCode::Char('y' | 'Y') => {
                        if preview.candidates.is_empty() {
                            self.info("当前筛选条件下没有可入队的空闲块（按 Tab 可切换批量类型）");
                            self.modal = Some(Modal::BatchEnqueue {
                                project,
                                kind,
                                limit,
                                preview,
                            });
                        } else {
                            self.confirm_human_batch_issue(
                                project,
                                kind,
                                limit,
                                preview.fingerprint,
                            );
                        }
                    }
                    _ => {
                        self.modal = Some(Modal::BatchEnqueue {
                            project,
                            kind,
                            limit,
                            preview,
                        });
                    }
                }
                return;
            }
            _ => {}
        }
        let count = match &self.modal {
            Some(Modal::Choose { kind, .. }) => self.options(*kind).len().max(1),
            Some(Modal::QaJump { issues, .. }) => issues.len().max(1),
            _ => 1,
        };
        let Some(modal) = &mut self.modal else {
            return;
        };
        if key.code == KeyCode::Esc {
            self.modal = None;
            return;
        }
        match modal {
            Modal::Input {
                kind,
                text,
                department,
                scope,
                tools,
                field,
            } => {
                let two_field = matches!(kind, InputKind::FollowUp(_) | InputKind::ResumeFailed(_));
                let multi = matches!(
                    kind,
                    InputKind::Edict
                        | InputKind::FromPlan(_)
                        | InputKind::Revise(_)
                        | InputKind::DagAdd(_)
                        | InputKind::FollowUp(_)
                        | InputKind::ResumeFailed(_)
                );
                let switch_dept = matches!(
                    kind,
                    InputKind::Edict | InputKind::Recruit | InputKind::FollowUp(_)
                );
                let field_count: u8 = if two_field { 2 } else { 3 };
                let target = match (multi, *field) {
                    (true, 1) => scope,
                    (true, 2) if !two_field => tools,
                    _ => text,
                };
                match key.code {
                    KeyCode::Char(c) => target.push(c),
                    KeyCode::Backspace => {
                        target.pop();
                    }
                    KeyCode::Tab if switch_dept => {
                        *department = (*department + 1) % Department::ALL.len()
                    }
                    KeyCode::BackTab if switch_dept => {
                        *department =
                            (*department + Department::ALL.len() - 1) % Department::ALL.len()
                    }
                    KeyCode::Up if multi => *field = (*field + field_count - 1) % field_count,
                    KeyCode::Down if multi => *field = (*field + 1) % field_count,
                    _ => {}
                }
            }
            Modal::Choose { selected, .. } => match key.code {
                KeyCode::Up | KeyCode::Char('k') => *selected = (*selected + count - 1) % count,
                KeyCode::Down | KeyCode::Char('j') => *selected = (*selected + 1) % count,
                KeyCode::Enter => self.submit_choice(),
                _ => {}
            },
            Modal::QaJump { selected, .. } => match key.code {
                KeyCode::Up | KeyCode::Char('k') => *selected = (*selected + count - 1) % count,
                KeyCode::Down | KeyCode::Char('j') => *selected = (*selected + 1) % count,
                KeyCode::Enter => {
                    if let Some(Modal::QaJump {
                        issues, selected, ..
                    }) = self.modal.take()
                        && let Some(issue) = issues.get(selected)
                    {
                        self.jump_human_to(&issue.block, &issue.paragraph);
                    }
                }
                _ => {}
            },
            // 已在本函数开头处理。
            Modal::Confirm(_)
            | Modal::Notice(_)
            | Modal::Revert(_)
            | Modal::Doctor(_)
            | Modal::BatchEnqueue { .. }
            | Modal::Help { .. }
            | Modal::BlockVersions { .. }
            | Modal::CrossIssues { .. } => {}
        }
        if key.code == KeyCode::Enter && matches!(self.modal, Some(Modal::Input { .. })) {
            self.submit_input();
        }
    }

    pub(crate) fn submit_input(&mut self) {
        let Some(Modal::Input {
            kind,
            text,
            department,
            scope,
            tools,
            field,
        }) = self.modal.take()
        else {
            return;
        };
        if matches!(kind, InputKind::HumanIssueAdd) {
            self.add_human_issue(text);
            return;
        }
        if matches!(kind, InputKind::HumanEdit) {
            self.set_human_paragraph(text);
            self.info(
                "这一段已改，按 s 保存。改过的字会去掉本段的注音、着重、粗体和斜体，那些标记请到网页里改",
            );
            return;
        }
        let text = text.trim().to_owned();
        let department_index = department;
        let department = Department::ALL[department_index];
        match kind {
            InputKind::Edict if text.is_empty() => {
                self.error("内容不能为空");
            }
            InputKind::Edict => {
                let seal = match edict_seal(&self.config.root, &scope, &tools) {
                    Ok(seal) => seal,
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field,
                        });
                        return;
                    }
                };
                if let Some(id) = self.mutate(
                    |s| Ok(s.issue(department, text, seal)?.id),
                    |id| format!("诏令 #{} 已入队（按 r 执行）", id.0),
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::FromPlan(plan_task) => {
                let seal = match edict_seal(&self.config.root, &scope, &tools) {
                    Ok(seal) if seal.capabilities.contains(&Capability::WriteFile) => seal,
                    Ok(_) => {
                        self.error("依条陈授写权须包含 write_file");
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field,
                        });
                        return;
                    }
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field,
                        });
                        return;
                    }
                };
                let run_tests = seal.capabilities.contains(&Capability::RunTests);
                let scope_override = (!scope.trim().is_empty()).then_some(seal.scope);
                let root = self.config.root.clone();
                if let Some(id) = self.mutate(
                    |s| {
                        Ok(
                            s.issue_from_plan(plan_task, &root, scope_override, run_tests, text)?
                                .0
                                .id,
                        )
                    },
                    |id| {
                        format!(
                            "已依条陈 #{} 下发工部诏令 #{}（按 r 执行）",
                            plan_task.0, id.0
                        )
                    },
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::Revise(source_task) => {
                let seal = match edict_seal(&self.config.root, &scope, &tools) {
                    Ok(seal) if seal.capabilities.contains(&Capability::WriteFile) => seal,
                    Ok(_) => {
                        self.error("打回修订工部诏令须包含 write_file");
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field,
                        });
                        return;
                    }
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field,
                        });
                        return;
                    }
                };
                let run_tests = Some(seal.capabilities.contains(&Capability::RunTests));
                let scope_override = (!scope.trim().is_empty()).then_some(seal.scope);
                let root = self.config.root.clone();
                if let Some(id) = self.mutate(
                    |s| {
                        Ok(
                            s.issue_revision(source_task, &root, scope_override, run_tests, text)?
                                .0
                                .id,
                        )
                    },
                    |id| {
                        format!(
                            "已打回诏令 #{} 下发工部修订诏令 #{}（按 r 执行）",
                            source_task.0, id.0
                        )
                    },
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::FollowUp(source_task) => {
                if text.is_empty() {
                    self.error("续问内容不能为空");
                    self.modal = Some(Modal::Input {
                        kind,
                        text,
                        department: department_index,
                        scope,
                        tools,
                        field: 0,
                    });
                    return;
                }
                let scope_override: Option<Vec<String>> = {
                    let parts: Vec<String> = scope
                        .split([',', '，'])
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect();
                    (!parts.is_empty()).then_some(parts)
                };
                let root = self.config.root.clone();
                if let Some(id) = self.mutate(
                    |s| {
                        Ok(s.issue_follow_up(
                            source_task,
                            &root,
                            Some(department),
                            scope_override.clone(),
                            text.clone(),
                        )?
                        .0
                        .id)
                    },
                    |id| {
                        format!(
                            "已依前件 #{} 下发{}只读续问诏令 #{}（按 r 执行）",
                            source_task.0,
                            department.label(),
                            id.0
                        )
                    },
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::ResumeFailed(source_task) => {
                let scope_override: Option<Vec<String>> = {
                    let parts: Vec<String> = scope
                        .split([',', '，'])
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect();
                    (!parts.is_empty()).then_some(parts)
                };
                let root = self.config.root.clone();
                if let Some((id, _)) = self.mutate(
                    |s| {
                        let (edict, draft) = s.issue_resume_failed(
                            source_task,
                            &root,
                            scope_override.clone(),
                            text.clone(),
                        )?;
                        Ok((edict.id, draft.department))
                    },
                    |(id, dept)| {
                        format!(
                            "已续办中断诏令 #{}，下发{}新诏令 #{}（按 r 执行）",
                            source_task.0,
                            dept.label(),
                            id.0
                        )
                    },
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::Recruit => {
                self.mutate(
                    |s| {
                        let id = s.recruit((!text.is_empty()).then_some(text), department)?;
                        Ok((id, s.court().agent(id).expect("刚招募").name.clone()))
                    },
                    |(id, name)| format!("已招募官员 #{} {name}（按 p 授官）", id.0),
                );
            }
            InputKind::Rename(agent) => {
                let court = self.court();
                let now = [
                    court.agent(agent).map_or(String::new(), |a| a.name.clone()),
                    court.courtesy_name(agent),
                    court.art_name(agent),
                ];
                let words: Vec<&str> = text.split_whitespace().collect();
                if words.len() != 3 {
                    self.error("请依次写姓名、字、号，以空格分开");
                    return;
                }
                // 与现在相同的项不改。
                let [name, courtesy, art] =
                    [0, 1, 2].map(|i| (words[i] != now[i]).then(|| words[i].to_owned()));
                if let Some(note) = self.mutate(
                    |s| s.rename(agent, name, courtesy, art),
                    |_| format!("官员 #{} 易名", agent.0),
                ) {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            InputKind::Review(task, verdict) => {
                self.mutate(
                    |s| s.review(task, verdict, text),
                    |_| format!("诏令 #{} 评定为{}", task.0, verdict.label()),
                );
            }
            InputKind::FilterEdicts => {
                let trimmed = text.trim().to_owned();
                self.set_edict_filter(trimmed.clone());
                if trimmed.is_empty() {
                    self.info("已清除诏令筛选");
                } else {
                    let count = self.task_order().len();
                    self.info(format!(
                        "诏令筛选「{trimmed}」：匹配 {count} 条（按 Esc 清除）"
                    ));
                }
            }
            InputKind::Records => {
                let records = self.court().records();
                let found = ziyuan_core::find_records(&records, &text);
                let mut note = if text.is_empty() {
                    format!("翰林院实录 · 共 {} 件（最近 10 件）", records.len())
                } else {
                    format!("翰林院实录 ·「{text}」相符 {} 件", found.len())
                };
                for r in found.iter().take(10) {
                    let summary: String = r.summary.chars().take(60).collect();
                    let more = if r.summary.chars().count() > 60 {
                        "…"
                    } else {
                        ""
                    };
                    note.push_str(&format!(
                        "\n\n#{} {}（{}）· {}：{}\n  {}{more}",
                        r.task.0,
                        r.department.label(),
                        if r.handler.is_empty() {
                            "已削籍"
                        } else {
                            &r.handler
                        },
                        r.verdict,
                        r.edict,
                        summary.replace('\n', " "),
                    ));
                }
                if found.is_empty() {
                    note.push_str("\n\n无相符的实录");
                }
                self.modal = Some(Modal::Notice(note));
            }
            InputKind::Skip(task) => {
                let parsed: Result<Vec<u32>, _> = text
                    .split([',', '，', ' ', '、'])
                    .filter(|n| !n.is_empty())
                    .map(str::parse)
                    .collect();
                let Ok(skipped) = parsed else {
                    self.error("段号须是数字，以逗号分隔");
                    return;
                };
                let root = self.config.root.clone();
                self.mutate(
                    |s| s.apply_changes(task, &root, skipped.clone()),
                    |problems| {
                        apply_note(
                            format!(
                                "诏令 #{} 准奏，改动已写入项目{}",
                                task.0,
                                skipped_note(&skipped)
                            ),
                            problems,
                        )
                    },
                );
            }
            InputKind::HumanEdit | InputKind::HumanIssueAdd => {}
            InputKind::DagAdd(parent) => {
                if text.is_empty() {
                    self.error("子诏令内容不能为空");
                    self.modal = Some(Modal::Input {
                        kind,
                        text,
                        department: department_index,
                        scope,
                        tools,
                        field: 0,
                    });
                    return;
                }
                let worker = match parse_worker_id(self.court(), parent, &scope) {
                    Ok(id) => id,
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field: 1,
                        });
                        return;
                    }
                };
                let dependencies = match parse_task_ids(&tools) {
                    Ok(deps) => deps,
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(Modal::Input {
                            kind,
                            text,
                            department: department_index,
                            scope,
                            tools,
                            field: 2,
                        });
                        return;
                    }
                };
                let added = AddedSubtask {
                    worker,
                    text,
                    dependencies,
                    attempts: None,
                    deadline: None,
                    budget: None,
                    artifact: None,
                    approval_required: false,
                    idempotency_key: None,
                };
                if let Some(id) = self.mutate(
                    |s| s.dag_add_subtask(parent, added.clone()),
                    |id| format!("已向原诏令 #{} 追加子诏令 #{}（按 r 执行）", parent.0, id.0),
                ) {
                    self.selected_task = Some(id);
                    self.detail_scroll = 0;
                }
            }
            InputKind::DagDeps(subtask) => {
                let deps = match parse_task_ids(&text) {
                    Ok(deps) => deps,
                    Err(reason) => {
                        self.error(reason);
                        self.modal = Some(text_input(kind, text, department_index));
                        return;
                    }
                };
                self.mutate(
                    |s| s.dag_update_deps(subtask, deps.clone()),
                    |_| {
                        if deps.is_empty() {
                            format!("子诏令 #{} 的前置依赖已清空", subtask.0)
                        } else {
                            let list = deps
                                .iter()
                                .map(|d| format!("#{}", d.0))
                                .collect::<Vec<_>>()
                                .join("、");
                            format!("子诏令 #{} 的前置依赖已改为 {list}", subtask.0)
                        }
                    },
                );
            }
        }
    }

    pub(crate) fn confirm(&mut self, kind: ConfirmKind) {
        match kind {
            ConfirmKind::Purge(agent) => {
                self.mutate(
                    |s| s.purge(agent),
                    |_| format!("官员 #{} 革职，削去仕籍，永不叙用", agent.0),
                );
            }
            ConfirmKind::Cane(agent) => {
                if let Some(note) =
                    self.mutate(|s| s.cane(agent), |_| format!("官员 #{} 受廷杖", agent.0))
                {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            ConfirmKind::HumanSubmit { .. } => self.submit_human(),
            ConfirmKind::HumanApprove { .. } => self.approve_human(),
            ConfirmKind::HumanFinalize { .. } => self.finalize_human(),
        }
    }

    pub(crate) fn submit_choice(&mut self) {
        let Some(Modal::Choose { kind, selected }) = self.modal.take() else {
            return;
        };
        match kind {
            ChooseKind::Reform => {
                let mode = GovernanceMode::ALL[selected];
                if mode == GovernanceMode::DirectRule
                    && self.court().mode() == GovernanceMode::Chancellor
                {
                    self.modal = Some(Modal::Choose {
                        kind: ChooseKind::Abolish,
                        selected: 0,
                    });
                    return;
                }
                if let Some(note) =
                    self.mutate(|s| s.reform(mode), |_| format!("制度改为{}", mode.label()))
                {
                    self.modal = Some(Modal::Notice(note.to_owned()));
                }
            }
            ChooseKind::Appoint(agent) => {
                let Some(&office) = appointable(self.court(), agent).get(selected) else {
                    return;
                };
                if let Some(Some(note)) = self.mutate(
                    |s| s.appoint(agent, office),
                    |_| format!("任命官员 #{} 为{}", agent.0, office.label()),
                ) {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            ChooseKind::Nominate => {
                if let Some(&office) = nominable(self.court()).get(selected) {
                    self.start_nomination(office);
                }
            }
            ChooseKind::Lots => {
                let Some(&office) = drawable(self.court()).get(selected) else {
                    return;
                };
                if let Some((_, note)) = self.mutate(
                    |s| s.draw_lots(office),
                    |(agent, _)| format!("枚卜得 #{}，任{}", agent.0, office.label()),
                ) {
                    self.modal = Some(Modal::Notice(note));
                }
            }
            ChooseKind::Abolish if selected == 0 => {
                let mode = GovernanceMode::DirectRule;
                if let Some(note) =
                    self.mutate(|s| s.reform(mode), |_| format!("制度改为{}", mode.label()))
                {
                    self.modal = Some(Modal::Notice(note.to_owned()));
                }
            }
            ChooseKind::Abolish => {
                if let Some(summary) = self.mutate(
                    |s| s.abolish_chancellery(),
                    |_| "罢中书省，株连百官，废相亲政".into(),
                ) {
                    self.modal = Some(Modal::Notice(format!("{summary}\n\n{ABOLITION_NOTE}")));
                }
            }
            ChooseKind::Template => {
                let Some((name, t, _)) = self.court().templates().into_iter().nth(selected) else {
                    return;
                };
                let issued = self.mutate(
                    |s| s.issue_templated(&name, t.department, t.text, t.seal),
                    |e| format!("诏令 #{} 按模板「{name}」入队（按 r 执行）", e.id.0),
                );
                if let Some(edict) = issued {
                    self.selected_task = Some(edict.id);
                }
            }
            ChooseKind::Redraft(task) => {
                let Some(worker) = self
                    .redraft_candidates(task)
                    .get(selected)
                    .map(|(id, _)| *id)
                else {
                    return;
                };
                self.mutate(
                    |s| s.redraft(task, worker, String::new()),
                    |_| format!("诏令 #{} 御笔改票（按 b 批红）", task.0),
                );
            }
        }
    }

    pub(crate) fn options(&self, kind: ChooseKind) -> Vec<String> {
        let mode = self.court().mode();
        match kind {
            ChooseKind::Reform => GovernanceMode::ALL
                .iter()
                .map(|m| m.label().to_owned())
                .collect(),
            ChooseKind::Appoint(agent) => appointable(self.court(), agent)
                .iter()
                .map(|o| format!("{}（{}）", o.label(), o.rank(mode)))
                .collect(),
            ChooseKind::Abolish => vec![
                "罢免丞相（留仕籍，可再起用）".to_owned(),
                "一键朱元璋（株连百官，革职削籍）".to_owned(),
            ],
            ChooseKind::Redraft(task) => self
                .redraft_candidates(task)
                .into_iter()
                .map(|(_, label)| label)
                .collect(),
            ChooseKind::Template => self
                .court()
                .templates()
                .into_iter()
                .map(|(name, t, builtin)| {
                    let origin = if builtin { "内置" } else { "自定" };
                    format!("{name}（{origin}·验收{}条）", t.criteria.len())
                })
                .collect(),
            ChooseKind::Nominate => nominable(self.court())
                .iter()
                .map(|o| format!("{}（{}）", o.label(), o.rank(mode)))
                .collect(),
            ChooseKind::Lots => drawable(self.court())
                .iter()
                .map(|o| {
                    let n = self.court().nomination_tally(*o).len();
                    format!("{}（{n} 人得票）", o.label())
                })
                .collect(),
        }
    }
}

/// 与命令行相同：工具按逗号分隔，`none` 为不授，留空为默认只读；范围须已存在，越界由治理层拒绝。
fn edict_seal(root: &Path, scope_text: &str, tools_text: &str) -> Result<Seal, String> {
    let mut seal = Seal::default();
    if !tools_text.trim().is_empty() {
        seal.capabilities = parse_tools(tools_text)?;
    }
    if !scope_text.trim().is_empty() {
        let mut scope = Vec::new();
        for part in scope_text.split([',', '，']) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if !root.join(part).exists() {
                return Err(format!("查阅范围不存在: {part}"));
            }
            scope.push(part.to_owned());
        }
        if scope.is_empty() {
            return Err("查阅范围不存在".into());
        }
        seal.scope = scope;
    }
    Ok(seal)
}

fn parse_tools(value: &str) -> Result<BTreeSet<Capability>, String> {
    if value == "none" {
        return Ok(BTreeSet::new());
    }
    value
        .split(',')
        .map(|name| {
            name.parse::<Capability>().map_err(|_| {
                format!("未知工具: {name}（可用：read_file、search_code、write_file、run_tests）")
            })
        })
        .collect()
}

fn parse_task_ids(raw: &str) -> Result<Vec<TaskId>, String> {
    let mut ids = Vec::new();
    for part in raw.split([',', '，', ' ', '、']) {
        let trimmed = part.trim().trim_start_matches('#');
        if trimmed.is_empty() {
            continue;
        }
        let n: u64 = trimmed
            .parse()
            .map_err(|_| format!("依赖子诏令 ID「{part}」须为正整数，以逗号分隔"))?;
        if n == 0 {
            return Err("依赖子诏令 ID 须为正整数".into());
        }
        ids.push(TaskId(n));
    }
    Ok(ids)
}

pub(super) fn default_subordinate(
    court: &ziyuan_governance::Court,
    dept: Department,
) -> Option<AgentId> {
    court
        .agents()
        .find(|a| {
            matches!(
                court.office_of(a.id),
                Some(Office::ViceMinister(d) | Office::Clerk(d)) if d == dept
            )
        })
        .map(|a| a.id)
}

fn parse_worker_id(
    court: &ziyuan_governance::Court,
    parent: TaskId,
    raw: &str,
) -> Result<AgentId, String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.is_empty() {
        let dept = court
            .task(parent)
            .ok_or_else(|| format!("查无原诏令 #{}", parent.0))?
            .edict
            .department;
        return default_subordinate(court, dept)
            .ok_or_else(|| format!("{}尚无在任下属，请先招募任命或手填承办官 ID", dept.label()));
    }
    let id: u64 = trimmed
        .parse()
        .map_err(|_| format!("承办官 ID「{raw}」须为正整数"))?;
    if id == 0 {
        return Err("承办官 ID 须为正整数".into());
    }
    Ok(AgentId(id))
}
