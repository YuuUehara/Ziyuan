use super::*;
use crate::cabinet::*;
use crate::censorate::*;
use crate::exam::*;
use crate::history::*;
use crate::reports::*;
use crate::run::*;
use crate::time::*;

use std::path::Path;
use std::sync::Arc;
use ziyuan_core::{
    AgentId, BudgetScope, CHANGELOG, Capability, CensorVerdict, CourtEvent, DagNode, Department,
    Evidence, FileChange, GovernanceMode, Office, Persona, Price, Seal, TaskId, Threat, TokenUsage,
    Verdict,
};
use ziyuan_governance::{Court, GovernanceError, TaskStatus};
use ziyuan_runtime::{BoxError, CancelToken, Job, Outcome, Scheduler, WorkerBackend};
use ziyuan_storage::EventStore;

use std::time::Duration;
use ziyuan_runtime::{DemoBackend, ExecutionHooks, Limits};
use ziyuan_storage::{EventLog, MemoryEventLog};

fn scheduler(backend: impl WorkerBackend + 'static) -> Scheduler {
    Scheduler::new(
        Arc::new(backend),
        Limits {
            max_concurrent: 4,
            timeout: Duration::from_secs(10),
        },
    )
}

async fn run_all<S: EventStore>(
    session: &mut Session<S>,
    scheduler: &Scheduler,
) -> Vec<TaskReport> {
    let tasks = session.court().open_tasks();
    let mut reports = Vec::new();
    session
        .run(&tasks, scheduler, &CancelToken::new(), |update| {
            if let RunUpdate::Finished(r) = update {
                reports.push(r.clone())
            }
        })
        .await
        .unwrap();
    reports.sort_by_key(|r| r.edict.id);
    reports
}

fn temp_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ziyuan-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// 朝廷状态的比较：序列化后相同即相同（`Court` 不实现 `PartialEq`）。
fn state(court: &Court) -> serde_json::Value {
    serde_json::to_value(court).unwrap()
}

mod censor_debate;
mod court_routing;
mod dag_and_replay;
mod staging_and_revise;
mod works_review;
