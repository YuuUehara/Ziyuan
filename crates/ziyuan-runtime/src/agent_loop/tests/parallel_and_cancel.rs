use super::*;

#[test]
fn parallel_readonly_tools_run_concurrently_and_preserve_order() {
    use std::sync::{Arc, Barrier, Mutex};

    struct BarrierRead(Arc<Barrier>);
    impl Tool for BarrierRead {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "par_read".into(),
                description: "parallel read".into(),
                input_schema_json:
                    r#"{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}"#
                        .into(),
            }
        }
        fn is_read_only(&self) -> bool {
            true
        }
        fn execute(&self, args_json: &str) -> Result<String, BoxError> {
            let v: Value = serde_json::from_str(args_json)?;
            let id = v["id"].as_str().unwrap_or_default().to_owned();
            // 只有三个调用真正并发进入时屏障才会放行；若串行执行会直接死锁。
            self.0.wait();
            Ok(format!("val:{id}"))
        }
    }

    struct ThreeCalls {
        seen_outputs: Arc<Mutex<Vec<(String, String)>>>,
    }
    impl ModelProvider for ThreeCalls {
        fn next_turn(
            &self,
            messages: &[Message],
            _tools: &[ToolSpec],
            _hooks: &dyn ExecutionHooks,
        ) -> Result<ModelTurn, BoxError> {
            let outs: Vec<(String, String)> = messages
                .iter()
                .filter_map(|m| match m {
                    Message::ToolOutput { call_id, output } => {
                        Some((call_id.clone(), guard::unfence(output, "n").to_owned()))
                    }
                    _ => None,
                })
                .collect();
            if !outs.is_empty() {
                *self.seen_outputs.lock().unwrap() = outs;
                return Ok(ModelTurn::Final("done".into()));
            }
            Ok(ModelTurn::Calls {
                calls: vec![
                    ToolRequest {
                        id: "c1".into(),
                        name: "par_read".into(),
                        args_json: r#"{"id":"first"}"#.into(),
                    },
                    ToolRequest {
                        id: "c2".into(),
                        name: "par_read".into(),
                        args_json: r#"{"id":"second"}"#.into(),
                    },
                    ToolRequest {
                        id: "c3".into(),
                        name: "par_read".into(),
                        args_json: r#"{"id":"third"}"#.into(),
                    },
                ],
                text: String::new(),
                reasoning: String::new(),
            })
        }
    }

    struct OrderHooks(Mutex<Vec<String>>);
    impl ExecutionHooks for OrderHooks {
        fn tool_invoked(&self, tool: &str, args_json: &str, ok: bool) {
            self.0
                .lock()
                .unwrap()
                .push(format!("{tool}:{args_json}:{ok}"));
        }
    }

    let barrier = Arc::new(Barrier::new(3));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(BarrierRead(barrier))];
    let hooks = OrderHooks(Mutex::new(Vec::new()));
    let out = run(
        &ThreeCalls {
            seen_outputs: seen.clone(),
        },
        &tools,
        vec![Message::User("go".into())],
        3,
        "n",
        &hooks,
    )
    .unwrap();
    assert_eq!(out, "done");
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            ("c1".into(), "val:first".into()),
            ("c2".into(), "val:second".into()),
            ("c3".into(), "val:third".into()),
        ]
    );
    assert_eq!(
        *hooks.0.lock().unwrap(),
        vec![
            r#"par_read:{"id":"first"}:true"#.to_string(),
            r#"par_read:{"id":"second"}:true"#.to_string(),
            r#"par_read:{"id":"third"}:true"#.to_string(),
        ]
    );
}

#[test]
fn mixed_write_and_read_tools_keep_writes_sequential() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier, Mutex};

    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let active = Arc::new(AtomicUsize::new(0));
    let tail_barrier = Arc::new(Barrier::new(2));

    struct ReadTool {
        log: Arc<Mutex<Vec<String>>>,
        active: Arc<AtomicUsize>,
        barrier: Arc<Barrier>,
    }
    impl Tool for ReadTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "ro".into(),
                description: "ro".into(),
                input_schema_json:
                    r#"{"type":"object","properties":{"tag":{"type":"string"}},"required":["tag"]}"#
                        .into(),
            }
        }
        fn is_read_only(&self) -> bool {
            true
        }
        fn execute(&self, args_json: &str) -> Result<String, BoxError> {
            let v: Value = serde_json::from_str(args_json)?;
            let tag = v["tag"].as_str().unwrap_or_default().to_owned();
            self.active.fetch_add(1, Ordering::SeqCst);
            if tag.starts_with("after") {
                self.barrier.wait();
            }
            self.log.lock().unwrap().push(tag.clone());
            self.active.fetch_sub(1, Ordering::SeqCst);
            Ok(tag)
        }
    }

    struct WriteTool {
        log: Arc<Mutex<Vec<String>>>,
        active: Arc<AtomicUsize>,
    }
    impl Tool for WriteTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "wr".into(),
                description: "wr".into(),
                input_schema_json: r#"{"type":"object"}"#.into(),
            }
        }
        fn execute(&self, _args_json: &str) -> Result<String, BoxError> {
            // 写工具执行期间不得有任何其他工具并发在途。
            assert_eq!(self.active.fetch_add(1, Ordering::SeqCst), 0);
            self.log.lock().unwrap().push("write".into());
            assert_eq!(self.active.fetch_sub(1, Ordering::SeqCst), 1);
            Ok("written".into())
        }
    }

    struct MixedModel;
    impl ModelProvider for MixedModel {
        fn next_turn(
            &self,
            messages: &[Message],
            _tools: &[ToolSpec],
            _hooks: &dyn ExecutionHooks,
        ) -> Result<ModelTurn, BoxError> {
            if messages
                .iter()
                .any(|m| matches!(m, Message::ToolOutput { .. }))
            {
                return Ok(ModelTurn::Final("ok".into()));
            }
            Ok(ModelTurn::Calls {
                calls: vec![
                    ToolRequest {
                        id: "1".into(),
                        name: "ro".into(),
                        args_json: r#"{"tag":"before"}"#.into(),
                    },
                    ToolRequest {
                        id: "2".into(),
                        name: "wr".into(),
                        args_json: "{}".into(),
                    },
                    ToolRequest {
                        id: "3".into(),
                        name: "ro".into(),
                        args_json: r#"{"tag":"after1"}"#.into(),
                    },
                    ToolRequest {
                        id: "4".into(),
                        name: "ro".into(),
                        args_json: r#"{"tag":"after2"}"#.into(),
                    },
                ],
                text: String::new(),
                reasoning: String::new(),
            })
        }
    }

    let tools: Vec<Box<dyn Tool>> = vec![
        Box::new(ReadTool {
            log: log.clone(),
            active: active.clone(),
            barrier: tail_barrier,
        }),
        Box::new(WriteTool {
            log: log.clone(),
            active,
        }),
    ];
    assert_eq!(
        run(
            &MixedModel,
            &tools,
            vec![Message::User("x".into())],
            3,
            "n",
            &()
        )
        .unwrap(),
        "ok"
    );
    let events = log.lock().unwrap().clone();
    assert_eq!(events[0], "before");
    assert_eq!(events[1], "write");
    let mut tail = events[2..].to_vec();
    tail.sort();
    assert_eq!(tail, vec!["after1", "after2"]);
}

#[test]
fn tool_execute_with_cancel_receives_hooks_cancel_flag() {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    struct FlagHooks(Arc<AtomicBool>);
    impl ExecutionHooks for FlagHooks {
        fn is_cancelled(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
        fn cancel_flag(&self) -> Option<Arc<AtomicBool>> {
            Some(Arc::clone(&self.0))
        }
    }

    struct CancellableTool(Arc<AtomicBool>);
    impl Tool for CancellableTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "slow_test".into(),
                description: "slow".into(),
                input_schema_json: r#"{"type":"object"}"#.into(),
            }
        }
        fn execute(&self, _args_json: &str) -> Result<String, BoxError> {
            panic!("应优先走 execute_with_cancel");
        }
        fn execute_with_cancel(
            &self,
            _args_json: &str,
            cancel: Option<&AtomicBool>,
        ) -> Result<String, BoxError> {
            let flag = cancel.expect("应收到 ExecutionHooks 传入的 cancel_flag");
            let start = Instant::now();
            while !flag.load(Ordering::SeqCst) {
                if start.elapsed() > Duration::from_secs(2) {
                    return Err("超时未取消".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            self.0.store(true, Ordering::SeqCst);
            Err("已取消".into())
        }
    }

    let flag = Arc::new(AtomicBool::new(false));
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let trigger = Arc::clone(&flag);
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        trigger.store(true, Ordering::SeqCst);
    });
    let model = Script::new(vec![
        ModelTurn::Calls {
            calls: vec![ToolRequest {
                id: "c1".into(),
                name: "slow_test".into(),
                args_json: "{}".into(),
            }],
            text: String::new(),
            reasoning: String::new(),
        },
        ModelTurn::Final("不应到达".into()),
    ]);
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(CancellableTool(Arc::clone(&saw_cancel)))];
    let hooks = FlagHooks(flag);
    let result = run(
        &model,
        &tools,
        vec![Message::User("run".into())],
        3,
        "n",
        &hooks,
    );
    handle.join().unwrap();
    assert!(matches!(result, Err(LoopError::Cancelled)), "{result:?}");
    assert!(saw_cancel.load(Ordering::SeqCst));
}
