//! 事件簿 v1 解码器。
use super::{DecodeError, from_hex, human_json};
use ziyuan_core::{
    Agent, AgentId, BudgetScope, Capability, CensorVerdict, CourtEvent, DagNode, Department, Edict,
    Evidence, FileChange, GovernanceMode, Nomination, Office, ReferenceBinding, Seal, Speech,
    Subtask, TaskId, Template, Threat, TokenUsage, TranslationKind, Verdict,
};

/// 玉玺占两个字段：工具代码列表、hex 编码的路径列表。
fn split_criteria(joined: &str) -> Vec<String> {
    joined.split('\n').map(str::to_owned).collect()
}

fn decode_seal(tools: &str, scope: &str) -> Result<Seal, String> {
    let (mcp, tools): (Vec<&str>, Vec<&str>) =
        split_list(tools).partition(|t| t.starts_with("mcp:"));
    Ok(Seal {
        capabilities: tools
            .into_iter()
            .map(|c| c.parse::<Capability>().map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?,
        scope: split_list(scope).map(from_hex).collect::<Result<_, _>>()?,
        mcp: mcp
            .into_iter()
            .map(|m| m["mcp:".len()..].to_owned())
            .collect(),
    })
}

fn decode_speeches(field: &str) -> Result<Vec<Speech>, String> {
    split_list(field)
        .map(|entry| {
            let [speaker, office, text, input, output, model] =
                entry.split(';').collect::<Vec<_>>()[..]
            else {
                return Err("发言字段不合法".into());
            };
            let number = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
            Ok(Speech {
                speaker: AgentId(number(speaker)?),
                office: office.parse::<Office>().map_err(|e| e.to_string())?,
                text: from_hex(text)?,
                usage: TokenUsage {
                    input: number(input)?,
                    output: number(output)?,
                    cache_read: 0,
                    cache_write: 0,
                },
                model: match model {
                    "" => None,
                    model => Some(from_hex(model)?),
                },
            })
        })
        .collect()
}

fn decode_votes(field: &str) -> Result<Vec<Nomination>, String> {
    split_list(field)
        .map(|entry| {
            let [voter, candidate, note, input, output, model] =
                entry.split(';').collect::<Vec<_>>()[..]
            else {
                return Err("廷推字段不合法".into());
            };
            let number = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
            Ok(Nomination {
                voter: AgentId(number(voter)?),
                candidate: AgentId(number(candidate)?),
                note: from_hex(note)?,
                usage: TokenUsage {
                    input: number(input)?,
                    output: number(output)?,
                    cache_read: 0,
                    cache_write: 0,
                },
                model: match model {
                    "" => None,
                    model => Some(from_hex(model)?),
                },
            })
        })
        .collect()
}

fn decode_dag(field: &str) -> Result<Vec<DagNode>, String> {
    let number = |s: &str| -> Result<u64, String> { s.parse::<u64>().map_err(|e| e.to_string()) };
    split_list(field)
        .map(|entry| {
            let [
                task,
                deps,
                attempts,
                deadline,
                budget,
                artifact,
                approval,
                idem,
            ] = entry.split(';').collect::<Vec<_>>()[..]
            else {
                return Err("排程节点字段不合法".into());
            };
            let optional = |s: &str| -> Result<Option<u64>, String> {
                (s != "-").then(|| number(s)).transpose()
            };
            let text = |s: &str| -> Result<Option<String>, String> {
                match from_hex(s)?.as_str() {
                    "" => Ok(None),
                    found => Ok(Some(found.to_owned())),
                }
            };
            Ok(DagNode {
                task: TaskId(number(task)?),
                dependencies: if deps == "-" {
                    Vec::new()
                } else {
                    deps.split('+')
                        .map(|d| number(d).map(TaskId))
                        .collect::<Result<Vec<_>, _>>()?
                },
                attempts: optional(attempts)?
                    .map(|v| u32::try_from(v).map_err(|e| e.to_string()))
                    .transpose()?,
                deadline: optional(deadline)?,
                budget: optional(budget)?,
                artifact: text(artifact)?,
                approval_required: match approval {
                    "1" => true,
                    "0" => false,
                    other => return Err(format!("批红标记无效: {other}")),
                },
                idempotency_key: text(idem)?,
            })
        })
        .collect()
}
/// 逗号分隔的列表；空字段为空列表。
fn split_list(field: &str) -> impl Iterator<Item = &str> {
    field.split(',').filter(|item| !item.is_empty())
}

/// 事件簿的兼容规则：新增事件类型，或在行尾追加可选字段，格式版本仍为 v1；
/// 旧版读到不认识的事件类型或更高的版本时拒绝读取并提示升级，而不是当作损坏。
/// 只有改变既有字段含义时才升级格式版本，届时由读取方把旧行转换为新事件。
pub(crate) fn decode_event(line: &str) -> Result<CourtEvent, DecodeError> {
    use CourtEvent::*;
    let parts: Vec<&str> = line.split('\t').collect();
    if parts[0] != "v1" {
        let newer = parts[0]
            .strip_prefix('v')
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| n > 1);
        return Err(match newer {
            true => DecodeError::Newer(format!("事件格式 {}", parts[0])),
            false => "不支持的事件格式版本".into(),
        });
    }
    let field = |i: usize| parts.get(i).copied().ok_or_else(|| format!("缺少字段 {i}"));
    let id =
        |i: usize| -> Result<u64, String> { field(i)?.parse::<u64>().map_err(|e| e.to_string()) };
    let version =
        |i: usize| -> Result<u32, String> { field(i)?.parse::<u32>().map_err(|e| e.to_string()) };
    let event = match field(1)? {
        "FOUNDED" => Founded(
            field(2)?
                .parse::<GovernanceMode>()
                .map_err(|e| e.to_string())?,
        ),
        "REGISTERED" => AgentRegistered(Agent {
            id: AgentId(id(2)?),
            name: from_hex(field(3)?)?,
            speciality: field(4)?.parse::<Department>().map_err(|e| e.to_string())?,
        }),
        "RENAMED" => {
            let opt = |i: usize| -> Result<Option<String>, String> {
                let f = field(i)?;
                Ok(if f.is_empty() {
                    None
                } else {
                    Some(from_hex(f)?)
                })
            };
            AgentRenamed {
                agent: AgentId(id(2)?),
                name: opt(3)?,
                courtesy: opt(4)?,
                art: opt(5)?,
            }
        }
        "APPOINTED" => OfficialAppointed {
            agent: AgentId(id(2)?),
            office: field(3)?.parse::<Office>().map_err(|e| e.to_string())?,
        },
        "DISMISSED" => OfficialDismissed {
            agent: AgentId(id(2)?),
        },
        "PURGED" => OfficialPurged {
            agent: AgentId(id(2)?),
        },
        "APPROVED" => EdictApproved {
            task: TaskId(id(2)?),
        },
        "DRAFTED" => EdictDrafted {
            task: TaskId(id(2)?),
            worker: AgentId(id(3)?),
            note: from_hex(field(4)?)?,
            usage: TokenUsage {
                input: id(5)?,
                output: id(6)?,
                cache_read: 0,
                cache_write: 0,
            },
            model: match parts.len() {
                7 => None,
                _ => Some(from_hex(field(7)?)?),
            },
        },
        "RETREAT" => EmperorRetreat(match field(2)? {
            "1" => true,
            "0" => false,
            other => return Err(format!("修道标记无效: {other}").into()),
        }),
        "REFORMED" => InstitutionReformed(
            field(2)?
                .parse::<GovernanceMode>()
                .map_err(|e| e.to_string())?,
        ),
        "EDICT" => EdictIssued(Box::new(Edict {
            id: TaskId(id(2)?),
            department: field(3)?.parse::<Department>().map_err(|e| e.to_string())?,
            text: from_hex(field(4)?)?,
            // 早期日志没有玉玺字段：当时的诏令实际拥有全部只读工具与整个项目。
            seal: if parts.len() == 5 {
                Seal::default()
            } else {
                decode_seal(field(5)?, field(6)?)?
            },
        })),
        "MODEL" => OfficeModelSet {
            office: field(2)?.parse::<Office>().map_err(|e| e.to_string())?,
            model: match parts.len() {
                3 => None,
                _ => Some(from_hex(field(3)?)?),
            },
        },
        "BUDGET" => BudgetSet {
            scope: match field(2)?.split_once(':') {
                None if field(2)? == "court" => BudgetScope::Court,
                Some(("office", office)) => {
                    BudgetScope::Office(office.parse::<Office>().map_err(|e| e.to_string())?)
                }
                Some(("task", task)) => {
                    BudgetScope::Task(TaskId(task.parse::<u64>().map_err(|e| e.to_string())?))
                }
                _ => return Err(format!("度支范围无效: {}", field(2)?).into()),
            },
            tokens: match parts.len() {
                3 => None,
                _ => Some(id(3)?),
            },
        },
        "CEILING" => OfficeCeilingSet {
            office: field(2)?.parse::<Office>().map_err(|e| e.to_string())?,
            ceiling: match parts.len() {
                3 => None,
                _ => Some(decode_seal(field(3)?, field(4)?)?),
            },
        },
        "COMPLETED" => TaskCompleted {
            task: TaskId(id(2)?),
            worker: AgentId(id(3)?),
            summary: from_hex(field(4)?)?.into(),
        },
        // v0.2 及更早的日志没有模型字段。
        "ASSIGNED" => TaskAssigned {
            task: TaskId(id(2)?),
            worker: AgentId(id(3)?),
            model: match parts.len() {
                4 => None,
                _ => Some(from_hex(field(4)?)?),
            },
        },
        "TOOL" => ToolInvoked {
            task: TaskId(id(2)?),
            tool: from_hex(field(3)?)?,
            args_json: from_hex(field(4)?)?,
            ok: match field(5)? {
                "1" => true,
                "0" => false,
                other => return Err(format!("成败标记无效: {other}").into()),
            },
        },
        "FAILED" => TaskFailed {
            task: TaskId(id(2)?),
            reason: from_hex(field(3)?)?,
        },
        "CANCELLED" => TaskCancelled {
            task: TaskId(id(2)?),
        },
        "CHANGES" => ChangesProposed {
            task: TaskId(id(2)?),
            changes: split_list(field(3)?)
                .map(|entry| -> Result<FileChange, String> {
                    let [path, before, after] = entry.split(':').collect::<Vec<_>>()[..] else {
                        return Err("改动字段不合法".into());
                    };
                    let before = (before != "-").then(|| from_hex(before)).transpose()?;
                    let (after, deleted) = if after == "-" {
                        if before.is_none() {
                            return Err("删除改动缺少原文".into());
                        }
                        (String::new(), true)
                    } else {
                        (from_hex(after)?, false)
                    };
                    Ok(FileChange {
                        path: from_hex(path)?,
                        before,
                        after,
                        deleted,
                    })
                })
                .collect::<Result<_, _>>()?,
        },
        "APPLIED" => ChangesApplied {
            task: TaskId(id(2)?),
            skipped: match parts.len() {
                3 => Vec::new(),
                _ => split_list(field(3)?)
                    .map(|n| n.parse().map_err(|_| format!("段号无效: {n}")))
                    .collect::<Result<_, _>>()?,
            },
        },
        "SPLIT" => EdictSplit {
            task: TaskId(id(2)?),
            subtasks: split_list(field(3)?)
                .map(|entry| -> Result<Subtask, String> {
                    let [sub, worker, text] = entry.split(':').collect::<Vec<_>>()[..] else {
                        return Err("子诏令字段不合法".into());
                    };
                    let number = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
                    Ok(Subtask {
                        id: TaskId(number(sub)?),
                        worker: AgentId(number(worker)?),
                        text: from_hex(text)?,
                    })
                })
                .collect::<Result<_, _>>()?,
            note: from_hex(field(4)?)?,
            usage: TokenUsage {
                input: id(5)?,
                output: id(6)?,
                cache_read: 0,
                cache_write: 0,
            },
            model: match parts.len() {
                7 => None,
                _ => Some(from_hex(field(7)?)?),
            },
        },
        "DAG" => EdictDag {
            task: TaskId(id(2)?),
            nodes: decode_dag(field(3)?)?,
        },
        "DAGADD" => {
            let task = TaskId(id(2)?);
            let sub_id = TaskId(id(3)?);
            let worker = AgentId(id(4)?);
            let text = from_hex(field(5)?)?;
            let nodes = decode_dag(field(6)?)?;
            let [node]: [DagNode; 1] = nodes
                .try_into()
                .map_err(|_| "追加子诏令须恰好含一个排程节点".to_owned())?;
            if node.task != sub_id {
                return Err("追加子诏令节点 ID 与子诏令 ID 不一致".into());
            }
            DagSubtaskAdded {
                task,
                subtask: Subtask {
                    id: sub_id,
                    worker,
                    text,
                },
                node,
            }
        }
        "DAGDEPS" => {
            let task = TaskId(id(2)?);
            let subtask = TaskId(id(3)?);
            let raw = field(4)?;
            let dependencies = if raw == "-" {
                Vec::new()
            } else {
                raw.split('+')
                    .map(|d| d.parse::<u64>().map(TaskId).map_err(|e| e.to_string()))
                    .collect::<Result<Vec<_>, _>>()?
            };
            DagDependenciesUpdated {
                task,
                subtask,
                dependencies,
            }
        }
        "DEBATED" => CourtDebated {
            task: TaskId(id(2)?),
            speeches: decode_speeches(field(3)?)?,
        },
        "EXAM" => ExamTaken {
            agent: AgentId(id(2)?),
            exam: from_hex(field(3)?)?,
            score: field(4)?
                .parse::<u8>()
                .ok()
                .filter(|s| *s <= 100)
                .ok_or("分数须为 0–100")?,
            usage: TokenUsage {
                input: id(5)?,
                output: id(6)?,
                cache_read: 0,
                cache_write: 0,
            },
            answer: from_hex(field(7)?)?,
            model: match parts.len() {
                8 => None,
                _ => Some(from_hex(field(8)?)?),
            },
        },
        "PALACE" => PalaceExamHeld {
            question: from_hex(field(2)?)?,
            answers: decode_speeches(field(3)?)?,
        },
        "ZHUANGYUAN" => ZhuangyuanNamed {
            agent: AgentId(id(2)?),
        },
        "COURIER" => CourierDelivered {
            task: TaskId(id(2)?),
            station: from_hex(field(3)?)?,
        },
        "DISPATCHED" => CourierDispatched {
            task: TaskId(id(2)?),
            pull_request: match field(3)? {
                "pr" => true,
                "comment" => false,
                other => return Err(format!("回报类型无效: {other}").into()),
            },
            op: from_hex(field(4)?)?,
        },
        "REPLIED" => CourierReplied {
            task: TaskId(id(2)?),
            pull_request: match field(3)? {
                "pr" => true,
                "comment" => false,
                other => return Err(format!("回报类型无效: {other}").into()),
            },
            url: from_hex(field(4)?)?,
            op: match parts.len() {
                5 => None,
                _ => Some(from_hex(field(5)?)?),
            },
        },
        "URGENT" => EdictExpedited {
            task: TaskId(id(2)?),
        },
        "TEMPLATE" => TemplateSaved {
            name: from_hex(field(2)?)?,
            template: Box::new(Template {
                department: field(3)?.parse::<Department>().map_err(|e| e.to_string())?,
                text: from_hex(field(4)?)?,
                seal: decode_seal(field(5)?, field(6)?)?,
                criteria: split_criteria(&from_hex(field(7)?)?),
            }),
        },
        "UNTEMPLATE" => TemplateRemoved {
            name: from_hex(field(2)?)?,
        },
        "NOMINATED" => CourtNominated {
            office: field(2)?.parse::<Office>().map_err(|e| e.to_string())?,
            votes: decode_votes(field(3)?)?,
        },
        "CANED" => OfficialCaned {
            agent: AgentId(id(2)?),
        },
        "PARDONED" => OfficialPardoned {
            agent: AgentId(id(2)?),
        },
        "TEMPLATED" => TemplateApplied {
            task: TaskId(id(2)?),
            name: from_hex(field(3)?)?,
            criteria: split_criteria(&from_hex(field(4)?)?),
        },
        "CENSURED" => CensorReported {
            task: TaskId(id(2)?),
            censor: AgentId(id(3)?),
            verdict: field(4)?
                .parse::<CensorVerdict>()
                .map_err(|e| e.to_string())?,
            note: from_hex(field(5)?)?,
            evidence: Evidence {
                cited: u32::try_from(id(6)?).map_err(|e| e.to_string())?,
                missing: u32::try_from(id(7)?).map_err(|e| e.to_string())?,
                tests: match field(8)? {
                    "-" => None,
                    "1" => Some(true),
                    "0" => Some(false),
                    other => return Err(format!("测试标记无效: {other}").into()),
                },
            },
            usage: TokenUsage {
                input: id(9)?,
                output: id(10)?,
                cache_read: 0,
                cache_write: 0,
            },
            model: match parts.len() {
                11 => None,
                _ => Some(from_hex(field(11)?)?),
            },
        },
        "DISCARDED" => ChangesDiscarded {
            task: TaskId(id(2)?),
        },
        "RECHECKED" => SuspicionReviewed {
            task: TaskId(id(2)?),
            index: u32::try_from(id(3)?).map_err(|e| e.to_string())?,
            reviewer: AgentId(id(4)?),
            upheld: match field(5)? {
                "1" => true,
                "0" => false,
                other => return Err(format!("复勘结论无效: {other}").into()),
            },
            note: from_hex(field(6)?)?,
            usage: TokenUsage {
                input: id(7)?,
                output: id(8)?,
                cache_read: 0,
                cache_write: 0,
            },
            model: match parts.len() {
                9 => None,
                _ => Some(from_hex(field(9)?)?),
            },
        },
        "ACQUITTED" => SuspicionAcquitted {
            task: TaskId(id(2)?),
            index: u32::try_from(id(3)?).map_err(|e| e.to_string())?,
        },
        "SUSPECT" => SuspicionRaised {
            task: TaskId(id(2)?),
            threat: field(3)?.parse::<Threat>().map_err(|e| e.to_string())?,
            source: from_hex(field(4)?)?,
            excerpt: from_hex(field(5)?)?,
        },
        // v0.4 及更早的日志无 trace；v1.33 及更早的日志无 cache_read/cache_write。
        "USAGE" => {
            let (trace, cache_read, cache_write) = match parts.len() {
                5 => (None, 0, 0),
                6 => {
                    let raw = field(5)?;
                    (
                        if raw.is_empty() {
                            None
                        } else {
                            Some(from_hex(raw)?)
                        },
                        0,
                        0,
                    )
                }
                _ => {
                    let raw = field(5)?;
                    let trace = if raw.is_empty() {
                        None
                    } else {
                        Some(from_hex(raw)?)
                    };
                    (trace, id(6)?, id(7)?)
                }
            };
            ModelUsage {
                task: TaskId(id(2)?),
                usage: TokenUsage {
                    input: id(3)?,
                    output: id(4)?,
                    cache_read,
                    cache_write,
                },
                trace,
            }
        }
        "CLOCK" => Clock(id(2)?),
        "REVIEWED" => TaskReviewed {
            task: TaskId(id(2)?),
            verdict: field(3)?.parse::<Verdict>().map_err(|e| e.to_string())?,
            note: from_hex(field(4)?)?,
        },
        "TRANSLINK" => TranslationLinked {
            task: TaskId(id(2)?),
            project: from_hex(field(3)?)?,
            block: from_hex(field(4)?)?,
            kind: field(5)?
                .parse::<TranslationKind>()
                .map_err(|e| e.to_string())?,
            source_hash: from_hex(field(6)?)?,
            context_version: version(7)?,
            output_path: from_hex(field(8)?)?,
            zhupi_hash: from_hex(field(9)?)?,
        },
        "TRANSREFS" => TranslationReferencesBound {
            task: TaskId(id(2)?),
            binding: ReferenceBinding {
                submission: from_hex(field(3)?)?,
                request_hash: from_hex(field(4)?)?,
                snapshot: from_hex(field(5)?)?,
            },
        },
        "HUMANBOUND" => HumanSubmissionBound {
            binding: human_json(line, field(2)?)?,
        },
        "HUMANAPPROVED" => HumanTranslationApproved {
            approval: human_json(line, field(2)?)?,
        },
        "HUMANFINAL" => HumanTranslationFinalized {
            finalization: human_json(line, field(2)?)?,
        },
        "TRANSFINAL" => TranslationFinalized {
            project: from_hex(field(2)?)?,
            block: from_hex(field(3)?)?,
            translation_hash: from_hex(field(4)?)?,
            context_version: version(5)?,
            zhupi_version: version(6)?,
        },
        "TRANSREOPEN" => TranslationReopened {
            project: from_hex(field(2)?)?,
            block: from_hex(field(3)?)?,
            reason: from_hex(field(4)?)?,
        },
        other => return Err(DecodeError::Newer(format!("事件类型 {other}"))),
    };
    let expected_fields = match &event {
        Founded(_)
        | InstitutionReformed(_)
        | EmperorRetreat(_)
        | OfficialDismissed { .. }
        | OfficialPurged { .. }
        | EdictApproved { .. }
        | ChangesDiscarded { .. }
        | TaskCancelled { .. } => 3,
        ChangesApplied { skipped, .. } if skipped.is_empty() => 3,
        ChangesApplied { .. } => 4,
        ChangesProposed { .. } | CourtDebated { .. } | PalaceExamHeld { .. } => 4,
        ZhuangyuanNamed { .. } | EdictExpedited { .. } => 3,
        CourierDelivered { .. } => 4,
        CourierReplied { op: None, .. } | CourierDispatched { .. } => 5,
        CourierReplied { .. } => 6,
        AgentRenamed { .. } => 6,
        TemplateRemoved { .. } | OfficialCaned { .. } | OfficialPardoned { .. } => 3,
        CourtNominated { .. } => 4,
        TemplateApplied { .. } => 5,
        TemplateSaved { .. } => 8,
        ExamTaken { model: None, .. } => 8,
        ExamTaken { .. } => 9,
        CensorReported { model: None, .. } => 11,
        EdictSplit { model: None, .. } => 7,
        EdictSplit { .. } => 8,
        EdictDag { .. } => 4,
        DagSubtaskAdded { .. } => 7,
        DagDependenciesUpdated { .. } => 5,
        CensorReported { .. } => 12,
        SuspicionReviewed { model: None, .. } => 9,
        SuspicionReviewed { .. } => 10,
        SuspicionAcquitted { .. } => 4,
        OfficeModelSet { model: None, .. }
        | OfficeCeilingSet { ceiling: None, .. }
        | BudgetSet { tokens: None, .. } => 3,
        BudgetSet { .. } => 4,
        OfficialAppointed { .. }
        | TaskAssigned { model: None, .. }
        | OfficeModelSet { .. }
        | TaskFailed { .. } => 4,
        TaskAssigned { .. } => 5,
        EdictDrafted { model: None, .. } => 7,
        EdictDrafted { .. } => 8,
        OfficeCeilingSet { .. } => 5,
        EdictIssued(_) if parts.len() == 5 => 5,
        ModelUsage { usage, .. } if usage.cache_read > 0 || usage.cache_write > 0 => 8,
        ModelUsage { trace: Some(_), .. } => 6,
        AgentRegistered(_) | TaskCompleted { .. } | TaskReviewed { .. } | ModelUsage { .. } => 5,
        Clock(_) => 3,
        EdictIssued(_) => 7,
        ToolInvoked { .. } | SuspicionRaised { .. } => 6,
        TranslationLinked { .. } => 10,
        TranslationReferencesBound { .. } => 6,
        HumanSubmissionBound { .. }
        | HumanTranslationApproved { .. }
        | HumanTranslationFinalized { .. } => 3,
        TranslationFinalized { .. } => 7,
        TranslationReopened { .. } => 5,
    };
    if parts.len() != expected_fields {
        return Err("字段数量不正确".into());
    }
    Ok(event)
}
