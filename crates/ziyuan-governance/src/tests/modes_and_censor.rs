use super::*;

#[test]
fn reform_changes_route() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let edict = court
        .new_edict(Department::Works, "检查源码".into(), Seal::default())
        .unwrap();
    assert!(
        court
            .route(&edict)
            .unwrap()
            .path
            .iter()
            .any(|p| p.contains("丞相"))
    );
    court
        .apply(&court.propose_reform(GovernanceMode::DirectRule).unwrap())
        .unwrap();
    assert!(
        !court
            .route(&edict)
            .unwrap()
            .path
            .iter()
            .any(|p| p.contains("丞相"))
    );
    court
        .apply(&court.propose_reform(GovernanceMode::Cabinet).unwrap())
        .unwrap();
    assert!(court.route(&edict).is_err());
    court
        .apply(&court.propose_dismissal(AgentId(6)).unwrap())
        .unwrap();
    court
        .apply(
            &court
                .propose_appointment(AgentId(6), Office::FirstGrandSecretary)
                .unwrap(),
        )
        .unwrap();
    assert!(
        court
            .route(&edict)
            .unwrap()
            .path
            .iter()
            .any(|p| p.contains("首辅"))
    );
}
#[test]
fn deputies_act_for_vacant_heads_and_ranks_follow_the_mode() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let works = |court: &Court| {
        let edict = court
            .new_edict(Department::Works, "查".into(), Seal::default())
            .unwrap();
        court.route(&edict).map(|r| r.path)
    };
    let apply = |court: &mut Court,
                 propose: &dyn Fn(&Court) -> Result<CourtEvent, GovernanceError>| {
        let event = propose(court).unwrap();
        court.apply(&event).unwrap()
    };
    // 丞相制：右丞相（#1）罢免后，左丞相署理；尚书（#2）罢免后，侍郎署理。
    apply(&mut court, &|c| c.propose_dismissal(AgentId(1)));
    assert_eq!(
        works(&court).unwrap_err(),
        GovernanceError::Vacant(Office::Chancellor)
    );
    apply(&mut court, &|c| {
        c.propose_appointment(AgentId(1), Office::ViceChancellor)
    });
    apply(&mut court, &|c| c.propose_dismissal(AgentId(2)));
    assert_eq!(
        works(&court).unwrap_err(),
        GovernanceError::Vacant(Office::Minister(Department::Works))
    );
    apply(&mut court, &|c| {
        c.propose_appointment(AgentId(2), Office::ViceMinister(Department::Works))
    });
    let path = works(&court).unwrap();
    let names: Vec<String> = court.agents().map(|a| a.name.clone()).collect();
    let name = |id: usize| names[id - 1].clone();
    assert_eq!(
        path,
        [
            "皇帝".to_owned(),
            format!("中书左丞相·{}（署理）", name(1)),
            format!("工部侍郎·{}（署理）", name(2)),
            format!("工部郎中·{}", name(4)),
        ]
    );
    let minister = Office::Minister(Department::Works);
    assert_eq!(minister.rank(court.mode()), "正三品");

    // 废相亲政：中书省官职随之撤销，六部官职保留并升为明制品级；内阁官职不可任命。
    apply(&mut court, &|c| {
        c.propose_reform(GovernanceMode::DirectRule)
    });
    assert_eq!(court.office_of(AgentId(1)), None);
    assert_eq!(
        court.office_of(AgentId(2)),
        Some(Office::ViceMinister(Department::Works))
    );
    assert_eq!(minister.rank(court.mode()), "正二品");
    assert_eq!(works(&court).unwrap().len(), 3);
    assert_eq!(
        court.propose_appointment(AgentId(1), Office::SecondGrandSecretary),
        Err(GovernanceError::OfficeNotInMode(
            Office::SecondGrandSecretary
        ))
    );
    // 内阁制：次辅在首辅空缺时署理。
    apply(&mut court, &|c| c.propose_reform(GovernanceMode::Cabinet));
    apply(&mut court, &|c| {
        c.propose_appointment(AgentId(1), Office::SecondGrandSecretary)
    });
    assert_eq!(
        works(&court).unwrap()[1],
        format!("内阁次辅·{}（署理）", name(1))
    );
}
#[test]
fn abolition_purges_chancellors_and_cabinet_edicts_need_approval() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let apply = |events: Vec<CourtEvent>, court: &mut Court| {
        for e in events {
            court.apply(&e).unwrap();
        }
    };
    // 革去右丞相 #1 并废相；被革者不能再任官，也不入荐举（一键朱元璋见本测试末尾）。
    apply(
        vec![
            court.propose_purge(AgentId(1)).unwrap(),
            court.propose_reform(GovernanceMode::DirectRule).unwrap(),
        ],
        &mut court,
    );
    assert!(court.is_purged(AgentId(1)) && court.office_of(AgentId(1)).is_none());
    assert!(!court.is_purged(AgentId(2)));
    assert_eq!(
        court.propose_abolition(),
        Err(GovernanceError::NoChancellery)
    );
    apply(
        vec![court.propose_reform(GovernanceMode::Cabinet).unwrap()],
        &mut court,
    );
    assert_eq!(
        court.propose_appointment(AgentId(1), Office::FirstGrandSecretary),
        Err(GovernanceError::Purged(AgentId(1)))
    );
    assert!(
        court
            .recommend(Office::FirstGrandSecretary)
            .unwrap()
            .iter()
            .all(|c| c.agent.id != AgentId(1))
    );
    assert_eq!(
        court.propose_purge(AgentId(1)),
        Err(GovernanceError::Purged(AgentId(1)))
    );

    // 内阁制：未批红的诏令不可执行；批红一次后可执行，不能重复批红。
    apply(
        vec![court.propose_dismissal(AgentId(6)).unwrap()],
        &mut court,
    );
    apply(
        vec![
            court
                .propose_appointment(AgentId(6), Office::FirstGrandSecretary)
                .unwrap(),
        ],
        &mut court,
    );
    let edict = court
        .new_edict(Department::Works, "查".into(), Seal::default())
        .unwrap();
    let id = edict.id;
    apply(vec![CourtEvent::EdictIssued(Box::new(edict))], &mut court);
    assert!(court.runnable_tasks().is_empty());
    assert_eq!(court.open_tasks(), [id]);
    // 票拟只能拟派本部在任官员；拟派尚书后，派工改给尚书（路线注明票拟），不再按旧例给郎中。
    let none = TokenUsage::default();
    assert_eq!(
        court.propose_draft(id, AgentId(3), String::new(), None, none),
        Err(GovernanceError::NotEligible {
            worker: AgentId(3),
            department: Department::Works
        })
    );
    assert_eq!(
        court.route(&court.task(id).unwrap().edict).unwrap().worker,
        AgentId(4)
    );
    let used = TokenUsage {
        input: 100,
        output: 10,
        cache_read: 0,
        cache_write: 0,
    };
    apply(
        vec![
            court
                .propose_draft(id, AgentId(2), "尚书亲办".into(), Some("pro".into()), used)
                .unwrap(),
        ],
        &mut court,
    );
    let route = court.route_task(court.task(id).unwrap()).unwrap();
    assert_eq!(route.worker, AgentId(2));
    assert!(
        route.path.last().unwrap().ends_with("（票拟）"),
        "{:?}",
        route.path
    );
    let task = court.task(id).unwrap();
    assert_eq!(
        (task.usage, task.draft.as_ref().unwrap().usage),
        (used, used)
    );
    apply(vec![court.propose_approval(id).unwrap()], &mut court);
    assert_eq!(court.runnable_tasks(), [id]);
    assert_eq!(
        court.propose_approval(id),
        Err(GovernanceError::AlreadyApproved(id))
    );
    // 其他制度不批红，诏令直接可执行。
    apply(
        vec![court.propose_reform(GovernanceMode::DirectRule).unwrap()],
        &mut court,
    );
    assert_eq!(
        court.propose_approval(id),
        Err(GovernanceError::ApprovalNotNeeded)
    );

    // 一键朱元璋：复设丞相后一键株连——在任官员（含六部）全部革职，白身 #11 幸免。
    apply(
        vec![
            court.propose_reform(GovernanceMode::Chancellor).unwrap(),
            CourtEvent::AgentRegistered(Agent {
                id: AgentId(11),
                name: "白身".into(),
                speciality: Department::Works,
            }),
        ],
        &mut court,
    );
    apply(
        vec![
            court
                .propose_appointment(AgentId(6), Office::Chancellor)
                .unwrap(),
        ],
        &mut court,
    );
    let holders: Vec<_> = court
        .agents()
        .filter(|a| court.office_of(a.id).is_some())
        .map(|a| a.id)
        .collect();
    assert!(holders.len() >= 3, "{holders:?}");
    apply(court.propose_abolition().unwrap(), &mut court);
    assert_eq!(court.mode(), GovernanceMode::DirectRule);
    assert!(holders.iter().all(|&a| court.is_purged(a)));
    assert!(court.agents().all(|a| court.office_of(a.id).is_none()));
    assert!(!court.is_purged(AgentId(11)));
}
#[test]
fn censorate_reviews_completed_edicts_and_feeds_the_service_record() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    let mut apply = |events: Vec<CourtEvent>| {
        for e in events {
            court.apply(&e).unwrap();
        }
    };
    let edict = Edict {
        id: TaskId(1),
        department: Department::Works,
        text: "查".into(),
        seal: Seal::default(),
    };
    apply(vec![
        CourtEvent::EdictIssued(Box::new(edict)),
        CourtEvent::TaskAssigned {
            task: TaskId(1),
            worker: AgentId(4),
            model: None,
        },
    ]);
    let report = |censor: u64, verdict, evidence| CourtEvent::CensorReported {
        task: TaskId(1),
        censor: AgentId(censor),
        verdict,
        note: "核".into(),
        evidence,
        model: None,
        usage: TokenUsage::default(),
    };
    // 未完成不复核；完成后，非御史不能复核，经手者任御史也须回避。
    assert_eq!(
        court.propose_censure_check(TaskId(1), AgentId(4)),
        Err(GovernanceError::NotCompleted(TaskId(1)))
    );
    for e in [
        CourtEvent::TaskCompleted {
            task: TaskId(1),
            worker: AgentId(4),
            summary: "src/lib.rs:3".into(),
        },
        CourtEvent::OfficialDismissed { agent: AgentId(4) },
        CourtEvent::OfficialAppointed {
            agent: AgentId(4),
            office: Office::Censor,
        },
    ] {
        court.apply(&e).unwrap();
    }
    assert_eq!(
        court.propose_censure_check(TaskId(1), AgentId(5)),
        Err(GovernanceError::NotCensor(AgentId(5)))
    );
    assert_eq!(
        court.apply(&report(4, CensorVerdict::Endorsed, Evidence::default())),
        Err(GovernanceError::SelfReview(AgentId(4)))
    );
    // 御史不随改制撤销；改由吏部郎中 #5 任御史后背书，证据属实。
    court
        .apply(&CourtEvent::InstitutionReformed(GovernanceMode::Cabinet))
        .unwrap();
    assert_eq!(court.office_of(AgentId(4)), Some(Office::Censor));
    for e in [
        CourtEvent::OfficialDismissed { agent: AgentId(4) },
        CourtEvent::OfficialDismissed { agent: AgentId(5) },
        CourtEvent::OfficialAppointed {
            agent: AgentId(5),
            office: Office::Censor,
        },
    ] {
        court.apply(&e).unwrap();
    }
    let sound = Evidence {
        cited: 1,
        missing: 0,
        tests: None,
    };
    court
        .apply(&report(5, CensorVerdict::Endorsed, sound))
        .unwrap();
    assert_eq!(
        court.apply(&report(5, CensorVerdict::Impeached, sound)),
        Err(GovernanceError::AlreadyCensured(TaskId(1)))
    );
    let record = court.service_record(AgentId(4));
    assert_eq!(
        (
            record.endorsed,
            record.impeached,
            record.verified,
            record.unreviewed
        ),
        (1, 0, 1, 1)
    );
    assert_eq!(record.merit(), 2);
    // 证据：引用有一处查无实据，或测试失败，都不算有据可查。
    let flawed = Evidence {
        cited: 2,
        missing: 1,
        tests: Some(true),
    };
    let failing = Evidence {
        cited: 0,
        missing: 0,
        tests: Some(false),
    };
    assert!(!flawed.verified() && !failing.verified() && !Evidence::default().verified());
}

#[test]
fn caning_needs_repeated_impeachments_and_lifts_after_redemption_or_pardon() {
    let mut court = Court::replay(&founding_events(1)).unwrap();
    // #6 改任左都御史；#4（工部郎中）承办的诏令由他复核。
    for e in [
        CourtEvent::OfficialDismissed { agent: AgentId(6) },
        CourtEvent::OfficialAppointed {
            agent: AgentId(6),
            office: Office::Censor,
        },
    ] {
        court.apply(&e).unwrap();
    }
    let mut next = 0;
    let mut finish = |court: &mut Court, impeach: bool| {
        next += 1;
        let task = TaskId(next);
        let verdict = if impeach {
            CourtEvent::CensorReported {
                task,
                censor: AgentId(6),
                verdict: CensorVerdict::Impeached,
                note: "不实".into(),
                evidence: Evidence::default(),
                model: None,
                usage: TokenUsage::default(),
            }
        } else {
            CourtEvent::TaskReviewed {
                task,
                verdict: Verdict::Accepted,
                note: String::new(),
            }
        };
        for e in [
            CourtEvent::EdictIssued(Box::new(Edict {
                id: task,
                department: Department::Works,
                text: "办".into(),
                seal: Seal::default(),
            })),
            CourtEvent::TaskAssigned {
                task,
                worker: AgentId(4),
                model: None,
            },
            CourtEvent::TaskCompleted {
                task,
                worker: AgentId(4),
                summary: "毕".into(),
            },
            verdict,
        ] {
            court.apply(&e).unwrap();
        }
    };
    let clerk = AgentId(4);
    let cane = |court: &mut Court| court.apply(&CourtEvent::OfficialCaned { agent: clerk });
    // 弹劾不足两次不能杖；未任官职者无级可降。
    finish(&mut court, true);
    assert!(
        matches!(cane(&mut court), Err(GovernanceError::Court(why)) if why.contains("遭弹劾 1 次"))
    );
    finish(&mut court, true);
    assert!(court.propose_caning(AgentId(2)).is_err());
    cane(&mut court).unwrap();
    assert_eq!(
        (court.demotion(clerk), court.redemption_left(clerk)),
        (1, Some(3))
    );
    // 降级留用期间收回写权；同一批弹劾不能再杖。
    let works = Edict {
        id: TaskId(99),
        department: Department::Works,
        text: "改".into(),
        seal: Seal {
            capabilities: [
                Capability::ReadFile,
                Capability::WriteFile,
                Capability::RunTests,
            ]
            .into(),
            scope: vec![".".into()],
            mcp: Default::default(),
        },
    };
    let seal = court.effective_seal(clerk, &works).unwrap();
    assert_eq!(seal.capabilities, [Capability::ReadFile].into());
    assert!(cane(&mut court).is_err());
    // 未立功又遭两次弹劾，再杖则再降一级，立功的件数重新算起。
    finish(&mut court, false);
    finish(&mut court, false);
    assert_eq!(court.redemption_left(clerk), Some(1));
    finish(&mut court, true);
    finish(&mut court, true);
    cane(&mut court).unwrap();
    assert_eq!(
        (court.demotion(clerk), court.redemption_left(clerk)),
        (2, Some(3))
    );
    // 宽宥即复；再宽宥报错。
    court
        .apply(&CourtEvent::OfficialPardoned { agent: clerk })
        .unwrap();
    assert_eq!(court.demotion(clerk), 0);
    assert_eq!(court.effective_seal(clerk, &works).unwrap(), works.seal);
    assert!(court.propose_pardon(clerk).is_err());
    // 宽宥后再杖从一级起；获采纳三件即戴罪立功，自动复职。
    finish(&mut court, true);
    finish(&mut court, true);
    cane(&mut court).unwrap();
    assert_eq!(court.demotion(clerk), 1);
    for _ in 0..3 {
        finish(&mut court, false);
    }
    assert_eq!(
        (court.demotion(clerk), court.redemption_left(clerk)),
        (0, None)
    );
    assert!(court.propose_pardon(clerk).is_err(), "已立功，无须宽宥");
    assert_eq!(court.service_record(clerk).caned, 3);
}
