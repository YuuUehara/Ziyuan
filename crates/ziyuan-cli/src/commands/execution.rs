//! 诏令下发、执行队列、改动审阅落盘、安全回滚与 GitHub 驿站。

use std::env;
use std::error::Error;
use std::io::{self, IsTerminal, Write};
use std::sync::Arc;
use ziyuan_app::{
    EXECUTOR_BUSY, HunkReview, RunUpdate, Session, WatchOptions, WatchUpdate, parse_hunk_reviews,
    render_diffs, seal_note, skipped_note, total_hunks,
};
use ziyuan_core::{AgentId, GovernanceMode, TaskId, missing_sections};
use ziyuan_governance::{ChangeState, TaskStatus};
use ziyuan_runtime::{CancelToken, Limits, Outcome, Scheduler, WorkerBackend};
use ziyuan_storage::{EventLog, ExecutorLock};

use crate::args::{Command, GitHubAction};
use crate::backend::{DEFAULT_LIMITS, worker_backend};
use crate::output::{StreamPrinter, changes_note, cost_note, print_draft, print_report};

pub(super) fn execute_edict_flow(
    session: &mut Session<EventLog>,
    command: Command,
) -> Result<(), Box<dyn Error>> {
    match command {
        Command::Edict {
            department,
            text,
            queue,
            mut seal,
            template,
        } => {
            // 先取得执行者锁再下诏，避免被拒绝的诏令残留在队列中。
            let executor = if queue { None } else { Some(lock_executor()?) };
            let edict = match template {
                None => session.issue(department, text, seal)?,
                Some(choice) => {
                    let defaults = session.court().template(&choice.name).ok_or(format!(
                        "翰林院没有模板「{}」；`ziyuan template` 查看",
                        choice.name
                    ))?;
                    if !choice.tools {
                        seal.capabilities = defaults.seal.capabilities;
                    }
                    if !choice.mcp {
                        seal.mcp = defaults.seal.mcp;
                    }
                    if !choice.scope {
                        seal.scope = defaults.seal.scope;
                    }
                    let department = if choice.department {
                        department
                    } else {
                        defaults.department
                    };
                    // 命令行给出的内容附在模板内容之后。
                    let text = match defaults.text.chars().last() {
                        _ if text.trim().is_empty() => defaults.text,
                        Some(c) if c.is_ascii_alphanumeric() => format!("{} {text}", defaults.text),
                        _ => format!("{}{text}", defaults.text),
                    };
                    session.issue_templated(&choice.name, department, text, seal)?
                }
            };
            let backend = if queue { None } else { Some(worker_backend()?) };
            if let Some(backend) = &backend
                && session.court().mode() == GovernanceMode::Cabinet
            {
                // 皇帝亲自下诏并立即执行：内阁票拟后当即批红。
                session.draft(edict.id, backend.as_ref())?;
                print_draft(session, edict.id);
                if session.court().in_retreat() {
                    println!("陛下修道，司礼监代批红。");
                } else {
                    session.approve(edict.id)?;
                    println!("朱笔批红。");
                }
            }
            if queue {
                println!(
                    "诏令 #{} 已入队：{}{}",
                    edict.id.0,
                    edict.text,
                    seal_note(&edict.seal)
                );
            } else {
                let limits = Limits {
                    max_concurrent: 1,
                    ..DEFAULT_LIMITS
                };
                let backend = backend.expect("立即执行时已构造后端");
                run_tasks(session, Some(&[edict.id]), backend, limits)?;
            }
            drop(executor);
        }
        Command::EdictFromPlan {
            plan,
            scope,
            run_tests,
            queue,
            extra,
        } => {
            let executor = if queue { None } else { Some(lock_executor()?) };
            let scope_override = (!scope.is_empty()).then_some(scope);
            let (edict, draft) = session.issue_from_plan(
                plan,
                &env::current_dir()?,
                scope_override,
                run_tests,
                extra,
            )?;
            if draft.fallback_scope {
                println!(
                    "提示：未能从诏令 #{} 回奏中识别出具体路径，沿用原范围：{}（可用 --scope 收窄）。",
                    plan.0,
                    draft.scope.join("、")
                );
            } else if !draft.new_paths.is_empty() {
                println!(
                    "提示：拟新建文件 {} 尚不在盘上，已收拢到最近已存在父目录：{}。",
                    draft.new_paths.join("、"),
                    draft.scope.join("、")
                );
            }
            let backend = if queue { None } else { Some(worker_backend()?) };
            if let Some(backend) = &backend
                && session.court().mode() == GovernanceMode::Cabinet
            {
                session.draft(edict.id, backend.as_ref())?;
                print_draft(session, edict.id);
                if session.court().in_retreat() {
                    println!("陛下修道，司礼监代批红。");
                } else {
                    session.approve(edict.id)?;
                    println!("朱笔批红。");
                }
            }
            if queue {
                println!(
                    "已依条陈 #{} 下发工部诏令 #{}（入队）{}",
                    plan.0,
                    edict.id.0,
                    seal_note(&edict.seal)
                );
            } else {
                let limits = Limits {
                    max_concurrent: 1,
                    ..DEFAULT_LIMITS
                };
                let backend = backend.expect("立即执行时已构造后端");
                run_tasks(session, Some(&[edict.id]), backend, limits)?;
            }
            drop(executor);
        }
        Command::EdictRevise {
            source,
            scope,
            run_tests,
            queue,
            note,
        } => {
            let executor = if queue { None } else { Some(lock_executor()?) };
            let scope_override = (!scope.is_empty()).then_some(scope);
            let (edict, draft) = session.issue_revision(
                source,
                &env::current_dir()?,
                scope_override,
                run_tests,
                note,
            )?;
            if !draft.rejected_hunks.is_empty() {
                let list = draft
                    .rejected_hunks
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join("、");
                println!("提示：已附带上轮被驳回/御史建议驳回的第 {list} 段意见。");
            }
            let backend = if queue { None } else { Some(worker_backend()?) };
            if let Some(backend) = &backend
                && session.court().mode() == GovernanceMode::Cabinet
            {
                session.draft(edict.id, backend.as_ref())?;
                print_draft(session, edict.id);
                if session.court().in_retreat() {
                    println!("陛下修道，司礼监代批红。");
                } else {
                    session.approve(edict.id)?;
                    println!("朱笔批红。");
                }
            }
            if queue {
                println!(
                    "已打回诏令 #{} 下发工部修订诏令 #{}（入队）{}",
                    source.0,
                    edict.id.0,
                    seal_note(&edict.seal)
                );
            } else {
                let limits = Limits {
                    max_concurrent: 1,
                    ..DEFAULT_LIMITS
                };
                let backend = backend.expect("立即执行时已构造后端");
                run_tasks(session, Some(&[edict.id]), backend, limits)?;
            }
            drop(executor);
        }
        Command::EdictFollowUp {
            source,
            department,
            scope,
            queue,
            question,
        } => {
            let executor = if queue { None } else { Some(lock_executor()?) };
            let scope_override = (!scope.is_empty()).then_some(scope);
            let (edict, draft) = session.issue_follow_up(
                source,
                &env::current_dir()?,
                department,
                scope_override,
                question,
            )?;
            let backend = if queue { None } else { Some(worker_backend()?) };
            if let Some(backend) = &backend
                && session.court().mode() == GovernanceMode::Cabinet
            {
                session.draft(edict.id, backend.as_ref())?;
                print_draft(session, edict.id);
                if session.court().in_retreat() {
                    println!("陛下修道，司礼监代批红。");
                } else {
                    session.approve(edict.id)?;
                    println!("朱笔批红。");
                }
            }
            if queue {
                println!(
                    "已依前件 #{} 下发{}只读续问诏令 #{}（入队）{}",
                    source.0,
                    draft.department.label(),
                    edict.id.0,
                    seal_note(&edict.seal)
                );
            } else {
                let limits = Limits {
                    max_concurrent: 1,
                    ..DEFAULT_LIMITS
                };
                let backend = backend.expect("立即执行时已构造后端");
                run_tasks(session, Some(&[edict.id]), backend, limits)?;
            }
            drop(executor);
        }
        Command::EdictResumeFailed {
            source,
            scope,
            queue,
            note,
        } => {
            let executor = if queue { None } else { Some(lock_executor()?) };
            let scope_override = (!scope.is_empty()).then_some(scope);
            let (edict, draft) =
                session.issue_resume_failed(source, &env::current_dir()?, scope_override, note)?;
            let backend = if queue { None } else { Some(worker_backend()?) };
            if let Some(backend) = &backend
                && session.court().mode() == GovernanceMode::Cabinet
            {
                session.draft(edict.id, backend.as_ref())?;
                print_draft(session, edict.id);
                if session.court().in_retreat() {
                    println!("陛下修道，司礼监代批红。");
                } else {
                    session.approve(edict.id)?;
                    println!("朱笔批红。");
                }
            }
            if queue {
                println!(
                    "已续办中断诏令 #{}，下发{}新诏令 #{}（入队）{}",
                    source.0,
                    draft.department.label(),
                    edict.id.0,
                    seal_note(&edict.seal)
                );
            } else {
                let limits = Limits {
                    max_concurrent: 1,
                    ..DEFAULT_LIMITS
                };
                let backend = backend.expect("立即执行时已构造后端");
                run_tasks(session, Some(&[edict.id]), backend, limits)?;
            }
            drop(executor);
        }
        Command::Run(limits, Some(options)) => {
            let _executor = lock_executor()?;
            hold_court(session, worker_backend()?, limits, &options)?;
        }
        Command::Run(limits, None) => {
            let _executor = lock_executor()?;
            let court = session.court();
            let tasks = court.runnable_tasks();
            let waiting = court.tasks().filter(|t| court.needs_approval(t)).count();
            let blocked: Vec<_> = court
                .tasks()
                .filter(|task| task.status.is_open())
                .filter_map(|task| {
                    court
                        .blocked_by(task)
                        .map(|dependency| (task.edict.id, dependency))
                })
                .map(|(task, dependency)| format!("#{}←#{}", task.0, dependency.0))
                .collect();
            if waiting > 0 && !court.in_retreat() {
                eprintln!(
                    "另有 {waiting} 件诏令待批红（`ziyuan approve <诏令ID|all>`），本次不执行。"
                );
            }
            // 修道期间待批红的诏令由司礼监在执行时代批红。
            if tasks.is_empty() && !(court.in_retreat() && waiting > 0) {
                if blocked.is_empty() {
                    println!("没有未结束的诏令。");
                } else {
                    println!(
                        "没有可执行的诏令：依赖受阻 {} 件（{}）。用 `ziyuan tasks` 查看，并撤销受阻子诏令后再汇总。",
                        blocked.len(),
                        blocked.join("、")
                    );
                }
            } else {
                run_tasks(session, None, worker_backend()?, limits)?;
            }
        }
        Command::Tasks => {
            let court = session.court();
            for task in court.tasks() {
                let name = |id: AgentId| court.agent(id).map_or("?", |a| a.name.as_str());
                let status = match &task.status {
                    TaskStatus::Pending if task.split.is_some() => {
                        match court.open_subtasks(task) {
                            0 => "待尚书汇总".to_owned(),
                            n => format!("分办中（{n} 件未结）"),
                        }
                    }
                    TaskStatus::Pending if court.needs_approval(task) => {
                        let label = if task.draft.is_some() {
                            "票拟"
                        } else {
                            "未票拟，旧例预拟"
                        };
                        match court.route_task(task) {
                            Ok(route) => format!("待批红（{label}：{}）", route.path.join(" → ")),
                            Err(e) => format!("待批红（票拟不成：{e}）"),
                        }
                    }
                    TaskStatus::Pending if court.blocked_by(task).is_some() => {
                        let blocker = court.blocked_by(task).expect("刚查过");
                        format!("受阻（先办 #{} 未成）", blocker.0)
                    }
                    TaskStatus::Pending => "待办".to_owned(),
                    TaskStatus::Assigned(w) => format!("已指派 {}（未结束）", name(*w)),
                    TaskStatus::Completed { worker, .. } => {
                        let review = match &task.review {
                            Some((verdict, _)) if task.proxied => {
                                format!("司礼监代批{}", verdict.label())
                            }
                            Some((verdict, _)) => verdict.label().to_owned(),
                            None => "待评定".to_owned(),
                        };
                        let censure = task
                            .censure
                            .as_ref()
                            .map_or(String::new(), |c| format!("；御史{}", c.verdict.label()));
                        // 礼部：回奏发回重写后仍不合体例的，照收并标注。
                        let style = match &task.status {
                            TaskStatus::Completed { summary, .. }
                                if !missing_sections(summary).is_empty() =>
                            {
                                "；体例不合"
                            }
                            _ => "",
                        };
                        format!(
                            "已完成（{}），{review}{censure}{style}{}",
                            name(*worker),
                            changes_note(task)
                        )
                    }
                    TaskStatus::Failed { reason, .. } => format!("失败：{reason}"),
                    TaskStatus::Cancelled => "已撤销".to_owned(),
                };
                let usage = if task.usage.total() > 0 {
                    format!("（{} tokens{}）", task.usage.total(), cost_note([task]))
                } else {
                    String::new()
                };
                let parent = task
                    .parent
                    .map_or(String::new(), |p| format!("↳ 分办自 #{} ", p.0));
                let flagged = match task.suspicions.len() {
                    0 => String::new(),
                    n => format!("（密报 {n} 条，`ziyuan flags {}`）", task.edict.id.0),
                };
                let debated = match task.debates.len() {
                    0 => String::new(),
                    n => format!("（廷议 {n} 场）"),
                };
                // 兵部：加急与驿传来处标在部门之前。
                let military = format!(
                    "{}{}",
                    if task.urgent {
                        "【八百里加急】"
                    } else {
                        ""
                    },
                    task.courier
                        .as_ref()
                        .map_or(String::new(), |c| format!("【驿传·{c}】"))
                ) + &task
                    .template
                    .as_ref()
                    .map_or(String::new(), |t| format!("【模板·{}】", t.name));
                println!(
                    "#{:<3} {parent}{military}{} {}  —  {}{flagged}{debated}{usage}",
                    task.edict.id.0,
                    task.edict.department.label(),
                    task.edict.text,
                    status
                );
            }
        }
        Command::Diff(task, side, plain) => {
            let entry = session
                .court()
                .task(task)
                .ok_or(format!("未记录下达的诏令 #{}", task.0))?;
            let Some(changes) = &entry.changes else {
                println!("诏令 #{} 没有呈报改动。", task.0);
                return Ok(());
            };
            println!("诏令 #{} 呈报改动{}：", task.0, changes_note(entry));
            println!(
                "验功所据：{}",
                ziyuan_app::test_evidence(entry, session.history()?)
            );
            let hunk_reviews = entry
                .censure
                .as_ref()
                .map(|c| parse_hunk_reviews(&c.note, total_hunks(&changes.files)))
                .unwrap_or_default();
            // 在终端且找到 git-delta 时经它显示（段头附段号）；管道、--plain 或 delta 出错时印统一 diff。
            let shown = !plain
                && io::stdout().is_terminal()
                && ziyuan_app::delta().is_some_and(|delta| {
                    io::stdout().flush().ok();
                    delta
                        .show(&ziyuan_app::unified_diff(&changes.files), side)
                        .map_err(|e| eprintln!("git-delta 显示失败，改印统一 diff：{e}"))
                        .is_ok()
                });
            if shown {
                if !hunk_reviews.is_empty() {
                    println!("都察院逐段意见：");
                    for review in hunk_reviews.values() {
                        println!(
                            "  第 {} 段 [{}]：{}",
                            review.hunk,
                            review.verdict.label(),
                            review.note
                        );
                    }
                }
            } else if plain || hunk_reviews.is_empty() {
                print!("{}", render_diffs(&changes.files).concat());
            } else {
                print_annotated_diffs(&render_diffs(&changes.files).concat(), &hunk_reviews);
            }
            if changes.state == ChangeState::Proposed {
                println!(
                    "逐段准奏：`ziyuan apply {} --skip <段号,…>` 驳回所列各段，其余落盘。",
                    task.0
                );
            }
        }
        Command::Apply(task, skipped, commit) => {
            let root = env::current_dir()?;
            let applied = |session: &Session<EventLog>| {
                session
                    .court()
                    .task(task)
                    .and_then(|t| t.changes.as_ref())
                    .is_some_and(|c| c.state == ChangeState::Applied)
            };
            // 已落盘而上次未能提交：`--commit` 只补提交（已有同一尾注的提交则认作已提交）。
            session.reload()?;
            if commit && skipped.is_empty() && applied(session) {
                println!("诏令 #{} 的改动早已落盘，补记提交。", task.0);
            } else {
                let problems = session.apply_changes(task, &root, skipped)?;
                // 清理诊断只走 stderr：写入已经成功，它不该混进 stdout 的结果行，
                // 也不该冒充失败。这里的打印是命令行的决定，运行库只把诊断交出来。
                for problem in &problems {
                    eprintln!(
                        "警告：未能清理临时文件或其租约 {}：{}",
                        problem.path.display(),
                        problem.message
                    );
                }
                let skipped = session
                    .court()
                    .task(task)
                    .and_then(|t| t.changes.as_ref())
                    .map_or(String::new(), |c| skipped_note(&c.skipped));
                println!(
                    "诏令已颁：准奏，诏令 #{} 的改动已写入项目{skipped}。",
                    task.0
                );
                if let Some(link) = session
                    .court()
                    .task(task)
                    .and_then(|t| t.translation.as_ref())
                    .filter(|l| l.kind.writes())
                {
                    let snapshot = ziyuan_app::translation::Translations::new(&root).auto_snapshot(
                        &link.project,
                        &link.block,
                        ziyuan_app::translation::VersionState::Approved,
                    );
                    crate::translation_commands::print_snapshot(&snapshot);
                }
            }
            if commit {
                let made = session.commit_applied(task, &root).map_err(|e| {
                    format!(
                        "改动已落盘，但未能提交：{e}（修好后可重跑 `ziyuan apply {} --commit` 补提交）",
                        task.0
                    )
                })?;
                println!(
                    "已记为 {} 提交 {}（只含本诏令落盘的文件）。",
                    made.vcs, made.id
                );
            }
        }
        Command::Discard(task) => {
            session.discard_changes(task)?;
            println!("诏令已颁：驳回诏令 #{} 的改动，未写入。", task.0);
        }
        _ => unreachable!("非诏令执行流命令"),
    }
    Ok(())
}

/// 兵部驿站 · GitHub。凭据只在 `ziyuan_github` 中使用，不经朝廷与模型。
pub(crate) fn github(
    session: &mut Session<EventLog>,
    action: GitHubAction,
) -> Result<(), Box<dyn Error>> {
    let hub = ziyuan_github::GitHub::from_env()?
        .ok_or("未设 ZIYUAN_GITHUB_REPO（owner/repo）与 ZIYUAN_GITHUB_TOKEN，驿站不通 GitHub")?;
    match action {
        GitHubAction::Pull {
            label,
            department,
            seal,
        } => {
            let report = session.github_pull(&hub, &label, department, &seal)?;
            for (edict, station, flags) in &report.queued {
                let note = if *flags > 0 {
                    format!("，锦衣卫密报 {flags} 条")
                } else {
                    String::new()
                };
                println!("驿传：诏令 #{} 自「{station}」入队{note}。", edict.id.0);
            }
            println!(
                "GitHub {}：标签「{label}」的 issue/PR {} 件，新入队 {} 件（只入队，执行请 `ziyuan run`）。",
                hub.repo(),
                report.issues,
                report.queued.len()
            );
        }
        GitHubAction::Reply(only) => {
            let tasks = match only {
                Some(task) => vec![task],
                None => session.github_replyable(&hub)?,
            };
            if tasks.is_empty() {
                println!(
                    "没有可回报的诏令（须经 GitHub 驿传入队、已评定、无未平反的密报、尚未回报）。"
                );
            }
            for task in tasks {
                let (number, url) = session.github_reply(&hub, task)?;
                println!("诏令 #{} 回奏已送回 #{number}：{url}", task.0);
            }
        }
        GitHubAction::PullRequest(task) => {
            let url = session.github_pull_request(&hub, task)?;
            println!("诏令 #{} 的改动已开为草稿 PR：{url}", task.0);
        }
    }
    Ok(())
}

/// 同一朝廷同一时刻只有一个进程执行诏令；入队、撤销、任免等不受限制。
pub(crate) fn lock_executor() -> Result<ExecutorLock, Box<dyn Error>> {
    EventLog::new(&env::current_dir()?)
        .try_lock_executor()?
        .ok_or_else(|| {
            format!("{EXECUTOR_BUSY}。可用 `edict --queue` 入队：常朝（`run --watch`）中随到随办，否则待其结束后 `ziyuan run`。").into()
        })
}

/// 在 Tokio 上执行 `tasks` 并逐件打印结局；有未完成的诏令时返回错误。
/// 执行 `tasks`；`None` 则反复执行全部可执行的诏令直到队列清空（分办的汇总随后接上）。
pub(crate) fn run_tasks(
    session: &mut Session<EventLog>,
    tasks: Option<&[TaskId]>,
    backend: Arc<dyn WorkerBackend>,
    limits: Limits,
) -> Result<(), Box<dyn Error>> {
    let scheduler = Scheduler::new(backend, limits);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let mut unfinished = 0;
    let mut finished = Vec::new();
    let result = runtime.block_on(async {
        let cancel = CancelToken::new();
        let on_interrupt = cancel.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("收到中断：撤销执行中的诏令，排队中的保留。");
                on_interrupt.cancel();
            }
        });
        let mut stream = StreamPrinter::new(io::stderr());
        let on_update = |update: RunUpdate<'_>| match update {
            RunUpdate::Assigned(_) => {}
            RunUpdate::Text { task, text } => stream.text(task, text),
            RunUpdate::ToolStarted {
                task,
                step,
                tool,
                summary,
            } => stream.tool_started(task, step, tool, summary),
            RunUpdate::ToolFinished {
                task,
                step,
                tool,
                ok,
                duration_ms,
            } => stream.tool_finished(task, step, tool, ok, duration_ms),
            RunUpdate::Finished(report) => {
                stream.finish(report.edict.id);
                if !matches!(report.outcome, Outcome::Completed(_)) {
                    unfinished += 1;
                }
                finished.push(report.edict.id);
                print_report(report);
            }
        };
        match tasks {
            Some(tasks) => session.run(tasks, &scheduler, &cancel, on_update).await,
            None => session.run_open(&scheduler, &cancel, on_update).await,
        }
    });
    for &task in &finished {
        let entry = session.court().task(task);
        if let Some(entry) = entry.filter(|t| t.changes.is_some()) {
            println!(
                "诏令 #{} 呈报改动{}：`ziyuan diff {0}` 查看，`ziyuan apply {0}` 准奏落盘，`ziyuan discard {0}` 驳回。",
                task.0,
                changes_note(entry)
            );
        }
    }
    // 超时或撤销后，阻塞中的模型请求可能仍未返回；不等待它们。
    runtime.shutdown_background();
    result?;
    if unfinished > 0 {
        return Err(format!("{unfinished} 件诏令未完成").into());
    }
    Ok(())
}

/// 常朝：常驻执行，直到 Ctrl-C 退朝（执行中的诏令撤销，排队的保留）。
pub(crate) fn hold_court(
    session: &mut Session<EventLog>,
    backend: Arc<dyn WorkerBackend>,
    limits: Limits,
    options: &WatchOptions,
) -> Result<(), Box<dyn Error>> {
    let scheduler = Scheduler::new(backend.clone(), limits);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let censor = if options.censor.is_some() {
        "办完自动请都察院复核"
    } else {
        "不自动复核"
    };
    println!(
        "常朝开始：每 {} 秒查看一次队列，{censor}；采纳与落盘仍须亲裁。Ctrl-C 退朝。",
        options.poll.as_secs()
    );
    let result = runtime.block_on(async {
        let cancel = CancelToken::new();
        let on_interrupt = cancel.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("退朝：撤销执行中的诏令，排队中的保留。");
                on_interrupt.cancel();
            }
        });
        let mut stream = StreamPrinter::new(io::stderr());
        let on_update = |update: WatchUpdate<'_>| match update {
            WatchUpdate::Run(RunUpdate::Assigned(_)) => {}
            WatchUpdate::Run(RunUpdate::Text { task, text }) => stream.text(task, text),
            WatchUpdate::Run(RunUpdate::ToolStarted {
                task,
                step,
                tool,
                summary,
            }) => stream.tool_started(task, step, tool, summary),
            WatchUpdate::Run(RunUpdate::ToolFinished {
                task,
                step,
                tool,
                ok,
                duration_ms,
            }) => stream.tool_finished(task, step, tool, ok, duration_ms),
            WatchUpdate::Run(RunUpdate::Finished(report)) => {
                stream.finish(report.edict.id);
                print_report(report);
            }
            WatchUpdate::Censured { task, verdict } => {
                println!("诏令 #{} 都察院自动复核：{}", task.0, verdict.label());
            }
            WatchUpdate::Notice(note) => eprintln!("{note}"),
            WatchUpdate::Neglect(note) => println!("史官记：{note}"),
        };
        session
            .watch(&scheduler, backend.as_ref(), &cancel, options, on_update)
            .await
    });
    // 撤销后，阻塞中的模型请求可能仍未返回；不等待它们。
    runtime.shutdown_background();
    result?;
    Ok(())
}

fn print_annotated_diffs(diff: &str, reviews: &std::collections::BTreeMap<u32, HunkReview>) {
    for line in diff.lines() {
        println!("{line}");
        if let Some(rest) = line.strip_prefix("@@ 第 ")
            && let Some((num, _)) = rest.split_once(" 段")
            && let Ok(n) = num.trim().parse::<u32>()
            && let Some(review) = reviews.get(&n)
        {
            println!("  [御史·{}] {}", review.verdict.label(), review.note);
        }
    }
}

pub(crate) fn execute_revert(
    session: &mut Session<EventLog>,
    task: TaskId,
    dry_run: bool,
    json: bool,
) -> Result<(), Box<dyn Error>> {
    let root = env::current_dir()?;
    let report = if dry_run {
        session.preview_revert(task, &root)?
    } else {
        session.revert_changes(task, &root, None)?
    };
    for problem in &report.problems {
        eprintln!(
            "警告：未能清理临时文件或其租约 {}：{}",
            problem.path.display(),
            problem.message
        );
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if dry_run {
        println!("诏令 #{} 回滚预览（未修改任何文件）：", report.task);
        for f in &report.files {
            println!("  {} — {} [{}]", f.path, f.action.label(), f.status.label());
        }
        if report.safe {
            let ready = report
                .files
                .iter()
                .filter(|f| f.status == ziyuan_app::RevertStatus::Ready)
                .count();
            if ready == 0 {
                println!(
                    "全部 {} 个文件已与准奏前一致，无需回滚。",
                    report.files.len()
                );
            } else {
                println!(
                    "可安全回滚：将还原 {ready} 个文件（跳过 {} 个已恢复文件）；执行 `ziyuan revert {}` 落盘。",
                    report.skipped, report.task
                );
            }
        } else {
            println!("存在落盘后已被改动的文件，实际执行 `ziyuan revert` 将被拒绝且一处不改。");
        }
    } else if report.reverted == 0 {
        println!(
            "诏令 #{} 的 {} 个文件已与准奏前一致，无需写盘。",
            report.task, report.skipped
        );
    } else {
        let skipped_note = if report.skipped > 0 {
            format!("（另跳过 {} 个已恢复文件）", report.skipped)
        } else {
            String::new()
        };
        println!(
            "已安全回滚诏令 #{}：还原 {} 个文件{skipped_note}。",
            report.task, report.reverted
        );
        for f in &report.files {
            if f.status == ziyuan_app::RevertStatus::Ready {
                println!("  {} — {}", f.path, f.action.label());
            }
        }
    }
    Ok(())
}
