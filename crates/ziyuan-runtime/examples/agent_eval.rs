//! Offline deterministic multi-turn coding-agent regression evaluation (`agent_eval`).
//!
//! Exercises the real `agent_loop::run` + `sealed_tools` + `compact_turns` pipeline with a
//! scripted mock `ModelProvider` (zero network, zero API key) across:
//! 1. `rank_code` -> `read_symbol` single-round symbol navigation (vs 2-round find+read);
//! 2. Same-epoch read-only dedup saving redundant `read_symbol` I/O;
//! 3. `replace_text` staging invalidating the read-only dedup cache so re-reads see staged text;
//! 4. `staged_diff(stat_only=true)` self-review of staged edits;
//! 5. `compact_turns` folding long history while preserving the active staged-files ledger &
//!    failing test filters.
//!
//! Run with `cargo run -p ziyuan-runtime --example agent_eval --locked`.

use std::{
    collections::{BTreeSet, VecDeque},
    fs, io,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use ziyuan_core::{Capability, Seal};
use ziyuan_runtime::{
    BoxError, ExecutionHooks,
    agent_loop::{
        self, Message, ModelProvider, ModelTurn, ToolRequest, ToolSpec, compact_turns, run,
    },
    guard,
    tools::sealed_tools,
};

struct TempWorkspace(PathBuf);

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0)
            && err.kind() != io::ErrorKind::NotFound
        {
            eprintln!("agent_eval cleanup failed: {err}");
        }
    }
}

struct ScriptedModel {
    turns: Mutex<VecDeque<ModelTurn>>,
    observed_messages: Mutex<Vec<Vec<Message>>>,
}

impl ScriptedModel {
    fn new(turns: Vec<ModelTurn>) -> Self {
        Self {
            turns: Mutex::new(turns.into()),
            observed_messages: Mutex::new(Vec::new()),
        }
    }
}

impl ModelProvider for ScriptedModel {
    fn next_turn(
        &self,
        messages: &[Message],
        _tools: &[ToolSpec],
        _hooks: &dyn ExecutionHooks,
    ) -> Result<ModelTurn, BoxError> {
        self.observed_messages
            .lock()
            .unwrap()
            .push(messages.to_vec());
        self.turns
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| "scripted model ran out of turns".into())
    }
}

fn call(id: &str, name: &str, args: serde_json::Value) -> ToolRequest {
    ToolRequest {
        id: id.into(),
        name: name.into(),
        args_json: args.to_string(),
    }
}

fn calls_turn(calls: Vec<ToolRequest>) -> ModelTurn {
    ModelTurn::Calls {
        calls,
        text: String::new(),
        reasoning: String::new(),
    }
}

fn main() -> Result<(), BoxError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root =
        std::env::temp_dir().join(format!("ziyuan-agent-eval-{}-{stamp}", std::process::id()));
    let _guard = TempWorkspace(root.clone());
    fs::create_dir_all(root.join("src"))?;
    fs::write(
        root.join("src/pricing.rs"),
        "/// Compute discounted total in cents.\npub fn discounted_total(price: u64, pct: u64) -> u64 {\n    // BUG: subtracts pct instead of percentage\n    price.saturating_sub(pct)\n}\n",
    )?;
    fs::write(
        root.join("src/lib.rs"),
        "pub mod pricing;\n\npub fn checkout(price: u64) -> u64 {\n    pricing::discounted_total(price, 10)\n}\n",
    )?;
    fs::write(
        root.join("README.md"),
        "# Pricing Demo\n\nMentions discounted_total in prose.\n",
    )?;

    let seal = Seal {
        capabilities: BTreeSet::from([
            Capability::ReadFile,
            Capability::SearchCode,
            Capability::WriteFile,
        ]),
        scope: vec![".".into()],
        mcp: Default::default(),
    };
    let sealed = sealed_tools(&root, &seal, None)?;

    let model = ScriptedModel::new(vec![
        // Turn 1: hybrid rank_code locates src/pricing.rs ahead of README.md
        calls_turn(vec![call(
            "t1",
            "rank_code",
            json!({ "query": "discounted_total" }),
        )]),
        // Turn 2: read_symbol fetches function body directly in 1 step
        calls_turn(vec![call(
            "t2",
            "read_symbol",
            json!({ "symbol": "discounted_total", "path": "src/pricing.rs" }),
        )]),
        // Turn 3: redundant identical read_symbol in same epoch -> dedup cache hit!
        calls_turn(vec![call(
            "t3",
            "read_symbol",
            json!({ "path": "src/pricing.rs", "symbol": "discounted_total" }),
        )]),
        // Turn 4: replace_text stages fix (invalidates read-only dedup cache)
        calls_turn(vec![call(
            "t4",
            "replace_text",
            json!({
                "path": "src/pricing.rs",
                "old": "    // BUG: subtracts pct instead of percentage\n    price.saturating_sub(pct)",
                "new": "    price.saturating_sub(price.saturating_mul(pct) / 100)"
            }),
        )]),
        // Turn 5: re-read symbol after write + stat_only staged_diff self-review
        calls_turn(vec![
            call(
                "t5",
                "read_symbol",
                json!({ "symbol": "discounted_total", "path": "src/pricing.rs" }),
            ),
            call("t6", "staged_diff", json!({ "stat_only": true })),
        ]),
        // Turn 6: final answer
        ModelTurn::Final("已修复 src/pricing.rs:2-5 的折扣计算并完成暂存自审。".into()),
    ]);

    let nonce = "eval-nonce";
    let answer = run(
        &model,
        &sealed.tools,
        vec![
            Message::System("工部编程测试".into()),
            Message::User("修复 discounted_total 的百分比折扣计算".into()),
        ],
        10,
        nonce,
        &(),
    )?;

    let observed = model.observed_messages.lock().unwrap();
    let final_history = observed.last().expect("at least one turn");
    let output_of = |id: &str| -> String {
        final_history
            .iter()
            .find_map(|m| match m {
                Message::ToolOutput { call_id, output } if call_id == id => {
                    Some(guard::unfence(output, nonce).to_owned())
                }
                _ => None,
            })
            .unwrap_or_default()
    };

    let t1_rank_hit_pricing_first = output_of("t1")
        .lines()
        .find(|l| l.contains(".rs") || l.contains(".md"))
        .is_some_and(|l| l.contains("src/pricing.rs"));
    let t2_read_symbol_body = output_of("t2").contains("pub fn discounted_total");
    let t3_dedup_hit = output_of("t3").contains("只读缓存命中") && output_of("t3").contains("t2");
    let t5_reread_sees_staged = output_of("t5").contains("price.saturating_mul(pct) / 100")
        && !output_of("t5").contains("只读缓存命中");
    let t6_stat_only = output_of("t6").contains("src/pricing.rs");
    let staged_changes = sealed.changes();
    let disk_untouched = fs::read_to_string(root.join("src/pricing.rs"))?.contains("BUG:");

    // Also verify compact_turns preserves the active staged-files ledger & failing test filter.
    let mut long_msgs = vec![Message::System("s".into()), Message::User("task".into())];
    for step in 0..8 {
        let cid = format!("k{step}");
        if step == 0 {
            long_msgs.push(Message::ToolCall {
                id: cid.clone(),
                name: "replace_text".into(),
                args_json: json!({ "path": "src/pricing.rs", "old": "a", "new": "b" }).to_string(),
            });
            long_msgs.push(Message::ToolOutput {
                call_id: cid,
                output: guard::fence(
                    &format!("已暂存替换 src/pricing.rs\n{}", "x".repeat(400)),
                    nonce,
                ),
            });
        } else if step == 1 {
            long_msgs.push(Message::ToolCall {
                id: cid.clone(),
                name: "run_tests".into(),
                args_json: json!({ "filter": "pricing::discount" }).to_string(),
            });
            long_msgs.push(Message::ToolOutput {
                call_id: cid,
                output: guard::fence(
                    &format!(
                        "tool error: 测试 `cargo test pricing::discount`：未通过\n{}\n〔失败测试〕\n- pricing::discount_rounds\n〔建议定向复测〕可传 run_tests(filter=\"...\") 快速复测：pricing::discount_rounds\n",
                        "log ".repeat(120)
                    ),
                    nonce,
                ),
            });
        } else {
            long_msgs.push(Message::ToolCall {
                id: cid.clone(),
                name: "read_file".into(),
                args_json: json!({ "path": format!("src/f{step}.rs") }).to_string(),
            });
            long_msgs.push(Message::ToolOutput {
                call_id: cid,
                output: guard::fence(&"y".repeat(400), nonce),
            });
        }
    }
    let folded = compact_turns(&mut long_msgs, &[], 300, nonce);
    let digest = long_msgs
        .iter()
        .find_map(|m| match m {
            Message::User(body) if body.contains("工作现场账本") => {
                Some(guard::unfence(body, nonce).to_owned())
            }
            _ => None,
        })
        .unwrap_or_default();
    let ledger_preserved = folded >= 2
        && digest.contains("工作现场账本（当前仍在暂存区）：src/pricing.rs")
        && digest.contains("pricing::discount_rounds");

    let all_passed = t1_rank_hit_pricing_first
        && t2_read_symbol_body
        && t3_dedup_hit
        && t5_reread_sees_staged
        && t6_stat_only
        && staged_changes.len() == 1
        && disk_untouched
        && ledger_preserved
        && !answer.is_empty();

    let report = json!({
        "suite": "agent_eval_v1",
        "turns": observed.len(),
        "tool_calls": 6,
        "checks": {
            "rank_code_prefers_code": t1_rank_hit_pricing_first,
            "read_symbol_single_round": t2_read_symbol_body,
            "same_epoch_dedup_hit": t3_dedup_hit,
            "write_invalidates_dedup": t5_reread_sees_staged,
            "staged_diff_stat_only": t6_stat_only,
            "staged_only_disk_untouched": staged_changes.len() == 1 && disk_untouched,
            "compaction_ledger_preserved": ledger_preserved,
        },
        "folded_turns": folded,
        "all_passed": all_passed,
    });
    let _ = agent_loop::estimate_tokens(&long_msgs, &[]);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !all_passed {
        return Err("agent_eval regression check failed".into());
    }
    Ok(())
}
