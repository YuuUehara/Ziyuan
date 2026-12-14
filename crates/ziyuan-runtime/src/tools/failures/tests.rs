use super::*;

fn sample_cargo() -> String {
    "\
running 2 tests
test tests::ok ... ok
test tests::foo ... FAILED

failures:

---- tests::foo stdout ----
thread 'tests::foo' (12345) panicked at src/lib.rs:10:5:
assertion `left == right` failed
  left: 1
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    tests::foo
    tests::bar

test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
"
    .into()
}

#[test]
fn cargo_note_lists_names_and_assertion_including_rust_189_thread_id() {
    let note = failure_note(&sample_cargo()).unwrap();
    assert!(note.starts_with("〔失败测试〕\n- tests::foo\n"), "{note}");
    assert!(note.contains("assertion `left == right` failed"), "{note}");
    assert!(note.contains("\n- tests::bar\n"), "{note}");
    assert!(!note.contains("RUST_BACKTRACE"), "{note}");
}

#[test]
fn cargo_nextest_note_extracts_failed_tests_and_stderr_excerpt() {
    let log = "\
    Starting 4 tests across 2 binaries
        PASS [   0.012s] ziyuan-core::lib tests::ok
        FAIL [   0.045s] ziyuan-runtime::tools staged::tests::diff_stat

--- STDOUT:              ziyuan-runtime::tools staged::tests::diff_stat ---

running 1 test
test staged::tests::diff_stat ... FAILED

--- STDERR:              ziyuan-runtime::tools staged::tests::diff_stat ---
thread 'staged::tests::diff_stat' panicked at crates/ziyuan-runtime/src/tools/staged.rs:42:9:
assertion `left == right` failed
  left: 3
 right: 4
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

        FAIL [   0.009s] ziyuan-app::revise tests::reminder
------------
     Summary [   0.110s] 4 tests run: 2 passed, 2 failed, 0 skipped
        FAIL [   0.045s] ziyuan-runtime::tools staged::tests::diff_stat
        FAIL [   0.009s] ziyuan-app::revise tests::reminder
";
    let note = failure_note(log).unwrap();
    assert!(
        note.starts_with("〔失败测试〕\n- ziyuan-runtime::tools staged::tests::diff_stat\n"),
        "{note}"
    );
    assert!(note.contains("assertion `left == right` failed"), "{note}");
    assert!(
        note.contains("- ziyuan-app::revise tests::reminder\n"),
        "{note}"
    );
    assert!(!note.contains("RUST_BACKTRACE"), "{note}");
}

#[test]
fn pytest_note_extracts_node_and_assertion_lines() {
    let log = "\
============================= FAILURES =============================
___________________________ test_divide ____________________________
    def test_divide():
>       assert 1 / 1 == 2
E       assert 1.0 == 2

tests/test_math.py:4: AssertionError
===================== short test summary info ======================
FAILED tests/test_math.py::test_divide - assert 1.0 == 2
1 failed, 2 passed in 0.12s
";
    let note = failure_note(log).unwrap();
    assert!(
        note.contains("- tests/test_math.py::test_divide\n"),
        "{note}"
    );
    assert!(note.contains("assert 1.0 == 2"), "{note}");
    assert!(
        note.contains("tests/test_math.py:4: AssertionError"),
        "{note}"
    );
}

#[test]
fn node_test_note_extracts_spec_and_tap_failures() {
    let spec = "\
✔ ok test (1.0ms)
✖ failing case (2.5ms)
ℹ tests 2
ℹ pass 1
ℹ fail 1

✖ failing tests:

test at a.test.mjs:5:1
✖ failing case (2.5ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  1 !== 2
      at TestContext.<anonymous> (file:///a.test.mjs:6:10)
";
    let note = failure_note(spec).unwrap();
    assert!(note.contains("- failing case\n"), "{note}");
    assert!(note.contains("AssertionError"), "{note}");
    assert!(!note.contains("at TestContext"), "{note}");

    let tap = "\
TAP version 13
ok 1 - passes
not ok 2 - tap failure
  ---
  error: 'expected 1 to equal 2'
  expected: 2
  actual: 1
  operator: strictEqual
  ...
# fail 1
";
    let tap_note = failure_note(tap).unwrap();
    assert!(tap_note.contains("- tap failure\n"), "{tap_note}");
    assert!(tap_note.contains("expected: 2"), "{tap_note}");
}

#[test]
fn go_test_and_jest_extract_failures_cleanly() {
    let go_log = "\
=== RUN   TestAdd
--- FAIL: TestAdd (0.00s)
    math_test.go:12: got 3, want 4
FAIL
FAIL\texample.com/demo\t0.002s
";
    let go_note = failure_note(go_log).unwrap();
    assert!(go_note.contains("- TestAdd\n"), "{go_note}");
    assert!(
        go_note.contains("math_test.go:12: got 3, want 4"),
        "{go_note}"
    );

    let jest_log = "\
FAIL src/app.test.ts
  ● renders title

    expect(received).toBe(expected)

    Expected: \"hello\"
    Received: \"world\"

      at Object.<anonymous> (src/app.test.ts:8:19)

Test Suites: 1 failed, 1 total
";
    let jest_note = failure_note(jest_log).unwrap();
    assert!(jest_note.contains("- renders title\n"), "{jest_note}");
    assert!(jest_note.contains("Expected: \"hello\""), "{jest_note}");
    assert!(!jest_note.contains("at Object."), "{jest_note}");
}

#[test]
fn other_commands_and_compile_errors_are_left_alone() {
    assert!(failure_note("").is_none());
    assert!(failure_note("未通过（退出码 3）\n").is_none());
    assert!(failure_note("FAILED tests/test_app.py::test_x\n").is_none());
    assert!(failure_note("error: could not compile `demo`\nerror: test failed\n").is_none());
}

#[test]
fn extra_failures_are_counted_not_all_printed() {
    let mut log = String::from("test result: FAILED\nfailures:\n");
    for index in 0..10 {
        log.push_str(&format!("    tests::case{index}\n"));
    }
    let note = failure_note(&log).unwrap();
    assert!(note.contains("- tests::case0\n"), "{note}");
    assert!(note.contains("- tests::case7\n"), "{note}");
    assert!(!note.contains("tests::case8"), "{note}");
    assert!(note.contains("其余 2 个失败未列出"), "{note}");
}

#[test]
fn compiler_diagnostics_extract_rustc_tsc_and_mypy() {
    let rustc_log = "\
error[E0308]: mismatched types
  --> crates/demo/src/lib.rs:42:12
   |
42 |     return \"oops\";
   |            ^^^^^^ expected `usize`, found `&str`
   |
   = help: try parsing the string

error: could not compile `demo` (lib) due to 1 previous error
";
    let note = failure_note(rustc_log).unwrap();
    assert!(note.contains("〔编译诊断〕"), "{note}");
    assert!(
        note.contains("crates/demo/src/lib.rs:42:12: error[E0308]: mismatched types"),
        "{note}"
    );
    assert!(note.contains("expected `usize`, found `&str`"), "{note}");
    assert!(!note.contains("could not compile"), "{note}");

    let tsc_log = "\
src/view.ts(18,7): error TS2322: Type 'string' is not assignable to type 'number'.
src/api.ts:9:3 - error TS2339: Property 'foo' does not exist on type 'Bar'.
";
    let tsc_note = failure_note(tsc_log).unwrap();
    assert!(
        tsc_note.contains("src/view.ts(18,7): error TS2322"),
        "{tsc_note}"
    );
    assert!(
        tsc_note.contains("src/api.ts:9:3: error TS2339"),
        "{tsc_note}"
    );

    let mypy_log = "\
pkg/calc.py:14: error: Incompatible return value type (got \"str\", expected \"int\")  [return-value]
pkg/calc.py:21:8 - error: Cannot access member \"bar\" for type \"None\"
Found 2 errors in 1 file
";
    let mypy_note = failure_note(mypy_log).unwrap();
    assert!(
        mypy_note.contains("pkg/calc.py:14: error: Incompatible return value type"),
        "{mypy_note}"
    );
    assert!(
        mypy_note.contains("pkg/calc.py:21:8: error: Cannot access member"),
        "{mypy_note}"
    );
}

#[test]
fn go_vet_ruff_eslint_biome_and_golangci_lint_diagnostics_are_extracted() {
    let go_log = "\
# example.com/app/internal/srv
./internal/srv/http.go:42:10: fmt.Printf format %d has arg name of wrong type string
internal/srv/main.go:12: undefined: missingHelper
\t/usr/local/go/src/runtime/panic.go:914 +0x123
";
    let go_note = failure_note(go_log).unwrap();
    assert!(go_note.contains("〔编译诊断〕"), "{go_note}");
    assert!(
        go_note.contains("./internal/srv/http.go:42:10: fmt.Printf format %d"),
        "{go_note}"
    );
    assert!(
        go_note.contains("internal/srv/main.go:12: undefined: missingHelper"),
        "{go_note}"
    );
    assert!(
        !go_note.contains("panic.go"),
        "缩进堆栈不应被当成编译诊断：{go_note}"
    );

    let golangci_log = "\
level=warning msg=\"[runner] Some config note\"
pkg/server.go:42:12: Error return value of `conn.Close` is not checked (errcheck)
\tconn.Close()
\t^
pkg/handler.go:18:2: SA4006: this value of `err` is never used (staticcheck)
";
    let golangci_note = failure_note(golangci_log).unwrap();
    assert!(golangci_note.contains("〔编译诊断〕"), "{golangci_note}");
    assert!(
        golangci_note.contains(
            "pkg/server.go:42:12: Error return value of `conn.Close` is not checked (errcheck)"
        ),
        "{golangci_note}"
    );
    assert!(
        golangci_note.contains(
            "pkg/handler.go:18:2: SA4006: this value of `err` is never used (staticcheck)"
        ),
        "{golangci_note}"
    );
    assert!(!golangci_note.contains("level=warning"), "{golangci_note}");

    let ruff_concise = "\
src/app.py:1:8: F401 [*] `os` imported but unused
src/app.py:24:89: E501 Line too long (102 > 88)
Found 2 errors.
";
    let ruff_note = failure_note(ruff_concise).unwrap();
    assert!(
        ruff_note.contains("src/app.py:1:8: F401 [*] `os` imported but unused"),
        "{ruff_note}"
    );
    assert!(ruff_note.contains("src/app.py:24:89: E501"), "{ruff_note}");

    let ruff_default = "\
RUF001 String contains ambiguous unicode character
 --> pkg/text.py:9:12
  |
9 | s = 'a'
  |
";
    let ruff_default_note = failure_note(ruff_default).unwrap();
    assert!(
        ruff_default_note.contains("pkg/text.py:9:12: RUF001"),
        "{ruff_default_note}"
    );

    let biome_log = "\
src/web/editor.mjs:14:3 lint/style/noVar ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

  × Use let or const instead of var.

  13 │ function init() {
> 14 │   var x = 1;
     │   ^^^^^^^^^

src/web/app.ts:9:1 format ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

  × Formatter would have printed the following content:

Checked 12 files in 8ms.
Found 2 errors.
";
    let biome_note = failure_note(biome_log).unwrap();
    assert!(biome_note.contains("〔编译诊断〕"), "{biome_note}");
    assert!(
        biome_note.contains("- src/web/editor.mjs:14:3: lint/style/noVar\n"),
        "{biome_note}"
    );
    assert!(
        biome_note.contains("Use let or const instead of var."),
        "{biome_note}"
    );
    assert!(
        biome_note.contains("- src/web/app.ts:9:1: format\n"),
        "{biome_note}"
    );

    let eslint_log = "\
/repo/src/editor.ts
  12:5   error    'unused' is assigned a value but never used  no-unused-vars
  18:3   warning  Unexpected console statement                 no-console

/repo/src/index.tsx
   4:10  error    'Foo' is not defined                         no-undef

✖ 3 problems (2 errors, 1 warning)
";
    let eslint_note = failure_note(eslint_log).unwrap();
    assert!(
        eslint_note.contains("/repo/src/editor.ts:12:5: error: 'unused' is assigned"),
        "{eslint_note}"
    );
    assert!(
        eslint_note.contains("/repo/src/index.tsx:4:10: error: 'Foo' is not defined"),
        "{eslint_note}"
    );
    assert!(
        !eslint_note.contains("no-console"),
        "存在 error 时不混入 warning 噪音：{eslint_note}"
    );
}

#[test]
fn failure_note_with_filters_suggests_validated_filters_only_for_supported_runners() {
    let cargo_log = "\
running 2 tests
test auth::tests::rejects_expired ... FAILED

failures:

---- auth::tests::rejects_expired stdout ----
thread 'auth::tests::rejects_expired' panicked at src/auth.rs:12:5:
assertion failed

failures:
    auth::tests::rejects_expired

test result: FAILED. 1 passed; 1 failed; 0 ignored
";
    let note = failure_note_with_filters(cargo_log, "cargo test --workspace").unwrap();
    assert!(
        note.contains(
            "〔建议定向复测〕可传 run_tests(filter=\"...\") 快速复测：auth::tests::rejects_expired"
        ),
        "{note}"
    );
    // 串联命令不支持 filter：不得给出复测建议。
    let chained = failure_note_with_filters(cargo_log, "cargo test && echo done").unwrap();
    assert!(
        !chained.contains("〔建议定向复测〕"),
        "不支持 filter 的命令不应附建议：{chained}"
    );

    // nextest 格式应去掉 crate 前缀，仅建议模块测试路径。
    let nextest_log = "\
    FAIL [   0.012s] ziyuan-runtime::lib tools::exec::filter_tests::smoke
Summary [   0.020s] 1 tests run: 0 passed, 1 failed
";
    let nx = failure_note_with_filters(nextest_log, "cargo nextest run").unwrap();
    assert!(
        nx.contains("快速复测：tools::exec::filter_tests::smoke"),
        "{nx}"
    );

    // pytest 参数化 `[case-1]` 应剥离括号并保留可安全传入的节点名。
    let pytest_log = "\
=========================== short test summary info ============================
FAILED tests/test_auth.py::test_token[case-1] - AssertionError: bad
";
    let py = failure_note_with_filters(pytest_log, "pytest -q").unwrap();
    assert!(
        py.contains("快速复测：tests/test_auth.py::test_token"),
        "{py}"
    );

    // 含非法注入字符或 `-` 开头的畸形失败名必须被白名单拦截，绝不建议。
    let malicious_log = "\
failures:
    --nocapture
    foo;whoami

test result: FAILED. 0 passed; 2 failed
";
    let safe = failure_note_with_filters(malicious_log, "cargo test").unwrap();
    assert!(
        !safe.contains("〔建议定向复测〕"),
        "非法失败名不得出现在建议中：{safe}"
    );
}
