use super::*;

#[cfg(debug_assertions)]
fn run_with_interrupt(workspace: &Path, point: &str, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ziyuan"))
        .args(args)
        .current_dir(workspace)
        .env("ZIYUAN_INTERRUPT_RECOVERY", point)
        .output()
        .expect("运行 ziyuan");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// 已发布、目标已写、批次未追加：真实准奏在写目标后中断的现场。
#[cfg(debug_assertions)]
fn published_continue(name: &str) -> Real {
    real_scene(name, "approve-after-target")
}

#[cfg(debug_assertions)]
fn with_state(record: &ziyuan_storage::recovery::RecoveryRecordV2, state: RecordState) -> Vec<u8> {
    let mut record = record.clone();
    record.state = state;
    ziyuan_storage::recovery::encode_record_v2(&record).expect("编码")
}

#[cfg(debug_assertions)]
fn interrupted_finish(real: &Real, point: &str, prepared: bool) -> i32 {
    let mut args = vec!["text", "recovery", "finish", real.op(), "--yes"];
    if prepared {
        args.push("--confirm-prepared");
    }
    run_with_interrupt(real.temp.path(), point, &args).0
}

#[cfg(debug_assertions)]
#[test]
fn interrupted_before_events_resumes_and_finishes() {
    let real = published_continue("interrupt-before-events");
    let before = real.evidence();
    assert_ne!(
        interrupted_finish(&real, "before-events", false),
        0,
        "中断点必须中止进程"
    );
    assert_eq!(real.evidence(), before, "补事件前中断不得改盘");

    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.batch());
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
}

#[cfg(debug_assertions)]
#[test]
fn interrupted_after_events_resumes_without_duplicating() {
    let real = published_continue("interrupt-after-events");
    assert_ne!(
        interrupted_finish(&real, "after-events", false),
        0,
        "中断点必须中止进程"
    );
    let log = real.log();
    assert_eq!(log, real.batch());
    assert_eq!(
        real.record_bytes(),
        Some(with_state(&real.record, RecordState::Published))
    );
    assert_eq!(real.generation(), real.record.generation_before + 1);

    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), log, "重试不得重复追加");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
}

#[cfg(debug_assertions)]
#[test]
fn interrupted_after_finish_only_removes_the_record() {
    let real = published_continue("interrupt-after-finish");
    assert_ne!(
        interrupted_finish(&real, "after-finish", false),
        0,
        "中断点必须中止进程"
    );
    let log = real.log();
    assert_eq!(log, real.batch());
    assert_eq!(
        real.record_bytes(),
        Some(with_state(&real.record, RecordState::Completed))
    );
    assert_eq!(real.generation(), real.record.generation_after);

    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
    assert_eq!(real.log(), log);
}

#[cfg(debug_assertions)]
#[test]
fn interrupted_prepared_continue_keeps_or_publishes_the_record() {
    // 真正的“已准备”现场：补事件前中断，记录仍是已准备，盘上一字不动。
    let real = published_continue("interrupt-prepared-before");
    let prepared = with_state(&real.record, RecordState::Prepared);
    std::fs::write(real.temp.path().join(".ziyuan/recovery.json"), &prepared).unwrap();
    let before = real.evidence();
    assert_ne!(
        interrupted_finish(&real, "before-events", true),
        0,
        "中断点必须中止进程"
    );
    assert_eq!(real.evidence(), before, "已准备补事件前中断不得改盘");

    // 补事件后中断：记录已显式推进为已发布，批次恰好追加一次。
    assert_ne!(
        interrupted_finish(&real, "after-events", true),
        0,
        "中断点必须中止进程"
    );
    let log = real.log();
    assert_eq!(log, real.batch());
    assert_eq!(
        real.record_bytes(),
        Some(with_state(&real.record, RecordState::Published))
    );
    assert_eq!(real.generation(), real.record.generation_before + 1);

    // 现在是已发布：再带 --confirm-prepared 是用法错误，不改盘；去掉后收尾。
    let before = real.evidence();
    let (code, _stdout, stderr) = real.recovery("finish", true);
    assert_eq!(code, 2, "{stderr}");
    assert_eq!(
        real.evidence(),
        before,
        "已发布带 --confirm-prepared 不得改盘"
    );
    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), log, "重试不得重复追加");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
}
#[test]
fn prepared_record_requires_confirmation() {
    let (temp, _record) = scene(
        "prepared-no-confirm",
        |r| r.state = RecordState::Prepared,
        |_| Some(prefix()),
        true,
    );
    let before = evidence(&temp);
    for (action, result) in [("finish", finish(&temp)), ("abandon", abandon(&temp))] {
        let (code, _stdout, stderr) = result;
        assert_ne!(code, 0);
        assert!(stderr.contains("--confirm-prepared"), "{action}: {stderr}");
        assert!(stderr.contains(OPERATION), "{action}: {stderr}");
        assert_untouched(&temp, &before, action);
        assert_eq!(generation(&temp), 1);
    }
}

#[cfg(debug_assertions)]
#[test]
fn prepared_record_with_confirmation_continues() {
    let real = published_continue("prepared-continue");
    let prepared = with_state(&real.record, RecordState::Prepared);
    std::fs::write(real.temp.path().join(".ziyuan/recovery.json"), &prepared).unwrap();
    let (code, stdout, stderr) = real.recovery("finish", true);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.log(), real.batch());
    assert_eq!(real.generation(), real.record.generation_after);
}
#[test]
fn prepared_record_is_not_published_when_the_append_check_fails() {
    // 前缀里有一条本版读不了的事件：原始前缀摘要对得上，补事件时却读不出历史。
    // 此时记录必须仍是“已准备”，不能先改成已发布再失败。
    let future = "v1\tFUTUREKIND\tx\n";
    let (temp, _record) = scene(
        "prepared-append-fails",
        |r| {
            r.state = RecordState::Prepared;
            let raw = prefix() + future;
            r.events.expected_events += 1;
            r.events.expected_bytes = raw.len() as u64;
            r.events.history_sha256 = ziyuan_storage::content_sha256(raw.as_bytes());
        },
        |_| Some(prefix() + future),
        true,
    );
    let before = evidence(&temp);
    let (code, _stdout, stderr) = confirmed(&temp, "finish");
    assert_ne!(code, 0, "{stderr}");
    assert!(stderr.contains("更新版本"), "{stderr}");
    assert_untouched(&temp, &before, "补事件失败");
}

#[test]
fn prepared_record_with_confirmation_can_be_abandoned() {
    let (temp, _record) = scene(
        "prepared-abandon",
        |r| r.state = RecordState::Prepared,
        |_| Some(prefix()),
        false,
    );
    let (code, stdout, stderr) = confirmed(&temp, "abandon");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(!temp.path().join(".ziyuan/recovery.json").exists());
    assert_eq!(read_log(&temp), prefix());
    assert_eq!(generation(&temp), 2);
}

#[test]
fn prepared_record_with_existing_batch_is_refused() {
    let (temp, _record) = scene(
        "prepared-exact",
        |r| r.state = RecordState::Prepared,
        |r| Some(prefix() + &lines(r)),
        true,
    );
    let before = evidence(&temp);
    let (code, _stdout, stderr) = confirmed(&temp, "finish");
    assert_ne!(code, 0);
    assert!(stderr.contains("矛盾"), "{stderr}");
    assert!(stderr.contains("保留现场"), "{stderr}");
    assert_untouched(&temp, &before, "finish");
}

// ---- 真实人工准奏现场：走真实命令行，在准奏事务的中断点上停下 ----

fn ok_out(workspace: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = run(workspace, args);
    assert_eq!(code, 0, "{args:?}: {stdout}{stderr}");
    stdout
}

fn ok_value(workspace: &Path, args: &[&str]) -> serde_json::Value {
    let stdout = ok_out(workspace, args);
    serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{args:?} 不是 JSON：{e}\n{stdout}"))
}

/// 开国、建项目、导入一章；返回项目 ID、首块 ID 与其段 ID。
fn real_project(temp: &Temp) -> (String, String, Vec<String>) {
    let root = temp.path();
    ok_out(root, &["init"]);
    let project = ok_value(
        root,
        &[
            "text",
            "init",
            "--title",
            "准奏",
            "--language",
            "ja",
            "--source",
            "https://example.invalid/work",
            "--rights",
            "用户自述：仅供个人学习",
            "--json",
        ],
    );
    let id = project["id"].as_str().unwrap().to_owned();
    std::fs::write(root.join("a.txt"), "夜が明ける。\n\n港に船が着く。\n").unwrap();
    let project = ok_value(root, &["text", "import", &id, "a.txt", "--json"]);
    let block = &project["chapters"][0]["blocks"][0];
    let paragraphs = block["paragraphs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect();
    (
        id,
        block["block_id"].as_str().unwrap().to_owned(),
        paragraphs,
    )
}

/// 保存一份完整草稿并送审；`n` 只区分保存请求。
fn save_and_submit(
    temp: &Temp,
    project: &str,
    block: &str,
    paragraphs: &[String],
    text: &str,
    n: u32,
) {
    let root = temp.path();
    let view = ok_value(root, &["text", "human", "show", project, block, "--json"]);
    let save = serde_json::json!({
        "request_id": format!("save-{n}"),
        "expected_revision": view["draft"]["revision"],
        "basis": view["basis"],
        "paragraphs": paragraphs
            .iter()
            .map(|id| serde_json::json!({"id": id, "text": text}))
            .collect::<Vec<_>>(),
    });
    std::fs::write(root.join("draft.json"), save.to_string()).unwrap();
    ok_out(
        root,
        &[
            "text",
            "human",
            "save",
            project,
            block,
            "--file",
            "draft.json",
        ],
    );
    let submitted = ok_out(root, &["text", "human", "submit", project, block]);
    assert!(submitted.contains("已送审"), "{submitted}");
    assert!(
        submitted.contains(&format!(
            "下一步：ziyuan text human approve {project} {block}"
        )),
        "{submitted}"
    );
}

struct Real {
    temp: Temp,
    project: String,
    block: String,
    /// 准奏开始前事件簿的原始字节：记录的固定前缀。
    prefix: String,
    record: ziyuan_storage::recovery::RecoveryRecordV2,
}

impl Real {
    fn op(&self) -> &str {
        &self.record.operation_id
    }
    fn target(&self) -> std::path::PathBuf {
        let ziyuan_storage::recovery::ApplicationV2::Human(app) = &self.record.application else {
            unreachable!("人工准奏只写人工记录")
        };
        self.temp.path().join(&app.logical_path)
    }
    fn evidence(&self) -> Vec<(String, Option<Vec<u8>>)> {
        let root = self.temp.path();
        [
            root.join(".ziyuan/recovery.json"),
            root.join(".ziyuan/write.generation"),
            root.join(".ziyuan/court.log"),
            self.target(),
        ]
        .into_iter()
        .map(|path| (path.display().to_string(), std::fs::read(&path).ok()))
        .collect()
    }
    fn recovery(&self, action: &str, prepared: bool) -> (i32, String, String) {
        let mut args = vec!["text", "recovery", action, self.op(), "--yes"];
        if prepared {
            args.push("--confirm-prepared");
        }
        run(self.temp.path(), &args)
    }
    fn log(&self) -> String {
        read_log(&self.temp)
    }
    fn batch(&self) -> String {
        self.prefix.clone() + &lines(&self.record)
    }
    fn generation(&self) -> u64 {
        generation(&self.temp)
    }
    fn record_bytes(&self) -> Option<Vec<u8>> {
        std::fs::read(self.temp.path().join(".ziyuan/recovery.json")).ok()
    }
    fn after(&self) -> String {
        let ziyuan_storage::recovery::ApplicationV2::Human(app) = &self.record.application else {
            unreachable!()
        };
        app.after.clone()
    }
    fn target_hash(&self) -> Option<String> {
        std::fs::read(self.target())
            .ok()
            .map(|bytes| ziyuan_storage::content_sha256(&bytes))
    }
}

/// 在准奏事务的中断点 `point` 上中止真实子进程，读出盘上的恢复记录。
#[cfg(debug_assertions)]
fn interrupted_approval(temp: Temp, project: String, block: String, point: &str) -> Real {
    let prefix = read_log(&temp);
    let (code, stdout, stderr) = run_with_interrupt(
        temp.path(),
        point,
        &["text", "human", "approve", &project, &block],
    );
    assert_ne!(code, 0, "中断点必须中止进程：{stdout}{stderr}");
    let bytes = std::fs::read(temp.path().join(".ziyuan/recovery.json")).expect("记录仍在");
    let ziyuan_storage::recovery::DecodedRecovery::V2(record) =
        ziyuan_storage::recovery::decode_record_any(&bytes).expect("解码记录")
    else {
        panic!("人工准奏只写第二版记录")
    };
    assert_eq!(record.state, RecordState::Published);
    Real {
        temp,
        project,
        block,
        prefix,
        record,
    }
}

#[cfg(debug_assertions)]
fn real_scene(name: &str, point: &str) -> Real {
    let temp = Temp::new(name);
    let (project, block, paragraphs) = real_project(&temp);
    save_and_submit(&temp, &project, &block, &paragraphs, "天亮了。", 1);
    interrupted_approval(temp, project, block, point)
}

#[cfg(debug_assertions)]
#[test]
fn approval_interrupted_after_publish_leaves_old_target_and_can_be_abandoned() {
    let real = real_scene("approve-after-publish", "approve-after-publish");
    assert_eq!(real.log(), real.prefix, "发布记录后中断：事件簿不动");
    assert_eq!(real.target_hash(), None, "目标仍是旧内容（不存在）");
    assert_eq!(real.generation(), real.record.generation_before + 1);
    assert_eq!(real.record.targets.len(), 1);

    let before = real.evidence();
    let (code, stdout, _) = run(real.temp.path(), &["text", "recovery", "status", "--json"]);
    assert_eq!(code, 1);
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["kind"], "human");
    assert_eq!(value["operation_id"], real.op());
    assert_eq!(value["project"], real.project.as_str());
    assert_eq!(real.evidence(), before, "status 只读");
    let (code, _, stderr) = real.recovery("finish", false);
    assert_ne!(code, 0);
    assert!(stderr.contains("没有完成"), "{stderr}");
    assert_eq!(real.evidence(), before, "finish 拒绝不改盘");
    let blocked = run(
        real.temp.path(),
        &["text", "human", "approve", &real.project, &real.block],
    );
    assert_ne!(blocked.0, 0, "有未收尾记录时不得再准奏");
    assert_eq!(real.evidence(), before);

    let (code, stdout, stderr) = real.recovery("abandon", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.prefix, "放弃不得追加事件");
    assert_eq!(real.target_hash(), None);
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);

    // 放弃后同一送审可重新准奏，这次走完。
    let out = ok_out(
        real.temp.path(),
        &["text", "human", "approve", &real.project, &real.block],
    );
    assert!(out.contains("已准奏并落盘"), "{out}");
    assert_eq!(real.target_hash(), Some(real.after()));
    ok_out(
        real.temp.path(),
        &["text", "human", "finalize", &real.project, &real.block],
    );
}

#[cfg(debug_assertions)]
#[test]
fn approval_interrupted_after_target_is_finished_by_appending_the_recorded_batch() {
    let real = real_scene("approve-after-target", "approve-after-target");
    assert_eq!(real.log(), real.prefix, "写目标后中断：批次未追加");
    assert_eq!(real.target_hash(), Some(real.after()));
    let before = real.evidence();
    let (code, _, stderr) = real.recovery("abandon", false);
    assert_ne!(code, 0, "目标已写，不能放弃：{stderr}");
    assert_eq!(real.evidence(), before, "abandon 拒绝不改盘");

    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.batch(), "补记恰为记录里的固定批次");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
    assert_eq!(real.target_hash(), Some(real.after()));
    let out = ok_out(
        real.temp.path(),
        &["text", "human", "finalize", &real.project, &real.block],
    );
    assert!(
        out.contains(&format!(
            "下一步：ziyuan text export-finished {}",
            real.project
        )),
        "{out}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn approval_interrupted_after_append_is_finished_without_duplicating() {
    let real = real_scene("approve-after-append", "approve-after-append");
    assert_eq!(real.log(), real.batch(), "追加后中断：批次已在固定位置");
    assert_eq!(real.target_hash(), Some(real.after()));
    let before = real.evidence();
    let (code, _, _) = real.recovery("abandon", false);
    assert_ne!(code, 0, "批次已追加，不能放弃");
    assert_eq!(real.evidence(), before);

    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.batch(), "不得重复追加");
    assert_eq!(real.record_bytes(), None);
    assert_eq!(real.generation(), real.record.generation_after);
    let applied = ok_value(
        real.temp.path(),
        &[
            "text",
            "human",
            "apply",
            &real.project,
            &real.block,
            "--json",
        ],
    );
    assert_eq!(applied["already_written"], true);
    assert_eq!(real.log(), real.batch(), "apply 只读");
}

#[cfg(debug_assertions)]
#[test]
fn recovery_finish_redoes_the_human_admission_before_appending() {
    let temp = Temp::new("approve-recheck");
    let (project, block, paragraphs) = real_project(&temp);
    // 先借命令行写一份朱批，取下字节后删掉：送审时没有朱批，事后再放回即“材料已变”。
    ok_out(
        temp.path(),
        &["text", "zhupi", &project, &block, &paragraphs[0], "朱批"],
    );
    let zhupi = temp
        .path()
        .join(".ziyuan/text-projects")
        .join(&project)
        .join("zhupi.json");
    let changed = std::fs::read(&zhupi).expect("朱批文件");
    std::fs::remove_file(&zhupi).unwrap();
    save_and_submit(&temp, &project, &block, &paragraphs, "天亮了。", 1);
    let real = interrupted_approval(temp, project, block, "approve-after-target");
    std::fs::write(&zhupi, &changed).unwrap();

    let before = real.evidence();
    let (code, _, stderr) = real.recovery("finish", false);
    assert_ne!(code, 0);
    assert!(stderr.contains("补记前复核未通过"), "{stderr}");
    assert!(stderr.contains("朱批已变"), "{stderr}");
    assert_eq!(real.evidence(), before, "复核失败不改盘");

    // 已准备的同一现场：--confirm-prepared 也要先复核，记录不得被推进。
    let prepared = with_state(&real.record, RecordState::Prepared);
    std::fs::write(real.temp.path().join(".ziyuan/recovery.json"), &prepared).unwrap();
    let before = real.evidence();
    let (code, _, stderr) = real.recovery("finish", true);
    assert_ne!(code, 0);
    assert!(stderr.contains("补记前复核未通过"), "{stderr}");
    assert_eq!(real.evidence(), before, "复核失败不改盘");

    // 材料复原后复核通过，按记录补记。
    std::fs::remove_file(&zhupi).unwrap();
    let (code, stdout, stderr) = real.recovery("finish", true);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.batch());
    assert_eq!(real.generation(), real.record.generation_after);
}

#[cfg(debug_assertions)]
#[test]
fn same_byte_approval_interrupted_has_zero_targets_and_checks_the_logical_output() {
    let temp = Temp::new("approve-same-bytes");
    let (project, block, paragraphs) = real_project(&temp);
    save_and_submit(&temp, &project, &block, &paragraphs, "天亮了。", 1);
    ok_out(temp.path(), &["text", "human", "approve", &project, &block]);
    ok_out(
        temp.path(),
        &["text", "human", "finalize", &project, &block],
    );
    // 第二轮：新修订号、同一字节。
    save_and_submit(&temp, &project, &block, &paragraphs, "天亮了。", 2);
    let real = interrupted_approval(temp, project, block, "approve-after-target");
    assert!(real.record.targets.is_empty(), "同字节准奏零目标");
    let written = std::fs::read(real.target()).unwrap();

    // 逻辑输出不在：不能收尾。
    std::fs::remove_file(real.target()).unwrap();
    let before = real.evidence();
    let (code, _, stderr) = real.recovery("finish", false);
    assert_ne!(code, 0, "{stderr}");
    assert_eq!(real.evidence(), before);

    std::fs::write(real.target(), &written).unwrap();
    let (code, stdout, stderr) = real.recovery("finish", false);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(real.log(), real.batch());
    assert_eq!(real.generation(), real.record.generation_after);
    let out = ok_out(
        real.temp.path(),
        &["text", "human", "finalize", &real.project, &real.block],
    );
    assert!(out.contains("已定稿"), "第二轮须能再定稿：{out}");
}

/// 把一份记录直接放上盘：占下奇数代次后写入，模拟记录本身与准入不一致的现场。
fn place_record(temp: &Temp, record: &ziyuan_storage::recovery::RecoveryRecordV2) {
    let ws = Workspace::open(temp.path()).expect("打开工作目录");
    let mut guard = ws.lock(LockScope::Workspace).expect("取锁");
    guard.reserve().expect("占下奇数世代");
    let bytes = ziyuan_storage::recovery::encode_record_v2(record).expect("编码");
    std::fs::write(temp.path().join(".ziyuan/recovery.json"), bytes).expect("写记录");
}

fn approval_line(line: &str) -> ziyuan_core::HumanApproval {
    match ziyuan_storage::decode_event_line(line) {
        Ok(ziyuan_core::CourtEvent::HumanTranslationApproved { approval }) => *approval,
        other => panic!("不是准奏事件：{other:?}"),
    }
}

fn approval_event(approval: ziyuan_core::HumanApproval) -> String {
    ziyuan_storage::encode_event_line(&ziyuan_core::CourtEvent::HumanTranslationApproved {
        approval: Box::new(approval),
    })
}

#[cfg(debug_assertions)]
#[test]
fn recovery_finish_refuses_a_record_whose_target_is_not_the_frozen_candidate() {
    use ziyuan_storage::recovery::ApplicationV2;
    let real = real_scene("forged-target", "approve-after-target");
    let forged = b"forged target\n";
    let after = ziyuan_storage::content_sha256(forged);
    let mut record = real.record.clone();
    let last = record.events.encoded_events.len() - 1;
    let mut approval = approval_line(&record.events.encoded_events[last]);
    approval.request.target.after = after.clone();
    approval.request_hash = ziyuan_governance::human_approval_request_hash(&approval.request);
    let ApplicationV2::Human(app) = &mut record.application else {
        unreachable!()
    };
    app.after = after.clone();
    app.approval_request_hash = approval.request_hash.clone();
    record.targets[0].after = FileState::Present(after);
    record.events.encoded_events[last] = approval_event(approval);
    std::fs::write(
        real.temp.path().join(".ziyuan/recovery.json"),
        ziyuan_storage::recovery::encode_record_v2(&record).expect("编码"),
    )
    .unwrap();
    std::fs::write(real.target(), forged).unwrap();

    let before = real.evidence();
    let (code, _, stderr) = real.recovery("finish", false);
    assert_ne!(code, 0);
    assert!(stderr.contains("补记前复核未通过"), "{stderr}");
    assert!(stderr.contains("冻结候选"), "{stderr}");
    assert_eq!(real.evidence(), before, "复核失败不改盘");
}

#[test]
fn recovery_finish_refuses_a_record_whose_predecessor_was_replaced() {
    use ziyuan_storage::recovery::{ApplicationV2, HumanApplication, RecoveryRecordV2};
    let temp = Temp::new("forged-previous");
    let (project, block, paragraphs) = real_project(&temp);
    save_and_submit(&temp, &project, &block, &paragraphs, "天亮了。", 1);
    ok_out(temp.path(), &["text", "human", "approve", &project, &block]);
    save_and_submit(&temp, &project, &block, &paragraphs, "黎明。", 2);
    ok_out(temp.path(), &["text", "human", "approve", &project, &block]);
    // 第二轮已准奏；再造一份引用同一送审、仍以第一轮为前一来源的准奏记录。
    let log = read_log(&temp);
    let last = log.lines().last().unwrap();
    let mut approval = approval_line(last);
    let operation = "f".repeat(32);
    approval.request.request_id = "approve-again".into();
    approval.request_hash = ziyuan_governance::human_approval_request_hash(&approval.request);
    approval.operation_id = operation.clone();
    let r = approval.request.clone();
    let ws = Workspace::open(temp.path()).unwrap();
    let generation = ws.generation().unwrap();
    let record = RecoveryRecordV2 {
        operation_id: operation.clone(),
        workspace: record_root(ws.root()),
        generation_before: generation,
        generation_after: generation + 2,
        state: RecordState::Published,
        application: ApplicationV2::Human(HumanApplication {
            project: project.clone(),
            block: block.clone(),
            approval_request_id: r.request_id.clone(),
            approval_request_hash: approval.request_hash.clone(),
            previous: r.previous.clone(),
            target_format: r.target.format.clone(),
            logical_path: r.target.path.clone(),
            before: r.target.before.clone(),
            after: r.target.after.clone(),
        }),
        events: EventBatch {
            expected_events: log.lines().count() as u64 + 1,
            expected_bytes: log.len() as u64,
            history_sha256: ziyuan_storage::content_sha256(log.as_bytes()),
            encoded_events: vec![approval_event(approval)],
        },
        targets: vec![TargetState {
            path: r.target.path.clone(),
            before: FileState::Present(r.target.before.clone().unwrap()),
            after: FileState::Present(r.target.after.clone()),
        }],
    };
    drop(ws);
    place_record(&temp, &record);
    let before = evidence_at(&temp, &r.target.path);
    let (code, _, stderr) = run(
        temp.path(),
        &["text", "recovery", "finish", &operation, "--yes"],
    );
    assert_ne!(code, 0);
    assert!(stderr.contains("补记前复核未通过"), "{stderr}");
    assert!(stderr.contains("前一来源"), "{stderr}");
    assert_eq!(evidence_at(&temp, &r.target.path), before, "复核失败不改盘");
}

fn evidence_at(temp: &Temp, logical: &str) -> Vec<Option<Vec<u8>>> {
    [
        ".ziyuan/recovery.json",
        ".ziyuan/write.generation",
        ".ziyuan/court.log",
        logical,
    ]
    .iter()
    .map(|path| std::fs::read(temp.path().join(path)).ok())
    .collect()
}
