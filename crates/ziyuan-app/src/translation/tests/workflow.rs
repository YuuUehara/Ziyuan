use super::*;

#[test]
fn human_binding_admission_resolves_approval_order_and_preserves_receipt_identity() {
    use ziyuan_core::{HumanActor, TranslationSource};
    use ziyuan_storage::{EventStore, LockScope, Workspace};
    let fx = Fx::new("human-admission");
    let t = fx.t();
    let mut s = fx.session();
    assert_eq!(
        resolve_translation_source(s.history().unwrap(), &fx.project, B1)
            .unwrap()
            .source,
        TranslationSource::None {}
    );
    let first = translated(&fx, &mut s, B1);
    s.apply_changes(first, &fx.root, vec![]).unwrap();
    let disk = fs::read(fx.zh_path(B1)).unwrap();
    // Two legal model revisions whose application order differs from task order.
    // Only proposals change, so all three approvals have identical translation bytes.
    let link = s.court().task(first).unwrap().translation.clone().unwrap();
    let seal = s.court().task(first).unwrap().edict.seal.clone();
    let mut revisions = Vec::new();
    for n in 0..2 {
        let task = s
            .issue(Department::Works, format!("补建议{n}"), seal.clone())
            .unwrap()
            .id;
        let mut revision = link.clone();
        revision.kind = TranslationKind::Revise;
        s.commit(|court| {
            Ok(vec![
                court.propose_translation_link(task, revision.clone())?,
            ])
        })
        .unwrap();
        complete(
            &mut s,
            task,
            vec![FileChange {
                path: format!("{}note-{n}.md", proposals_rel(&fx.project, B1)),
                before: None,
                after: format!("称谓建议{n}"),
                deleted: false,
            }],
            "补建议",
        );
        revisions.push(task);
    }
    s.apply_changes(revisions[1], &fx.root, vec![]).unwrap();
    let before_source = resolve_translation_source(s.history().unwrap(), &fx.project, B1).unwrap();
    let draft = DraftSave {
        request_id: "save".into(),
        expected_revision: None,
        basis: t.human_draft(&fx.project, B1).unwrap().basis,
        paragraphs: fx
            .block(B1)
            .paragraphs
            .into_iter()
            .map(|p| DraftParagraph {
                id: p.id,
                text: format!("人工：{}", p.text),
                marks: vec![],
            })
            .collect(),
    };
    let saved = t.save_human_draft(&fx.project, B1, &draft).unwrap();
    let submission = t
        .submit_human_draft(
            &fx.project,
            B1,
            &DraftSubmit {
                request_id: "submit".into(),
                expected_revision: saved.revision,
            },
        )
        .unwrap();
    let old = submission
        .prepare_binding("bind-old".into(), HumanActor::Local, before_source.source)
        .unwrap();
    s.apply_changes(revisions[0], &fx.root, vec![]).unwrap();
    assert_eq!(fs::read(fx.zh_path(B1)).unwrap(), disk);
    let history = s.history().unwrap();
    let resolved = resolve_translation_source(history, &fx.project, B1).unwrap();
    let index = history
        .iter()
        .rposition(|e| matches!(e, CourtEvent::ChangesApplied {task, ..} if *task == revisions[0]))
        .unwrap();
    assert_eq!(
        resolved.source,
        TranslationSource::Model {
            task: revisions[0],
            changes_version: crate::changes_version(
                &s.court()
                    .task(revisions[0])
                    .unwrap()
                    .changes
                    .as_ref()
                    .unwrap()
                    .files
            ),
            event: ziyuan_storage::event_reference(index as u64, &history[index]),
        }
    );
    assert_eq!(resolved.translation_hash, Some(sha256_hex(&disk)));
    let binding = submission
        .prepare_binding("bind".into(), HumanActor::Local, resolved.source.clone())
        .unwrap();
    let workspace = Workspace::open(&fx.root).unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    assert!(
        t.admit_human_binding(&guard, &binding).is_err(),
        "workspace barrier is required"
    );
    guard.upgrade_write_protocol().unwrap();
    assert!(
        t.admit_human_binding(&guard, &binding).is_err(),
        "project barrier is required too"
    );
    TextProjects::new(&fx.root)
        .upgrade_project_protocol(&fx.project, &guard)
        .unwrap();
    assert!(
        t.admit_human_binding(&guard, &old).is_err(),
        "same bytes cannot conceal another approval"
    );
    for mutation in 0..4 {
        let mut previous = resolved.source.clone();
        if let TranslationSource::Model {
            task,
            changes_version,
            event,
        } = &mut previous
        {
            match mutation {
                0 => event.index += 1,
                1 => event.hash = "0".repeat(64),
                2 => *task = first,
                _ => *changes_version = format!("sha256:{}", "0".repeat(64)),
            }
        }
        let bad = submission
            .prepare_binding(format!("bad-{mutation}"), HumanActor::Local, previous)
            .unwrap();
        assert!(t.admit_human_binding(&guard, &bad).is_err());
    }
    let foreign_root = fx.root.join("other-workspace");
    fs::create_dir(&foreign_root).unwrap();
    let foreign = Workspace::open(&foreign_root).unwrap();
    let foreign_guard = foreign.lock(LockScope::Workspace).unwrap();
    assert!(t.admit_human_binding(&foreign_guard, &binding).is_err());
    drop(foreign_guard);
    let log_bytes = fs::read(fx.root.join(".ziyuan/court.log")).unwrap();
    let generation = workspace.generation().unwrap();
    assert!(t.admit_human_binding(&guard, &binding).unwrap().is_some());
    assert_eq!(
        log_bytes,
        fs::read(fx.root.join(".ziyuan/court.log")).unwrap()
    );
    assert_eq!(fs::read(fx.zh_path(B1)).unwrap(), disk);
    assert_eq!(workspace.generation().unwrap(), generation);
    // An unrelated writer can append without the workspace lock. Publication
    // must read a fresh prefix rather than reuse the earlier admission/session.
    let mut log = EventLog::new(&fx.root);
    log.append(s.event_count(), &[ziyuan_core::CourtEvent::Clock(1)])
        .unwrap();
    let stale = submission
        .prepare_binding("stale".into(), HumanActor::Local, resolved.source.clone())
        .unwrap();
    assert!(t.admit_human_binding(&guard, &stale).unwrap().is_some());
    assert!(t.publish_human_binding(&guard, &binding).unwrap());
    let published = EventLog::new(&fx.root).load().unwrap();
    assert_eq!(
        published
            .iter()
            .filter(|event| matches!(event, ziyuan_core::CourtEvent::HumanSubmissionBound { .. }))
            .count(),
        1
    );
    assert_eq!(fs::read(fx.zh_path(B1)).unwrap(), disk);
    assert_eq!(workspace.generation().unwrap(), generation);
    drop(guard);
    t.set_zhupi(&fx.project, B1, "c0001-p0001", "后改材料")
        .unwrap();
    let guard = workspace.lock(LockScope::Workspace).unwrap();
    assert!(matches!(
        t.publish_human_binding(&guard, &stale),
        Err(TranslationError::DraftBasisChanged)
    ));
    assert_eq!(EventLog::new(&fx.root).load().unwrap(), published);
    drop(guard);
    fs::remove_file(fx.root.join(format!(
        ".ziyuan/text-projects/{}/human-drafts/{B1}.json",
        fx.project
    )))
    .unwrap();
    let mut guard = workspace.lock(LockScope::Workspace).unwrap();
    assert!(
        t.admit_human_binding(&guard, &binding).unwrap().is_none(),
        "durable receipt survives changed basis and lost drafts"
    );
    assert!(!t.publish_human_binding(&guard, &binding).unwrap());
    assert_eq!(EventLog::new(&fx.root).load().unwrap(), published);
    let mut web = binding.clone();
    web.request.actor = HumanActor::Web;
    web.request_hash = ziyuan_governance::human_binding_request_hash(&web.request);
    assert!(
        t.publish_human_binding(&guard, &web).is_err(),
        "authorization precedes receipt lookup"
    );
    assert!(
        t.publish_web_human_binding(&guard, &binding).is_err(),
        "the Web entry also rejects a mismatched channel before receipt lookup"
    );
    let mut conflict = binding.clone();
    conflict.request.submission_id.push('x');
    conflict.request_hash = ziyuan_governance::human_binding_request_hash(&conflict.request);
    assert!(matches!(
        t.publish_human_binding(&guard, &conflict),
        Err(TranslationError::DraftRequestConflict)
    ));
    guard.begin().unwrap();
    assert!(
        t.publish_human_binding(&guard, &binding).is_err(),
        "even receipt lookup refuses interrupted generations"
    );
    guard.finish().unwrap();
    assert_eq!(workspace.generation().unwrap(), generation + 2);
    assert_eq!(fs::read(fx.zh_path(B1)).unwrap(), disk);
    assert_eq!(EventLog::new(&fx.root).load().unwrap(), published);
}

#[test]
fn export_writes_materials_and_never_touches_zh_or_proposals() {
    let fx = Fx::new("export");
    let t = fx.t();
    let exported = t.export(&fx.project, B2).unwrap();
    let dir = t.block_dir(&fx.project, B2);
    let source = fx.block(B2).serialized().unwrap();
    assert_eq!(fs::read(dir.join("source.json")).unwrap(), source);
    assert_eq!(exported.source_hash, sha256_hex(&source));
    let p = t.project(&fx.project).unwrap();
    assert_eq!(block_source_hash(&p, B2).unwrap(), exported.source_hash);
    assert_eq!(exported.context_version, 0);
    // 原文、上下文、衔接段，以及（可为空的）朱批：定稿核对的就是这份逐段条目。
    assert_eq!(
        exported.files,
        [
            "source.json",
            "context.json",
            "neighbors.json",
            "zhupi.json"
        ]
        .map(|name| format!("translations/{}/{B2}/{name}", fx.project))
    );
    let zhupi: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("zhupi.json")).unwrap()).unwrap();
    assert_eq!(zhupi["items"], serde_json::json!([]));
    let context: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("context.json")).unwrap()).unwrap();
    assert_eq!(context["version"], 0);
    assert_eq!(context["glossary"], serde_json::json!([]));
    let neighbors: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("neighbors.json")).unwrap()).unwrap();
    assert_eq!(neighbors["previous"][0]["id"], "c0001-p0006");
    assert_eq!(neighbors["next"][0]["id"], "c0003-p0001");
    let first = t.export(&fx.project, B1).unwrap();
    let n1: serde_json::Value = serde_json::from_slice(
        &fs::read(t.block_dir(&fx.project, B1).join("neighbors.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(n1["previous"], serde_json::json!([]));
    assert_eq!(first.block, B1);

    fs::write(dir.join("zh.json"), "人手所改").unwrap();
    fs::create_dir_all(dir.join("proposals")).unwrap();
    fs::write(dir.join("proposals/terms.md"), "建议").unwrap();
    t.export(&fx.project, B2).unwrap();
    assert_eq!(fs::read_to_string(dir.join("zh.json")).unwrap(), "人手所改");
    assert_eq!(
        fs::read_to_string(dir.join("proposals/terms.md")).unwrap(),
        "建议"
    );
    assert!(
        t.export(&fx.project, "c0009-b0001").is_err(),
        "不属本项目的块"
    );
}

#[test]
fn context_snapshots_are_versioned_validated_and_verified() {
    let fx = Fx::new("context");
    let t = fx.t();
    assert_eq!(t.context_version(&fx.project).unwrap(), 0);
    assert!(t.current_context(&fx.project).unwrap().is_none());
    t.ensure_context_draft(&fx.project).unwrap();
    assert_eq!(t.approve_context(&fx.project).unwrap(), 1);
    assert_eq!(
        t.approve_context(&fx.project).unwrap(),
        1,
        "草稿未变不建新版"
    );
    fx.write_glossary(r#"[{"source":"勇者","allowed":["勇者"],"note":"统一"}]"#);
    assert_eq!(t.approve_context(&fx.project).unwrap(), 2);
    assert_eq!(t.context_versions(&fx.project).unwrap(), [1, 2]);
    assert!(matches!(
        t.context_snapshot(&fx.project, 1).unwrap().glossary,
        crate::translation::Glossary::Legacy(ref entries) if entries.is_empty()
    ));
    match t.current_context(&fx.project).unwrap().unwrap().glossary {
        crate::translation::Glossary::Legacy(entries) => {
            assert_eq!(entries[0].allowed, ["勇者"])
        }
        crate::translation::Glossary::Structured(_) => panic!("应为旧数组资料"),
    }

    for bad in [
        "不是 JSON",
        r#"{"source":"甲"}"#,
        r#"[{"source":"甲","allowed":[]}]"#,
        r#"[{"source":"","allowed":["乙"]}]"#,
        r#"[{"source":"甲","allowed":["乙"],"extra":1}]"#,
    ] {
        fx.write_glossary(bad);
        assert!(t.approve_context(&fx.project).is_err(), "{bad}");
    }
    fs::write(
        fx.root
            .join(context_dir_rel(&fx.project))
            .join(GLOSSARY_FILE),
        [0xff, 0xfe],
    )
    .unwrap();
    assert!(t.approve_context(&fx.project).is_err(), "非 UTF-8");
    assert_eq!(t.context_versions(&fx.project).unwrap(), [1, 2]);

    fx.write_glossary("[]");
    fx.write_summary("c0009", "无此章");
    assert!(t.approve_context(&fx.project).is_err(), "未知章的摘要");
    fs::remove_file(
        fx.root
            .join(context_dir_rel(&fx.project))
            .join("summaries/c0009.md"),
    )
    .unwrap();
    fx.write_summary("c0001", "前情：勇者出发。");
    assert_eq!(t.approve_context(&fx.project).unwrap(), 3);
    let current = t.current_context(&fx.project).unwrap().unwrap();
    assert_eq!(current.summaries["c0001"], "前情：勇者出发。");

    // 第二章可见第一章摘要，第一章不见自己的。
    t.export(&fx.project, B2).unwrap();
    let ctx: serde_json::Value = serde_json::from_slice(
        &fs::read(t.block_dir(&fx.project, B2).join("context.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(ctx["version"], 3);
    assert_eq!(ctx["summaries"]["c0001"], "前情：勇者出发。");
    t.export(&fx.project, B1).unwrap();
    let ctx: serde_json::Value = serde_json::from_slice(
        &fs::read(t.block_dir(&fx.project, B1).join("context.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(ctx["summaries"], serde_json::json!({}));

    // 快照被改动即拒用。
    let snap = t
        .store_dir(&fx.project)
        .unwrap()
        .join("context/v3/style.md");
    fs::write(&snap, "篡改").unwrap();
    assert!(t.context_snapshot(&fx.project, 3).is_err());
    assert!(t.context_snapshot(&fx.project, 2).is_ok());
}

#[test]
fn issue_translation_commits_edict_and_link_together() {
    let fx = Fx::new("issue");
    let mut s = fx.session();
    let edict = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(edict.department, Department::Works);
    assert_eq!(
        edict.seal.capabilities,
        BTreeSet::from([Capability::ReadFile, Capability::WriteFile])
    );
    assert_eq!(
        edict.seal.scope,
        [format!("translations/{}/{B1}", fx.project)]
    );
    assert!(edict.text.contains("zh.json") && edict.text.contains("proposals/"));
    let history = s.history().unwrap();
    let tail = &history[history.len() - 2..];
    assert!(matches!(&tail[0], CourtEvent::EdictIssued(e) if e.id == edict.id));
    let p = fx.t().project(&fx.project).unwrap();
    assert_eq!(
        tail[1],
        CourtEvent::TranslationLinked {
            task: edict.id,
            project: fx.project.clone(),
            block: B1.into(),
            kind: TranslationKind::Translate,
            source_hash: block_source_hash(&p, B1).unwrap(),
            context_version: 0,
            output_path: output_rel(&fx.project, B1),
            zhupi_hash: fx.t().block_zhupi_hash(&p, B1).unwrap(),
        }
    );
    assert!(
        fx.t()
            .block_dir(&fx.project, B1)
            .join("source.json")
            .is_file()
    );
    let count = s.event_count();
    assert!(
        s.issue_translation(&fx.root, &fx.project, B1).is_err(),
        "执行中不重复下诏"
    );
    assert_eq!(s.event_count(), count);
    // 重开后关联仍在。
    let reopened = fx.session();
    assert_eq!(
        reopened
            .court()
            .task(edict.id)
            .unwrap()
            .translation
            .as_ref()
            .unwrap()
            .kind,
        TranslationKind::Translate
    );
}

#[test]
fn gate_accepts_a_valid_translation_and_proposals() {
    let fx = Fx::new("gate-ok");
    let mut s = fx.session();
    let edict = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    let after = fx.candidate(B1, |_| {});
    let proposal = FileChange {
        path: format!("{}terms.md", proposals_rel(&fx.project, B1)),
        before: None,
        after: "勇者 → 勇者\n".into(),
        deleted: false,
    };
    complete(
        &mut s,
        edict.id,
        vec![fx.zh_change(B1, after.clone()), proposal],
        "译毕",
    );
    s.apply_changes(edict.id, &fx.root, vec![]).unwrap();
    assert_eq!(fs::read_to_string(fx.zh_path(B1)).unwrap(), after);
    assert_eq!(
        s.court()
            .task(edict.id)
            .unwrap()
            .changes
            .as_ref()
            .unwrap()
            .state,
        ChangeState::Applied
    );
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Applied {
            task: edict.id.0,
            next: NextStep::Review
        }
    );
}

#[test]
fn gate_rejects_bad_structure_paths_and_stale_versions() {
    let fx = Fx::new("gate-bad");
    let mut s = fx.session();
    type Files = Box<dyn Fn(&Fx) -> Vec<FileChange>>;
    let cases: Vec<(&str, Files, &str)> = vec![
        (
            B1,
            Box::new(|fx| {
                vec![fx.zh_change(
                    B1,
                    fx.candidate(B1, |ps| {
                        ps.remove(2);
                    }),
                )]
            }),
            "缺少",
        ),
        (
            B2,
            Box::new(|fx| vec![fx.zh_change(B2, fx.candidate(B2, |ps| ps.swap(0, 1)))]),
            "顺序",
        ),
        (
            B3,
            Box::new(|fx| {
                vec![
                    fx.zh_change(B3, fx.candidate(B3, |_| {})),
                    FileChange {
                        path: format!("translations/{}/{B3}/source.json", fx.project),
                        before: fs::read_to_string(
                            fx.t().block_dir(&fx.project, B3).join("source.json"),
                        )
                        .ok(),
                        after: "{}".into(),
                        deleted: false,
                    },
                    FileChange {
                        path: "src/evil.rs".into(),
                        before: None,
                        after: "x".into(),
                        deleted: false,
                    },
                ]
            }),
            "只可写",
        ),
    ];
    for (block, files, expect) in cases {
        let edict = s.issue_translation(&fx.root, &fx.project, block).unwrap();
        complete(&mut s, edict.id, files(&fx), "译毕");
        let count = s.event_count();
        let msg = apply_error(s.apply_changes(edict.id, &fx.root, vec![]));
        assert!(msg.contains(expect), "{block}: {msg}");
        assert!(!fx.zh_path(block).exists(), "{block}: 一处也不写");
        assert!(!fx.root.join("src/evil.rs").exists());
        assert_eq!(s.event_count(), count, "不留记录");
        assert_eq!(
            s.court()
                .task(edict.id)
                .unwrap()
                .changes
                .as_ref()
                .unwrap()
                .state,
            ChangeState::Proposed
        );
        assert_eq!(
            fx.status(&s, block).state,
            BlockState::AwaitingApproval { task: edict.id.0 }
        );
        s.discard_changes(edict.id).unwrap();
    }
}

#[test]
fn gate_rejects_changed_source_hash() {
    let fx = Fx::new("gate-source");
    let mut s = fx.session();
    fx.t().export(&fx.project, B1).unwrap();
    let link = TranslationLink {
        project: fx.project.clone(),
        block: B1.into(),
        kind: TranslationKind::Translate,
        source_hash: "0".repeat(64),
        context_version: 0,
        output_path: output_rel(&fx.project, B1),
        zhupi_hash: "0".repeat(64),
    };
    let seal = ziyuan_core::Seal {
        capabilities: [Capability::ReadFile, Capability::WriteFile].into(),
        scope: vec![block_dir_rel(&fx.project, B1)],
        mcp: Default::default(),
    };
    let committed = s
        .commit(|court| {
            let edict = court.new_edict(Department::Works, "译".into(), seal.clone())?;
            let issued = CourtEvent::EdictIssued(Box::new(edict.clone()));
            let mut next = court.clone();
            next.apply(&issued)?;
            Ok(vec![
                issued,
                next.propose_translation_link(edict.id, link.clone())?,
            ])
        })
        .unwrap();
    let CourtEvent::EdictIssued(edict) = &committed[0] else {
        panic!()
    };
    complete(
        &mut s,
        edict.id,
        vec![fx.zh_change(B1, fx.candidate(B1, |_| {}))],
        "译毕",
    );
    let msg = apply_error(s.apply_changes(edict.id, &fx.root, vec![]));
    assert!(msg.contains("原文已与下诏时不同"), "{msg}");
    assert!(!fx.zh_path(B1).exists());
}

#[test]
fn gate_rejects_a_stale_context_version() {
    let fx = Fx::new("gate-context");
    let mut s = fx.session();
    let edict = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    fx.t().ensure_context_draft(&fx.project).unwrap();
    assert_eq!(fx.t().approve_context(&fx.project).unwrap(), 1);
    complete(
        &mut s,
        edict.id,
        vec![fx.zh_change(B1, fx.candidate(B1, |_| {}))],
        "译毕",
    );
    let msg = apply_error(s.apply_changes(edict.id, &fx.root, vec![]));
    assert!(msg.contains("版本失效") && msg.contains("v1"), "{msg}");
    assert!(!fx.zh_path(B1).exists());
}

#[test]
fn gate_checks_bytes_after_partial_hunk_selection() {
    let fx = Fx::new("gate-hunks");
    let mut s = fx.session();
    let edict = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    // 磁盘上的旧稿缺第一段、末段待改；新稿补上第一段并改末段：两段相隔甚远，各成一段 hunk。
    let before = fx.candidate(B1, |ps| {
        ps.remove(0);
        ps.last_mut().unwrap().text = "旧".into();
    });
    fs::write(fx.zh_path(B1), &before).unwrap();
    let change = fx.zh_change(B1, fx.candidate(B1, |_| {}));
    assert_eq!(change.hunks().len(), 2);
    complete(&mut s, edict.id, vec![change.clone()], "译毕");
    let msg = apply_error(s.apply_changes(edict.id, &fx.root, vec![1]));
    assert!(msg.contains("c0001-p0001") && msg.contains("缺少"), "{msg}");
    assert_eq!(fs::read_to_string(fx.zh_path(B1)).unwrap(), before);
    s.apply_changes(edict.id, &fx.root, vec![]).unwrap();
    assert_eq!(fs::read_to_string(fx.zh_path(B1)).unwrap(), change.after);
}

#[test]
fn review_requires_an_applied_translation_and_is_read_only() {
    let fx = Fx::new("review");
    let mut s = fx.session();
    assert!(
        s.issue_review(&fx.root, &fx.project, B1).is_err(),
        "尚无初译"
    );
    let task = translated(&fx, &mut s, B1);
    assert!(s.issue_review(&fx.root, &fx.project, B1).is_err(), "待准奏");
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let count = s.event_count();
    let edicts = s.issue_review(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(edicts.len(), 2);
    let written = s.event_count() - count;
    assert!(written == 4 || written == 5, "两件诏令与两条关联同一提交");
    let kinds: Vec<_> = edicts
        .iter()
        .map(|e| {
            assert_eq!(e.department, Department::Rites);
            assert_eq!(e.seal.capabilities, BTreeSet::from([Capability::ReadFile]));
            assert_eq!(e.seal.scope, [block_dir_rel(&fx.project, B1)]);
            let link = s.court().task(e.id).unwrap().translation.clone().unwrap();
            assert!(link.output_path.is_empty());
            link.kind
        })
        .collect();
    assert_eq!(
        kinds,
        [
            TranslationKind::ReviewFidelity,
            TranslationKind::ReviewStyle
        ]
    );
    assert!(
        matches!(fx.status(&s, B1).state, BlockState::Running { ref tasks } if tasks.len() == 2)
    );
    assert!(
        s.issue_review(&fx.root, &fx.project, B1).is_err(),
        "审校未结不重复"
    );
}

#[test]
fn revise_exports_zhupi_and_reviews_then_awaits_yulan() {
    let fx = Fx::new("revise");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0002", "改得口语些")
        .unwrap();
    let reviews = s.issue_review(&fx.root, &fx.project, B1).unwrap();
    complete(
        &mut s,
        reviews[0].id,
        vec![],
        "忠实：c0001-p0001 漏译「の」",
    );
    complete(&mut s, reviews[1].id, vec![], "文风：c0001-p0003 生硬");
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Applied {
            task: task.0,
            next: NextStep::Revise
        }
    );
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(revise.department, Department::Works);
    assert!(revise.text.contains("朱批优先"));
    let dir = fx.t().block_dir(&fx.project, B1);
    let zhupi = fs::read_to_string(dir.join("zhupi.json")).unwrap();
    assert!(
        zhupi.contains("改得口语些") && zhupi.contains("c0001-p0002"),
        "{zhupi}"
    );
    let reviews_json = fs::read_to_string(dir.join("reviews.json")).unwrap();
    assert!(reviews_json.contains("漏译") && reviews_json.contains("生硬"));
    let link = s
        .court()
        .task(revise.id)
        .unwrap()
        .translation
        .clone()
        .unwrap();
    assert_eq!(link.kind, TranslationKind::Revise);
    assert_eq!(link.output_path, output_rel(&fx.project, B1));

    let after = fx.candidate(B1, |ps| ps[1].text = "改后".into());
    complete(
        &mut s,
        revise.id,
        vec![fx.zh_change(B1, after)],
        "修订毕；未采纳：无",
    );
    s.apply_changes(revise.id, &fx.root, vec![]).unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::AwaitingYulan { task: revise.id.0 }
    );
}

#[test]
fn zhupi_is_versioned_and_checks_paragraphs() {
    let fx = Fx::new("zhupi");
    let t = fx.t();
    assert_eq!(t.zhupi_version(&fx.project).unwrap(), 0);
    assert_eq!(
        t.set_zhupi(&fx.project, B1, "c0001-p0001", "甲").unwrap(),
        1
    );
    assert_eq!(
        t.set_zhupi(&fx.project, B1, "c0001-p0001", "甲").unwrap(),
        1
    );
    assert_eq!(
        t.set_zhupi(&fx.project, B1, "c0001-p0002", "乙").unwrap(),
        2
    );
    assert_eq!(
        t.set_zhupi(&fx.project, B1, "c0001-p0001", "丙").unwrap(),
        3
    );
    let z = t.zhupi(&fx.project, B1).unwrap();
    assert_eq!(z.version, 3);
    assert_eq!(z.items["c0001-p0001"].text, "丙");
    assert_eq!(t.clear_zhupi(&fx.project, B1, "c0001-p0001").unwrap(), 4);
    assert_eq!(t.clear_zhupi(&fx.project, B1, "c0001-p0001").unwrap(), 4);
    assert_eq!(t.zhupi(&fx.project, B1).unwrap().items.len(), 1);
    assert!(t.zhupi(&fx.project, B2).unwrap().items.is_empty());
    assert!(t.set_zhupi(&fx.project, B1, "c0002-p0001", "别块").is_err());
    assert!(t.set_zhupi(&fx.project, B1, "c0001-p0099", "无").is_err());
    assert!(t.set_zhupi(&fx.project, B1, "c0001-p0001", "  ").is_err());
    assert!(
        t.set_zhupi(&fx.project, "c0009-b0001", "c0009-p0001", "无")
            .is_err()
    );
    assert_eq!(t.zhupi_version(&fx.project).unwrap(), 4);
}

#[test]
fn a_failed_revise_does_not_stall_the_block() {
    let fx = Fx::new("failed-revise");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    // 呈报改动后才失败：改动无处准奏（治理层只准已完成的诏令），不得因此卡住块。
    let worker = s
        .court()
        .route(&s.court().task(revise.id).unwrap().edict)
        .unwrap()
        .worker;
    let half = fx.candidate(B1, |ps| ps[0].text = "半成品".into());
    s.commit(|_| {
        Ok(vec![
            CourtEvent::TaskAssigned {
                task: revise.id,
                worker,
                model: None,
            },
            CourtEvent::ChangesProposed {
                task: revise.id,
                changes: vec![fx.zh_change(B1, half.clone())],
            },
            CourtEvent::TaskFailed {
                task: revise.id,
                reason: "模型不可用".into(),
            },
        ])
    })
    .unwrap();
    assert_ne!(fs::read_to_string(fx.zh_path(B1)).unwrap(), half);
    let status = fx.status(&s, B1);
    assert_eq!(
        status.state,
        BlockState::Applied {
            task: task.0,
            next: NextStep::Review
        }
    );
    assert!(status.note.unwrap().contains("未成"));
    // 修订未成：可再下修订、下审校，也可御览定稿。
    let again = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    s.cancel(again.id).unwrap();
    let reviews = s.issue_review(&fx.root, &fx.project, B1).unwrap();
    for edict in &reviews {
        complete(&mut s, edict.id, vec![], "无可指摘");
    }
    let hash = s.finalize_translation(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::Finalized {
            task: task.0,
            translation_hash: hash
        }
    );
}

#[test]
fn a_revise_that_leaves_zh_json_alone_keeps_the_translation() {
    let fx = Fx::new("revise-no-change");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let kept = fs::read_to_string(fx.zh_path(B1)).unwrap();
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    // 只补建议、不改译稿。
    complete(
        &mut s,
        revise.id,
        vec![FileChange {
            path: format!("{}terms.json", proposals_rel(&fx.project, B1)),
            before: None,
            after: "{}\n".into(),
            deleted: false,
        }],
        "译稿无需改",
    );
    s.apply_changes(revise.id, &fx.root, vec![]).unwrap();
    assert_eq!(fs::read_to_string(fx.zh_path(B1)).unwrap(), kept);
    assert_eq!(
        fx.status(&s, B1).state,
        BlockState::AwaitingYulan { task: revise.id.0 }
    );
    let hash = s.finalize_translation(&fx.root, &fx.project, B1).unwrap();
    assert_eq!(hash, sha256_hex(kept.as_bytes()));
}

#[test]
fn revise_exports_only_reviews_after_the_current_translation() {
    let fx = Fx::new("revise-rounds");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let reviews = s.issue_review(&fx.root, &fx.project, B1).unwrap();
    complete(&mut s, reviews[0].id, vec![], "忠实：c0001-p0002 漏译");
    complete(&mut s, reviews[1].id, vec![], "文风：c0001-p0003 生硬");
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    let reviews_json =
        || fs::read_to_string(fx.t().block_dir(&fx.project, B1).join("reviews.json")).unwrap();
    assert!(reviews_json().contains("漏译"));
    complete(
        &mut s,
        revise.id,
        vec![fx.zh_change(B1, fx.candidate(B1, |ps| ps[1].text = "改后".into()))],
        "修订毕",
    );
    s.apply_changes(revise.id, &fx.root, vec![]).unwrap();
    // 上一轮的审校意见不再交给下一轮修订。
    let next = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    assert!(
        !reviews_json().contains("漏译") && !reviews_json().contains("生硬"),
        "{}",
        reviews_json()
    );
    s.cancel(next.id).unwrap();
}

#[test]
fn exporting_for_review_drops_the_previous_review_replies() {
    let fx = Fx::new("revise-cleanup");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    let revise = s.issue_revise(&fx.root, &fx.project, B1).unwrap();
    let dir = fx.t().block_dir(&fx.project, B1);
    assert!(dir.join("zhupi.json").is_file() && dir.join("reviews.json").is_file());
    // 修订未结：换下审校时不再带上一轮的审校回奏；朱批仍随材料导出。
    s.cancel(revise.id).unwrap();
    s.issue_review(&fx.root, &fx.project, B1).unwrap();
    assert!(dir.join("zhupi.json").is_file() && !dir.join("reviews.json").exists());
}

#[test]
fn zhupi_written_before_the_first_translation_reaches_the_model() {
    let fx = Fx::new("zhupi-early");
    let mut s = fx.session();
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0002", "此处用敬语")
        .unwrap();
    let edict = s.issue_translation(&fx.root, &fx.project, B1).unwrap();
    assert!(edict.text.contains("zhupi.json"));
    let dir = fx.t().block_dir(&fx.project, B1);
    let zhupi = fs::read_to_string(dir.join("zhupi.json")).unwrap();
    assert!(
        zhupi.contains("此处用敬语") && zhupi.contains("c0001-p0002"),
        "{zhupi}"
    );
    // 下诏后添的朱批不在模型所见之内，御览会拒签。
    complete(
        &mut s,
        edict.id,
        vec![fx.zh_change(B1, fx.candidate(B1, |_| {}))],
        "译毕",
    );
    s.apply_changes(edict.id, &fx.root, vec![]).unwrap();
    fx.t()
        .set_zhupi(&fx.project, B1, "c0001-p0003", "再短些")
        .unwrap();
    let err = s
        .finalize_translation(&fx.root, &fx.project, B1)
        .unwrap_err();
    assert!(err.to_string().contains("朱批"), "{err}");
}

#[test]
fn review_refuses_a_hand_edited_translation() {
    let fx = Fx::new("review-edited");
    let mut s = fx.session();
    let task = translated(&fx, &mut s, B1);
    s.apply_changes(task, &fx.root, vec![]).unwrap();
    fs::write(
        fx.zh_path(B1),
        fx.candidate(B1, |ps| ps[0].text = "人改".into()),
    )
    .unwrap();
    let err = s.issue_review(&fx.root, &fx.project, B1).unwrap_err();
    assert!(err.to_string().contains("不同"), "{err}");
}
