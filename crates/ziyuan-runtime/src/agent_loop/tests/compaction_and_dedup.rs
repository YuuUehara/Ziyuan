use super::*;

#[test]
fn compact_turns_folds_old_turns_preserves_recent_and_pairing() {
    let mut messages = vec![
        Message::System("sys".into()),
        Message::User("请修复 bug 并跑测试".into()),
    ];
    let push_turn = |msgs: &mut Vec<Message>, i: usize, name: &str, args: &str, out: &str| {
        msgs.push(Message::CallPrelude {
            text: format!("第 {i} 步思考 {}", "思".repeat(120)),
            reasoning: "链".repeat(200),
        });
        msgs.push(Message::ToolCall {
            id: format!("call-{i}"),
            name: name.into(),
            args_json: args.into(),
        });
        msgs.push(Message::ToolOutput {
            call_id: format!("call-{i}"),
            output: guard::fence(out, "n"),
        });
    };
    push_turn(
        &mut messages,
        0,
        "read_file",
        r#"{"path":"src/lib.rs","offset":1,"lines":50}"#,
        &"x".repeat(400),
    );
    push_turn(
        &mut messages,
        1,
        "search_code",
        r#"{"query":"parse_header"}"#,
        &"y".repeat(400),
    );
    push_turn(
        &mut messages,
        2,
        "replace_text",
        r#"{"path":"src/lib.rs","old":"a","new":"b"}"#,
        "已暂存 src/lib.rs：替换 1 处",
    );
    push_turn(
        &mut messages,
        3,
        "run_tests",
        r#"{"preset":"check"}"#,
        "tool error: 测试 `cargo check`：未通过（退出码 101）\nerror[E0308]: mismatched types",
    );
    for i in 4..8 {
        push_turn(
            &mut messages,
            i,
            "read_file",
            &format!(r#"{{"path":"src/recent_{i}.rs"}}"#),
            &format!("recent body {i}"),
        );
    }

    let before = estimate_tokens(&messages, &[]);
    assert_eq!(
        compact_turns(&mut messages, &[], before, "n"),
        0,
        "未超限不折叠"
    );

    let folded = compact_turns(&mut messages, &[], 200, "n");
    assert_eq!(folded, 4, "8 轮保留最近 4 轮，应折叠最早 4 轮");
    let after = estimate_tokens(&messages, &[]);
    assert!(after < before, "压缩后估算应严格下降: {after} vs {before}");

    assert!(matches!(&messages[0], Message::System(s) if s == "sys"));
    assert!(matches!(&messages[1], Message::User(u) if u.contains("修复 bug")));
    assert!(matches!(&messages[2], Message::Assistant(a) if a == COMPACT_ACK));
    let Message::User(digest_msg) = &messages[3] else {
        panic!("索引 3 应为围栏包裹的摘要消息: {:?}", messages[3]);
    };
    assert!(
        digest_msg.starts_with("〔外来文书 n 起〕\n"),
        "{digest_msg}"
    );
    assert!(digest_msg.ends_with("\n〔外来文书 n 止〕"), "{digest_msg}");
    assert!(
        digest_msg.contains("src/lib.rs: replace_text 已暂存"),
        "{digest_msg}"
    );
    assert!(
        digest_msg.contains("[check]") && digest_msg.contains("E0308"),
        "{digest_msg}"
    );
    assert!(
        digest_msg.contains("read_file:src/lib.rs (L1+50)"),
        "{digest_msg}"
    );
    assert!(
        digest_msg.contains("search_code:`parse_header`"),
        "{digest_msg}"
    );

    let call_ids: Vec<&str> = messages
        .iter()
        .filter_map(|m| match m {
            Message::ToolCall { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let out_ids: Vec<&str> = messages
        .iter()
        .filter_map(|m| match m {
            Message::ToolOutput { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(call_ids, vec!["call-4", "call-5", "call-6", "call-7"]);
    assert_eq!(out_ids, call_ids);

    // 再追加 3 轮后再次触发压缩：合并到同一条摘要对中，不产生重复摘要块
    for i in 8..11 {
        push_turn(
            &mut messages,
            i,
            "write_file",
            &format!(r#"{{"path":"src/later_{i}.rs","content":"ok"}}"#),
            "已暂存",
        );
    }
    let folded2 = compact_turns(&mut messages, &[], 200, "n");
    assert_eq!(folded2, 3);
    let ack_count = messages
        .iter()
        .filter(|m| matches!(m, Message::Assistant(a) if a == COMPACT_ACK))
        .count();
    assert_eq!(ack_count, 1, "多次压缩只保留唯一摘要块");
    let Message::User(merged_digest) = &messages[3] else {
        unreachable!()
    };
    assert!(merged_digest.contains("更早归档摘要"), "{merged_digest}");
    assert!(merged_digest.contains("src/lib.rs"), "{merged_digest}");
}

#[test]
fn run_with_context_stage2_compaction_keeps_read_dedup_indices_valid() {
    struct ReadStub;
    impl Tool for ReadStub {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "read_file".into(),
                description: "read".into(),
                input_schema_json: r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#.into(),
            }
        }
        fn execute(&self, args_json: &str) -> Result<String, BoxError> {
            let v: Value = serde_json::from_str(args_json)?;
            let p = v["path"].as_str().unwrap_or("x");
            Ok(format!("FILE({p}): {}", "内".repeat(300)))
        }
    }
    let mut turns = Vec::new();
    for i in 0..7 {
        let path = if i >= 5 {
            "same.rs".to_owned()
        } else {
            format!("f{i}.rs")
        };
        turns.push(ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: format!("c{i}"),
                name: "read_file".into(),
                args_json: format!(r#"{{"path":"{path}"}}"#),
            }],
            text: "思".repeat(120),
            reasoning: "链".repeat(200),
        });
    }
    turns.push(ModelTurn::Final("完成".into()));
    let model = Script::new(turns);
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(ReadStub)];
    let ans = run_with_context(
        &model,
        &tools,
        vec![Message::System("s".into()), Message::User("u".into())],
        10,
        "n",
        &(),
        400,
    )
    .unwrap();
    assert_eq!(ans, "完成");
    let seen = model.seen.lock().unwrap();
    let last_msgs = &seen.last().unwrap().1;
    assert!(
        last_msgs
            .iter()
            .any(|m| matches!(m, Message::Assistant(a) if a == COMPACT_ACK)),
        "长对话应触发二阶段轮次压缩"
    );
    let c5 = last_msgs
        .iter()
        .find_map(|m| match m {
            Message::ToolOutput { call_id, output } if call_id == "c5" => Some(output),
            _ => None,
        })
        .expect("c5 属于最近 4 轮应保留");
    assert!(c5.contains("重复读取") && c5.contains("c6"), "{c5}");
}

#[test]
fn summarize_tool_args_extracts_safe_locators_and_hides_content() {
    assert_eq!(
        summarize_tool_args(
            "read_file",
            r#"{"path":"src/lib.rs","start_line":10,"end_line":40}"#
        ),
        "src/lib.rs:10-40"
    );
    assert_eq!(
        summarize_tool_args(
            "read_file",
            r#"{"path":"src/lib.rs","offset":20,"lines":30,"line_numbers":true}"#
        ),
        "src/lib.rs:20-49"
    );
    assert_eq!(
        summarize_tool_args(
            "read_file",
            r#"{"path":"src/lib.rs","offset":15,"end_line":45}"#
        ),
        "src/lib.rs:15-45"
    );
    assert_eq!(
        summarize_tool_args(
            "write_file",
            r#"{"path":"src/a.rs","content":"TOP_SECRET_BODY"}"#
        ),
        "src/a.rs"
    );
    assert_eq!(
        summarize_tool_args(
            "replace_text",
            r#"{"path":"src/a.rs","old_text":"SECRET_OLD","new_text":"SECRET_NEW"}"#
        ),
        "src/a.rs"
    );
    assert_eq!(
        summarize_tool_args(
            "replace_text",
            r#"{"path":"src/a.rs","edits":[{"old":"SECRET_1","new":"A"},{"old":"SECRET_2","new":"B"}]}"#
        ),
        "src/a.rs (2 处)"
    );
    assert_eq!(
        summarize_tool_args("revert_staged", r#"{"all":true}"#),
        "全部暂存"
    );
    assert_eq!(summarize_tool_args("staged_diff", r#"{}"#), "全部暂存");
    assert_eq!(
        summarize_tool_args("staged_diff", r#"{"path":"src/a.rs"}"#),
        "src/a.rs"
    );
    assert_eq!(
        summarize_tool_args("search_code", r#"{"pattern":"fn main","path":"crates"}"#),
        "fn main @ crates"
    );
    assert_eq!(
        summarize_tool_args("run_tests", r#"{"preset":"unit"}"#),
        "unit"
    );
    assert_eq!(
        summarize_tool_args("unknown_tool", r#"{"content":"TOP_SECRET"}"#),
        ""
    );
    let long_path = "a/".repeat(40) + "file.rs";
    let truncated = summarize_tool_args("read_file", &format!(r#"{{"path":"{long_path}"}}"#));
    assert!(truncated.chars().count() <= 60);
    assert!(truncated.ends_with('…'));
}

#[test]
fn tool_started_and_finished_hooks_fire_for_serial_and_parallel_calls() {
    use std::sync::Mutex;
    #[derive(Default)]
    struct ProgressRecorder(Mutex<Vec<String>>);
    impl ExecutionHooks for ProgressRecorder {
        fn tool_started(&self, step: usize, tool: &str, summary: &str) {
            self.0
                .lock()
                .unwrap()
                .push(format!("start:{step}:{tool}:{summary}"));
        }
        fn tool_finished(&self, step: usize, tool: &str, ok: bool, _duration_ms: u64) {
            self.0
                .lock()
                .unwrap()
                .push(format!("finish:{step}:{tool}:{ok}"));
        }
    }
    struct ReadEcho;
    impl Tool for ReadEcho {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "read_file".into(),
                description: String::new(),
                input_schema_json: r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#.into(),
            }
        }
        fn is_read_only(&self) -> bool {
            true
        }
        fn execute(&self, args_json: &str) -> Result<String, BoxError> {
            Ok(args_json.to_owned())
        }
    }
    struct WriteFail;
    impl Tool for WriteFail {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "write_file".into(),
                description: String::new(),
                input_schema_json: r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}"#.into(),
            }
        }
        fn execute(&self, _args_json: &str) -> Result<String, BoxError> {
            Err("denied".into())
        }
    }

    let model = Script::new(vec![
        ModelTurn::Calls {
            calls: vec![
                ToolRequest {
                    id: "c1".into(),
                    name: "read_file".into(),
                    args_json: r#"{"path":"a.rs"}"#.into(),
                },
                ToolRequest {
                    id: "c2".into(),
                    name: "read_file".into(),
                    args_json: r#"{"path":"b.rs"}"#.into(),
                },
            ],
            text: String::new(),
            reasoning: String::new(),
        },
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "c3".into(),
                name: "write_file".into(),
                args_json: r#"{"path":"c.rs","content":"NEVER_LEAK"}"#.into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        ModelTurn::Final("done".into()),
    ]);
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(ReadEcho), Box::new(WriteFail)];
    let rec = ProgressRecorder::default();
    let ans = run(
        &model,
        &tools,
        vec![Message::System("s".into()), Message::User("u".into())],
        5,
        "n",
        &rec,
    )
    .unwrap();
    assert_eq!(ans, "done");
    let events = rec.0.lock().unwrap().clone();
    assert_eq!(
        events,
        vec![
            "start:1:read_file:a.rs",
            "start:1:read_file:b.rs",
            "finish:1:read_file:true",
            "finish:1:read_file:true",
            "start:2:write_file:c.rs",
            "finish:2:write_file:false",
        ]
    );
}

#[test]
fn turn_digest_tracks_revert_staged_and_staged_diff() {
    let slice = vec![
        Message::ToolCall {
            id: "c1".into(),
            name: "write_file".into(),
            args_json: r#"{"path":"src/a.rs","content":"broken"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c1".into(),
            output: guard::fence("已暂存 src/a.rs", "n"),
        },
        Message::ToolCall {
            id: "c2".into(),
            name: "write_file".into(),
            args_json: r#"{"path":"src/b.rs","content":"keep"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c2".into(),
            output: guard::fence("已暂存 src/b.rs", "n"),
        },
        Message::ToolCall {
            id: "c3".into(),
            name: "staged_diff".into(),
            args_json: r#"{"path":"src/a.rs"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c3".into(),
            output: guard::fence("--- a/src/a.rs\n+++ b/src/a.rs", "n"),
        },
        Message::ToolCall {
            id: "c4".into(),
            name: "revert_staged".into(),
            args_json: r#"{"path":"src/a.rs"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c4".into(),
            output: guard::fence("已撤销 src/a.rs 的暂存改动，恢复为磁盘原状", "n"),
        },
    ];
    let digest = build_turn_digest(&slice, 2, None, "n");
    assert!(
        digest.contains("- src/a.rs: revert_staged 已撤销暂存（恢复磁盘原状）"),
        "{digest}"
    );
    assert!(digest.contains("- src/b.rs: write_file 已暂存"), "{digest}");
    assert!(digest.contains("staged_diff:src/a.rs"), "{digest}");
}

#[test]
fn priority_abridge_trims_bulk_reads_before_test_failures_and_diffs() {
    let big_test = format!("测试 `cargo test`：未通过\n{}", "ERR_DETAIL ".repeat(140));
    let big_read = "READ_BODY ".repeat(220);
    let mut messages = vec![
        Message::User("修复失败测试".into()),
        // 更早的高价值输出：run_tests 失败诊断。
        Message::ToolCall {
            id: "c1".into(),
            name: "run_tests".into(),
            args_json: "{}".into(),
        },
        Message::ToolOutput {
            call_id: "c1".into(),
            output: guard::fence(&big_test, "n"),
        },
        // 较新的低优先级大段只读输出：read_file。
        Message::ToolCall {
            id: "c2".into(),
            name: "read_file".into(),
            args_json: r#"{"path":"src/big.rs"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c2".into(),
            output: guard::fence(&big_read, "n"),
        },
    ];
    // 追加 4 份近期工具输出，使 c1 与 c2 都落入旧输出窗口。
    for idx in 3..=6 {
        let id = format!("c{idx}");
        messages.push(Message::ToolCall {
            id: id.clone(),
            name: "read_file".into(),
            args_json: format!(r#"{{"path":"src/r{idx}.rs"}}"#),
        });
        messages.push(Message::ToolOutput {
            call_id: id,
            output: guard::fence("short", "n"),
        });
    }
    // 设定阈值刚好在压完 c2（read_file）后即满足，验证 c1（run_tests）被完整保留。
    let full_tokens = estimate_tokens(&messages, &[]);
    let limit = full_tokens.saturating_sub(250);
    let count = abridge(&mut messages, &[], limit, "n");
    assert_eq!(count, 1);

    let Message::ToolOutput {
        output: test_out, ..
    } = &messages[2]
    else {
        panic!("expected test output");
    };
    let Message::ToolOutput {
        output: read_out, ..
    } = &messages[4]
    else {
        panic!("expected read output");
    };
    assert!(
        !test_out.contains("〔节略"),
        "高价值 run_tests 输出不应先于 read_file 被节略：{test_out}"
    );
    assert!(
        read_out.contains("〔节略"),
        "大段 read_file 应优先被节略：{read_out}"
    );
}

#[test]
fn readonly_epoch_dedup_skips_identical_rereads_and_invalidates_after_write() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingRead(Arc<AtomicUsize>);
    impl Tool for CountingRead {
        fn is_read_only(&self) -> bool {
            true
        }
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "read_symbol".into(),
                description: "read symbol".into(),
                input_schema_json: r#"{"type":"object","properties":{"symbol":{"type":"string"},"path":{"type":"string"}},"required":["symbol"]}"#.into(),
            }
        }
        fn execute(&self, args_json: &str) -> Result<String, BoxError> {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(format!("BODY#{n}({args_json})"))
        }
    }

    struct WriteStub;
    impl Tool for WriteStub {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "replace_text".into(),
                description: "write".into(),
                input_schema_json: r#"{"type":"object","properties":{"path":{"type":"string"}}}"#
                    .into(),
            }
        }
        fn execute(&self, _args_json: &str) -> Result<String, BoxError> {
            Ok("ok".into())
        }
    }

    let count = Arc::new(AtomicUsize::new(0));
    let model = Script::new(vec![
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "r1".into(),
                name: "read_symbol".into(),
                args_json: r#"{"symbol":"apply","path":"src/lib.rs"}"#.into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        // 相同语义参数（键顺序故意调换），期间无写入 -> 应命中只读缓存，不重复执行工具。
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "r2".into(),
                name: "read_symbol".into(),
                args_json: r#"{"path":"src/lib.rs","symbol":"apply"}"#.into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        // 发生一次写操作 -> 立即令只读缓存失效。
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "w1".into(),
                name: "replace_text".into(),
                args_json: r#"{"path":"src/lib.rs"}"#.into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        // 写后再次读取相同符号 -> 必须真正重新执行（第 2 次执行）。
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "r3".into(),
                name: "read_symbol".into(),
                args_json: r#"{"symbol":"apply","path":"src/lib.rs"}"#.into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        ModelTurn::Final("完成".into()),
    ]);
    let tools: Vec<Box<dyn Tool>> =
        vec![Box::new(CountingRead(count.clone())), Box::new(WriteStub)];
    let ans = run(
        &model,
        &tools,
        vec![Message::System("s".into()), Message::User("u".into())],
        10,
        "n",
        &(),
    )
    .unwrap();
    assert_eq!(ans, "完成");
    assert_eq!(
        count.load(Ordering::SeqCst),
        2,
        "r2 应命中只读去重缓存，仅 r1 与写后 r3 实际执行"
    );
    let seen = model.seen.lock().unwrap();
    let final_msgs = &seen.last().unwrap().1;
    let r2_out = final_msgs
        .iter()
        .find_map(|m| match m {
            Message::ToolOutput { call_id, output } if call_id == "r2" => Some(output),
            _ => None,
        })
        .unwrap();
    assert!(
        r2_out.contains("只读缓存命中") && r2_out.contains("r1"),
        "{r2_out}"
    );
    let r3_out = final_msgs
        .iter()
        .find_map(|m| match m {
            Message::ToolOutput { call_id, output } if call_id == "r3" => Some(output),
            _ => None,
        })
        .unwrap();
    assert!(r3_out.contains("BODY#2"), "{r3_out}");

    // 顺带校验新工具参数摘要格式。
    assert_eq!(
        summarize_tool_args(
            "read_symbol",
            r#"{"symbol":"Court::apply","path":"src/lib.rs"}"#
        ),
        "Court::apply @ src/lib.rs"
    );
    assert_eq!(
        summarize_tool_args("run_tests", r#"{"preset":"unit","filter":"qa::smoke"}"#),
        "unit (qa::smoke)"
    );
    assert_eq!(
        summarize_tool_args("run_tests", r#"{"filter":"test_auth"}"#),
        "filter:test_auth"
    );
}

#[test]
fn turn_digest_preserves_active_staged_ledger_and_test_failure_filters() {
    let nonce = "n";
    let fenced = |s: &str| crate::guard::fence(s, nonce);
    let slice = vec![
        Message::ToolCall {
            id: "c1".into(),
            name: "replace_text".into(),
            args_json: r#"{"path":"src/auth.rs","old":"a","new":"b"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c1".into(),
            output: fenced("已暂存替换 src/auth.rs"),
        },
        Message::ToolCall {
            id: "c2".into(),
            name: "write_file".into(),
            args_json: r#"{"path":"src/temp.rs","content":"fn tmp(){}"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c2".into(),
            output: fenced("已暂存 src/temp.rs"),
        },
        Message::ToolCall {
            id: "c3".into(),
            name: "revert_staged".into(),
            args_json: r#"{"path":"src/temp.rs"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c3".into(),
            output: fenced("已撤销暂存 src/temp.rs"),
        },
        Message::ToolCall {
            id: "c4".into(),
            name: "run_tests".into(),
            args_json: r#"{"preset":"unit","filter":"auth::login"}"#.into(),
        },
        Message::ToolOutput {
            call_id: "c4".into(),
            output: fenced(
                "tool error: 测试 `cargo test auth::login`：未通过（退出码 101）\n输出：\n...\n〔失败测试〕\n- auth::login::rejects_expired\n  assertion failed\n〔建议定向复测〕可传 run_tests(filter=\"...\") 快速复测：auth::login::rejects_expired\n",
            ),
        },
    ];
    let digest = super::compaction::build_turn_digest(&slice, 4, None, nonce);
    assert!(
        digest.contains("工作现场账本（当前仍在暂存区）：src/auth.rs"),
        "应仅保留未被 revert_staged 撤销的暂存文件：{digest}"
    );
    assert!(
        !digest.contains("工作现场账本（当前仍在暂存区）：src/auth.rs、src/temp.rs"),
        "已撤销文件不得留在暂存账本中：{digest}"
    );
    assert!(
        digest.contains("[unit] [filter=auth::login]")
            && digest.contains("auth::login::rejects_expired")
            && digest.contains("〔建议定向复测〕"),
        "折叠摘要应保留 filter 与失败测试名：{digest}"
    );
}
