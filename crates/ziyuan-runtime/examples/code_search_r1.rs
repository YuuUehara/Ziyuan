//! R1 offline evaluation of the hybrid ranked code search tool (`rank_code`)
//! on the exact same synthetic fixture (`fixtures/code-search-v1.json`) used by R0.
//! Run with `cargo run -p ziyuan-runtime --example code_search_r1 --locked`.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use ziyuan_core::{Capability, Seal};
use ziyuan_runtime::{BoxError, tools::sealed_tools};

const FIXTURE: &str = include_str!("fixtures/code-search-v1.json");
const REPEATS: usize = 15;
const K: usize = 5;

struct FixtureDirectory(PathBuf);

impl Drop for FixtureDirectory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("R1 fixture cleanup failed: {error}");
        }
    }
}

fn write_files(root: &Path, files: &Value) -> io::Result<()> {
    for (name, text) in files.as_object().expect("fixture file map") {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("fixture parent"))?;
        fs::write(path, text.as_str().expect("fixture text"))?;
    }
    Ok(())
}

fn snapshot(root: &Path) -> io::Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = BTreeMap::new();
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.insert(
                    entry
                        .path()
                        .strip_prefix(root)
                        .expect("fixture path")
                        .into(),
                    fs::read(entry.path())?,
                );
            }
        }
    }
    Ok(files)
}

fn parse_ranked_locations(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(". ")?;
            let (loc, _) = rest.split_once(" [")?;
            Some(loc.to_owned())
        })
        .collect()
}

fn main() -> Result<(), BoxError> {
    let fixture: Value = serde_json::from_str(FIXTURE)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let directory = std::env::temp_dir().join(format!("ziyuan-r1-{}-{stamp}", std::process::id()));
    fs::create_dir(&directory)?;
    let directory = FixtureDirectory(directory);
    let mut cases = Vec::new();
    let mut recall_sum = 0.0;
    let mut precision_sum = 0.0;
    let mut positives = 0;
    let mut negatives = 0;
    let mut false_positive_queries = 0;

    for case in fixture["cases"].as_array().expect("fixture cases") {
        let root = directory.0.join(case["id"].as_str().expect("case ID"));
        write_files(&root, &fixture["files"])?;
        if let Some(writes) = case.get("writes") {
            write_files(&root, writes)?;
        }
        if let Some(renames) = case["renames"].as_object() {
            for (from, to) in renames {
                fs::rename(
                    root.join(from),
                    root.join(to.as_str().expect("rename path")),
                )?;
            }
        }
        if let Some(deletes) = case["deletes"].as_array() {
            for path in deletes {
                fs::remove_file(root.join(path.as_str().expect("delete path")))?;
            }
        }
        let before = snapshot(&root)?;
        let seal = Seal {
            capabilities: [Capability::SearchCode].into(),
            scope: serde_json::from_value(case["scope"].clone())?,
            mcp: BTreeSet::new(),
        };
        let sealed = sealed_tools(&root, &seal, None)?;
        let rank = sealed
            .tools
            .iter()
            .find(|t| t.spec().name == "rank_code")
            .expect("rank_code tool");
        let arguments = json!({"query": case["query"], "limit": K}).to_string();
        let mut elapsed = Vec::new();
        let mut output = None;
        for _ in 0..REPEATS {
            let start = Instant::now();
            let current = rank.execute(&arguments)?;
            elapsed.push(start.elapsed().as_nanos());
            if let Some(previous) = &output {
                assert_eq!(previous, &current, "unstable result: {}", case["id"]);
            }
            output = Some(current);
        }
        let mut after = snapshot(&root)?;
        let index_bytes = after
            .remove(Path::new(".ziyuan/index/symbols-v1.json"))
            .map(|b| b.len());
        assert_eq!(before, after, "rank_code modified non-index fixture files");
        assert!(sealed.changes().is_empty(), "rank_code staged changes");
        let output = output.expect("nonempty repeat count");
        let hits = parse_ranked_locations(&output);
        let case_id = case["id"].as_str().unwrap_or("");
        if case_id == "deleted_file" {
            assert!(
                !hits.iter().any(|h| h.starts_with("src/auth.rs:")),
                "deleted file leaked stale location: {hits:?}"
            );
        } else if case["required_empty"].as_bool() == Some(true) {
            assert!(
                hits.is_empty(),
                "required exclusion failed: {case_id} -> {hits:?}"
            );
        }
        let relevant: Vec<String> = serde_json::from_value(case["relevant"].clone())?;
        // 关键 R1 验收：自然语言英文、歧义符号排序（src/auth.rs 排在 docs/notes.md 前）与 .gitignore 均生效。
        if case["id"].as_str() == Some("natural_english") {
            assert_eq!(hits.first().map(String::as_str), Some("src/auth.rs:1"));
        }
        if case["id"].as_str() == Some("ambiguous_name") {
            assert_eq!(hits.first().map(String::as_str), Some("src/auth.rs:1"));
        }
        if case["id"].as_str() == Some("gitignored_file") {
            assert!(
                hits.is_empty(),
                "gitignored file must be excluded: {hits:?}"
            );
        }
        let matched = hits
            .iter()
            .take(K)
            .filter(|loc| relevant.iter().any(|expected| expected == *loc))
            .count();
        let (recall, precision) = if relevant.is_empty() {
            negatives += 1;
            false_positive_queries += usize::from(!hits.is_empty());
            (None, None)
        } else {
            positives += 1;
            let recall = matched as f64 / relevant.len() as f64;
            let precision = matched as f64 / hits.len().clamp(1, K) as f64;
            recall_sum += recall;
            precision_sum += precision;
            (Some(recall), Some(precision))
        };
        elapsed.sort_unstable();
        cases.push(json!({
            "id": case["id"], "category": case["category"],
            "query": case["query"], "relevant": relevant, "hits": hits,
            "recall_at_5": recall, "returned_precision_at_5": precision,
            "p50_ns": elapsed[REPEATS / 2],
            "index_bytes": index_bytes
        }));
    }

    fs::remove_dir_all(&directory.0)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "fixture": fixture["version"],
            "runtime_version": env!("CARGO_PKG_VERSION"),
            "method": "public rank_code: offline symbol-weighted + path-weighted + BM25 + root .gitignore",
            "k": K,
            "positive_cases": positives,
            "negative_cases": negatives,
            "false_positive_queries": false_positive_queries,
            "macro_recall_at_5": recall_sum / positives as f64,
            "macro_returned_precision_at_5": precision_sum / positives as f64,
            "negative_false_positive_rate": false_positive_queries as f64 / negatives as f64,
            "external_requests": 0,
            "cases": cases
        }))?
    );
    Ok(())
}
