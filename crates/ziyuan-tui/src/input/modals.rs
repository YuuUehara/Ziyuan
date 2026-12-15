//! 弹窗按键分派：导航、滚动、取消与回滚／批量推演／帮助／版本／待查快捷操作。

mod submit;

pub(super) use submit::default_subordinate;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ziyuan_app::{RevertStatus, diagnose_workspace};
use ziyuan_core::{Department, TaskId};

use super::apply_note;
use crate::App;
use crate::app::{InputKind, Modal, text_input};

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
            Some(Modal::ReviewReportExport { .. }) => {
                let Some(Modal::ReviewReportExport {
                    project,
                    title,
                    summary_lines,
                    mut mode,
                    mut path,
                }) = self.modal.take()
                else {
                    return;
                };
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Tab => {
                        mode = mode.next();
                        let target_ext = mode.extension();
                        if let Some(stem) = path
                            .strip_suffix(".md")
                            .or_else(|| path.strip_suffix(".csv"))
                        {
                            path = format!("{stem}.{target_ext}");
                        }
                        self.modal = Some(Modal::ReviewReportExport {
                            project,
                            title,
                            summary_lines,
                            mode,
                            path,
                        });
                    }
                    KeyCode::Backspace => {
                        path.pop();
                        self.modal = Some(Modal::ReviewReportExport {
                            project,
                            title,
                            summary_lines,
                            mode,
                            path,
                        });
                    }
                    KeyCode::Char(c)
                        if !key
                            .modifiers
                            .contains(ratatui::crossterm::event::KeyModifiers::CONTROL) =>
                    {
                        path.push(c);
                        self.modal = Some(Modal::ReviewReportExport {
                            project,
                            title,
                            summary_lines,
                            mode,
                            path,
                        });
                    }
                    KeyCode::Enter => {
                        self.export_human_review_report(&project, mode, &path);
                    }
                    _ => {
                        self.modal = Some(Modal::ReviewReportExport {
                            project,
                            title,
                            summary_lines,
                            mode,
                            path,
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
            | Modal::CrossIssues { .. }
            | Modal::ReviewReportExport { .. } => {}
        }
        if key.code == KeyCode::Enter && matches!(self.modal, Some(Modal::Input { .. })) {
            self.submit_input();
        }
    }
}
