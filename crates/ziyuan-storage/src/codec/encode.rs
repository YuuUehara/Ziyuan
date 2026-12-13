//! 事件簿 v1 编码器。
use super::to_hex;
use ziyuan_core::{BudgetScope, CourtEvent, DagNode, Nomination, Seal, Speech};

pub(crate) fn encode_event(event: &CourtEvent) -> String {
    use CourtEvent::*;
    match event {
        Founded(mode) => format!("v1\tFOUNDED\t{}", mode.code()),
        AgentRegistered(a) => format!(
            "v1\tREGISTERED\t{}\t{}\t{}",
            a.id.0,
            to_hex(&a.name),
            a.speciality.code()
        ),
        OfficialAppointed { agent, office } => {
            format!("v1\tAPPOINTED\t{}\t{}", agent.0, office.code())
        }
        OfficialDismissed { agent } => format!("v1\tDISMISSED\t{}", agent.0),
        AgentRenamed {
            agent,
            name,
            courtesy,
            art,
        } => {
            let opt = |s: &Option<String>| s.as_deref().map(to_hex).unwrap_or_default();
            format!(
                "v1\tRENAMED\t{}\t{}\t{}\t{}",
                agent.0,
                opt(name),
                opt(courtesy),
                opt(art)
            )
        }
        OfficialPurged { agent } => format!("v1\tPURGED\t{}", agent.0),
        EdictApproved { task } => format!("v1\tAPPROVED\t{}", task.0),
        EdictDrafted {
            task,
            worker,
            note,
            model,
            usage,
        } => {
            let line = format!(
                "v1\tDRAFTED\t{}\t{}\t{}\t{}\t{}",
                task.0,
                worker.0,
                to_hex(note),
                usage.input,
                usage.output
            );
            match model {
                Some(model) => format!("{line}\t{}", to_hex(model)),
                None => line,
            }
        }
        InstitutionReformed(mode) => format!("v1\tREFORMED\t{}", mode.code()),
        EmperorRetreat(on) => format!("v1\tRETREAT\t{}", u8::from(*on)),
        EdictIssued(e) => format!(
            "v1\tEDICT\t{}\t{}\t{}\t{}",
            e.id.0,
            e.department.code(),
            to_hex(&e.text),
            encode_seal(&e.seal)
        ),
        OfficeModelSet { office, model } => match model {
            Some(model) => format!("v1\tMODEL\t{}\t{}", office.code(), to_hex(model)),
            None => format!("v1\tMODEL\t{}", office.code()),
        },
        // 范围为 `court`、`office:<官职>` 或 `task:<ID>`；取消度支时没有额度字段。
        BudgetSet { scope, tokens } => {
            let scope = match scope {
                BudgetScope::Court => "court".to_owned(),
                BudgetScope::Office(office) => format!("office:{}", office.code()),
                BudgetScope::Task(task) => format!("task:{}", task.0),
            };
            match tokens {
                Some(t) => format!("v1\tBUDGET\t{scope}\t{t}"),
                None => format!("v1\tBUDGET\t{scope}"),
            }
        }
        OfficeCeilingSet { office, ceiling } => match ceiling {
            Some(seal) => format!("v1\tCEILING\t{}\t{}", office.code(), encode_seal(seal)),
            None => format!("v1\tCEILING\t{}", office.code()),
        },
        TaskCompleted {
            task,
            worker,
            summary,
        } => format!(
            "v1\tCOMPLETED\t{}\t{}\t{}",
            task.0,
            worker.0,
            to_hex(summary)
        ),
        TaskAssigned {
            task,
            worker,
            model: None,
        } => format!("v1\tASSIGNED\t{}\t{}", task.0, worker.0),
        TaskAssigned {
            task,
            worker,
            model: Some(model),
        } => format!("v1\tASSIGNED\t{}\t{}\t{}", task.0, worker.0, to_hex(model)),
        ToolInvoked {
            task,
            tool,
            args_json,
            ok,
        } => format!(
            "v1\tTOOL\t{}\t{}\t{}\t{}",
            task.0,
            to_hex(tool),
            to_hex(args_json),
            u8::from(*ok)
        ),
        TaskFailed { task, reason } => format!("v1\tFAILED\t{}\t{}", task.0, to_hex(reason)),
        TaskCancelled { task } => format!("v1\tCANCELLED\t{}", task.0),
        // 每处改动为 `路径:原文:新文`（均 hex；新建文件原文为 `-`，删除文件新文为 `-`），以逗号分隔。
        ChangesProposed { task, changes } => {
            let entries: Vec<_> = changes
                .iter()
                .map(|c| {
                    let before = c.before.as_deref().map_or("-".into(), to_hex);
                    let after = if c.deleted {
                        "-".into()
                    } else {
                        to_hex(&c.after)
                    };
                    format!("{}:{before}:{after}", to_hex(&c.path))
                })
                .collect();
            format!("v1\tCHANGES\t{}\t{}", task.0, entries.join(","))
        }
        // 逐段准奏时附驳回的段号（逗号分隔）；全部准奏不附，与 v0.3 一致。
        ChangesApplied { task, skipped } if skipped.is_empty() => {
            format!("v1\tAPPLIED\t{}", task.0)
        }
        ChangesApplied { task, skipped } => {
            let skipped: Vec<_> = skipped.iter().map(u32::to_string).collect();
            format!("v1\tAPPLIED\t{}\t{}", task.0, skipped.join(","))
        }
        // 子诏令为 `ID:承办者:内容hex`，以逗号分隔。
        EdictSplit {
            task,
            subtasks,
            note,
            model,
            usage,
        } => {
            let parts: Vec<_> = subtasks
                .iter()
                .map(|s| format!("{}:{}:{}", s.id.0, s.worker.0, to_hex(&s.text)))
                .collect();
            let line = format!(
                "v1\tSPLIT\t{}\t{}\t{}\t{}\t{}",
                task.0,
                parts.join(","),
                to_hex(note),
                usage.input,
                usage.output
            );
            match model {
                Some(model) => format!("{line}\t{}", to_hex(model)),
                None => line,
            }
        }
        // 排程节点见 `encode_dag`；与 `EdictSplit` 一同写入。
        EdictDag { task, nodes } => format!("v1\tDAG\t{}\t{}", task.0, encode_dag(nodes)),
        DagSubtaskAdded {
            task,
            subtask,
            node,
        } => format!(
            "v1\tDAGADD\t{}\t{}\t{}\t{}\t{}",
            task.0,
            subtask.id.0,
            subtask.worker.0,
            to_hex(&subtask.text),
            encode_dag(std::slice::from_ref(node))
        ),
        DagDependenciesUpdated {
            task,
            subtask,
            dependencies,
        } => {
            let deps = if dependencies.is_empty() {
                "-".to_owned()
            } else {
                dependencies
                    .iter()
                    .map(|d| d.0.to_string())
                    .collect::<Vec<_>>()
                    .join("+")
            };
            format!("v1\tDAGDEPS\t{}\t{}\t{deps}", task.0, subtask.0)
        }
        // 发言为 `官员ID;官职;内容hex;输入;输出;模型hex（无模型为空）`，以逗号分隔。
        CourtDebated { task, speeches } => {
            format!("v1\tDEBATED\t{}\t{}", task.0, encode_speeches(speeches))
        }
        ExamTaken {
            agent,
            exam,
            score,
            answer,
            model,
            usage,
        } => {
            let line = format!(
                "v1\tEXAM\t{}\t{}\t{score}\t{}\t{}\t{}",
                agent.0,
                to_hex(exam),
                usage.input,
                usage.output,
                to_hex(answer)
            );
            match model {
                Some(model) => format!("{line}\t{}", to_hex(model)),
                None => line,
            }
        }
        PalaceExamHeld { question, answers } => format!(
            "v1\tPALACE\t{}\t{}",
            to_hex(question),
            encode_speeches(answers)
        ),
        ZhuangyuanNamed { agent } => format!("v1\tZHUANGYUAN\t{}", agent.0),
        CourierDelivered { task, station } => {
            format!("v1\tCOURIER\t{}\t{}", task.0, to_hex(station))
        }
        EdictExpedited { task } => format!("v1\tURGENT\t{}", task.0),
        CourierDispatched {
            task,
            pull_request,
            op,
        } => format!(
            "v1\tDISPATCHED\t{}\t{}\t{}",
            task.0,
            if *pull_request { "pr" } else { "comment" },
            to_hex(op)
        ),
        CourierReplied {
            task,
            pull_request,
            url,
            op,
        } => {
            let line = format!(
                "v1\tREPLIED\t{}\t{}\t{}",
                task.0,
                if *pull_request { "pr" } else { "comment" },
                to_hex(url)
            );
            match op {
                Some(op) => format!("{line}\t{}", to_hex(op)),
                None => line,
            }
        }
        // 验收标准各条单行，以换行连接后整体 hex。
        TemplateSaved { name, template } => format!(
            "v1\tTEMPLATE\t{}\t{}\t{}\t{}\t{}",
            to_hex(name),
            template.department.code(),
            to_hex(&template.text),
            encode_seal(&template.seal),
            to_hex(&template.criteria.join("\n"))
        ),
        TemplateRemoved { name } => format!("v1\tUNTEMPLATE\t{}", to_hex(name)),
        CourtNominated { office, votes } => {
            format!("v1\tNOMINATED\t{}\t{}", office.code(), encode_votes(votes))
        }
        OfficialCaned { agent } => format!("v1\tCANED\t{}", agent.0),
        OfficialPardoned { agent } => format!("v1\tPARDONED\t{}", agent.0),
        TemplateApplied {
            task,
            name,
            criteria,
        } => format!(
            "v1\tTEMPLATED\t{}\t{}\t{}",
            task.0,
            to_hex(name),
            to_hex(&criteria.join("\n"))
        ),
        CensorReported {
            task,
            censor,
            verdict,
            note,
            evidence,
            model,
            usage,
        } => {
            let tests = match evidence.tests {
                None => "-",
                Some(true) => "1",
                Some(false) => "0",
            };
            let line = format!(
                "v1\tCENSURED\t{}\t{}\t{}\t{}\t{}\t{}\t{tests}\t{}\t{}",
                task.0,
                censor.0,
                verdict.code(),
                to_hex(note),
                evidence.cited,
                evidence.missing,
                usage.input,
                usage.output
            );
            match model {
                Some(model) => format!("{line}\t{}", to_hex(model)),
                None => line,
            }
        }
        ChangesDiscarded { task } => format!("v1\tDISCARDED\t{}", task.0),
        SuspicionReviewed {
            task,
            index,
            reviewer,
            upheld,
            note,
            model,
            usage,
        } => {
            let line = format!(
                "v1\tRECHECKED\t{}\t{index}\t{}\t{}\t{}\t{}\t{}",
                task.0,
                reviewer.0,
                u8::from(*upheld),
                to_hex(note),
                usage.input,
                usage.output
            );
            match model {
                Some(model) => format!("{line}\t{}", to_hex(model)),
                None => line,
            }
        }
        SuspicionAcquitted { task, index } => format!("v1\tACQUITTED\t{}\t{index}", task.0),
        SuspicionRaised {
            task,
            source,
            threat,
            excerpt,
        } => format!(
            "v1\tSUSPECT\t{}\t{}\t{}\t{}",
            task.0,
            threat.code(),
            to_hex(source),
            to_hex(excerpt)
        ),
        ModelUsage { task, usage, trace } => {
            let line = format!("v1\tUSAGE\t{}\t{}\t{}", task.0, usage.input, usage.output);
            if usage.cache_read > 0 || usage.cache_write > 0 {
                let trace_hex = trace.as_deref().map(to_hex).unwrap_or_default();
                format!(
                    "{line}\t{trace_hex}\t{}\t{}",
                    usage.cache_read, usage.cache_write
                )
            } else {
                match trace {
                    Some(trace) => format!("{line}\t{}", to_hex(trace)),
                    None => line,
                }
            }
        }
        Clock(at) => format!("v1\tCLOCK\t{at}"),
        TaskReviewed {
            task,
            verdict,
            note,
        } => format!(
            "v1\tREVIEWED\t{}\t{}\t{}",
            task.0,
            verdict.code(),
            to_hex(note)
        ),
        // 字符串字段一律 hex（治理层已限定格式，编码不依赖之）；审校的输出路径与朱批哈希为空。
        TranslationLinked {
            task,
            project,
            block,
            kind,
            source_hash,
            context_version,
            output_path,
            zhupi_hash,
        } => format!(
            "v1\tTRANSLINK\t{}\t{}\t{}\t{}\t{}\t{context_version}\t{}\t{}",
            task.0,
            to_hex(project),
            to_hex(block),
            kind.code(),
            to_hex(source_hash),
            to_hex(output_path),
            to_hex(zhupi_hash)
        ),
        TranslationReferencesBound { task, binding } => format!(
            "v1\tTRANSREFS\t{}\t{}\t{}\t{}",
            task.0,
            to_hex(&binding.submission),
            to_hex(&binding.request_hash),
            to_hex(&binding.snapshot)
        ),
        HumanSubmissionBound { binding } => format!(
            "v1\tHUMANBOUND\t{}",
            to_hex(&serde_json::to_string(binding).expect("binding is JSON-serializable"))
        ),
        HumanTranslationApproved { approval } => format!(
            "v1\tHUMANAPPROVED\t{}",
            to_hex(&serde_json::to_string(approval).expect("approval is JSON-serializable"))
        ),
        HumanTranslationFinalized { finalization } => format!(
            "v1\tHUMANFINAL\t{}",
            to_hex(
                &serde_json::to_string(finalization).expect("finalization is JSON-serializable")
            )
        ),
        TranslationFinalized {
            project,
            block,
            translation_hash,
            context_version,
            zhupi_version,
        } => format!(
            "v1\tTRANSFINAL\t{}\t{}\t{}\t{context_version}\t{zhupi_version}",
            to_hex(project),
            to_hex(block),
            to_hex(translation_hash)
        ),
        TranslationReopened {
            project,
            block,
            reason,
        } => format!(
            "v1\tTRANSREOPEN\t{}\t{}\t{}",
            to_hex(project),
            to_hex(block),
            to_hex(reason)
        ),
    }
}

/// 玉玺编码为「工具列表\t范围列表」；MCP 授权以 `mcp:` 前缀并入工具列表（v0.4 及更早没有）。
fn encode_seal(seal: &Seal) -> String {
    let mut tools: Vec<String> = seal
        .capabilities
        .iter()
        .map(|c| c.code().to_owned())
        .collect();
    tools.extend(seal.mcp.iter().map(|m| format!("mcp:{m}")));
    let scope: Vec<_> = seal.scope.iter().map(|p| to_hex(p)).collect();
    format!("{}\t{}", tools.join(","), scope.join(","))
}

/// 发言（或殿试答卷）为 `官员ID;官职;内容hex;输入;输出;模型hex（无模型为空）`，以逗号分隔。
fn encode_speeches(speeches: &[Speech]) -> String {
    let parts: Vec<_> = speeches
        .iter()
        .map(|s| {
            format!(
                "{};{};{};{};{};{}",
                s.speaker.0,
                s.office.code(),
                to_hex(&s.text),
                s.usage.input,
                s.usage.output,
                s.model.as_deref().map(to_hex).unwrap_or_default()
            )
        })
        .collect();
    parts.join(",")
}

/// 廷推的各票为 `投票者;候选人;理由hex;输入;输出;模型hex（无模型为空）`，以逗号分隔。
fn encode_votes(votes: &[Nomination]) -> String {
    let parts: Vec<_> = votes
        .iter()
        .map(|v| {
            format!(
                "{};{};{};{};{};{}",
                v.voter.0,
                v.candidate.0,
                to_hex(&v.note),
                v.usage.input,
                v.usage.output,
                v.model.as_deref().map(to_hex).unwrap_or_default()
            )
        })
        .collect();
    parts.join(",")
}

/// 排程节点为 `子ID;依赖(+相连，无依赖为 -);尝试上限(-);期限(-);度支(-);产出hex;须批红0/1;幂等键hex`，
/// 以逗号分隔；产出与幂等键两段空即无。
fn encode_dag(nodes: &[DagNode]) -> String {
    let parts: Vec<_> = nodes
        .iter()
        .map(|n| {
            let optional = |v: Option<u64>| v.map_or("-".to_owned(), |x| x.to_string());
            let deps = if n.dependencies.is_empty() {
                "-".to_owned()
            } else {
                n.dependencies
                    .iter()
                    .map(|d| d.0.to_string())
                    .collect::<Vec<_>>()
                    .join("+")
            };
            format!(
                "{};{};{};{};{};{};{};{}",
                n.task.0,
                deps,
                optional(n.attempts.map(u64::from)),
                optional(n.deadline),
                optional(n.budget),
                n.artifact.as_deref().map(to_hex).unwrap_or_default(),
                u8::from(n.approval_required),
                n.idempotency_key.as_deref().map(to_hex).unwrap_or_default()
            )
        })
        .collect();
    parts.join(",")
}
