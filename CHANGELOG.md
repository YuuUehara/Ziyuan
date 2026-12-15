# Changelog

## Unreleased

## 1.59.0 — 2026-12-16

- **TUI「4 人工译稿」整书审校报告导出快捷键（`E`）与全套早期 Web 文档配图宋韵五境刷新（零新增事件与玉玺代码）**：
  - **TUI 整书审校报告导出弹窗（[app.rs](crates/ziyuan-tui/src/app.rs) + [tools.rs](crates/ziyuan-tui/src/human/tools.rs) + [modals.rs](crates/ziyuan-tui/src/render/modals.rs)）**：在「4 人工译稿」页签按 `E` 呼出 `Modal::ReviewReportExport`，实时预览全书进度、确定性 QA（含白名单已忽略数）、跨章待查与字数比例异常段汇总；按 `Tab` 在 `Markdown (.md)`、`CSV (.csv)` 与 `CSV + Excel UTF-8 BOM (.csv)` 三模式间切换并自动联动扩展名，按 `Enter` 安全写出至工作区内指定新相对路径（与 CLI / Web 共享同一 `review_report` 生成与 CSV 公式中和引擎，严格拒绝绝对路径、`..`、`.ziyuan`/`.git`/`.jj`/`translations`/`.env*`、符号链接／重解析点与静默覆盖已有文件）；同步更新底栏与 `?` 全快捷键速查并补齐单测 `human_tab_review_report_export_modal_validates_paths_and_writes_md_and_csv`，至此整书审校报告导出实现 CLI / Web / TUI 三端完全对齐。
  - **十张早期 Web 文档附图按现行「宋韵五境 · 汝窑天青」实机重拍刷新（`docs/images/`）**：基于本机实跑 `v1.59.0` 服务与虚构示例数据重拍并替换 10 张仍停留在早期三主题外观的 Web 附图——`web-hanlin-model.png`、`web-hanlin-materials.png`、`web-hanlin-delivery.png`（完整呈现整书质检总览、MD/CSV 审校报告导出按钮、受控批量推演与大纲快筛）、`web-dag.png`（含运行中追加子诏令与改依赖）、`web-dag-schedule.png`、`web-officials.png`、`web-kaocheng.png`、`web-duzhi.png`（含 CSV/JSON 导出入口）、`web-follow.png`（呈现 `syosetu / Kakuyomu / RSS`）与 `web-history.png`，统一全文档视觉画风。
- 登记次版本 `1.59.0`（序号 99，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.59.0 验收记录](docs/acceptance/1.59.0.md)。

## 1.58.1 — 2026-12-16

- **全仓生产与测试模块收尾整理（纯内部工程模块化重构，零新增事件与玉玺代码，零对外行为与契约变动）**：
  - **TUI 与 Web 生产文件边界清零**：将 [input/modals.rs](crates/ziyuan-tui/src/input/modals.rs)（1,061 → 375 行）拆出 [input/modals/submit.rs](crates/ziyuan-tui/src/input/modals/submit.rs)（701 行），将 [human.rs](crates/ziyuan-tui/src/human.rs)（990 → 501 行）拆出 [human/tools.rs](crates/ziyuan-tui/src/human/tools.rs)（505 行）；从 Web [text-controller.mjs](crates/ziyuan-web/src/text-controller.mjs)（818 → 711 行）抽离 [text-actions.mjs](crates/ziyuan-web/src/text-actions.mjs)（134 行）并配齐 [text-actions.test.mjs](crates/ziyuan-web/src/text-actions.test.mjs)（`node --test` 增至 **214** 条）。拆分后全工作区 12 个 crate **无任何 ≥ 1,000 行生产 `.rs` 文件**，Web **全部生产 `.mjs` 均 ≤ 775 行**。
  - **六份剩余 1,500+ 行测试大文件按主题无损拆分**（全部测试名称、覆盖面与集成测试目标名保持不变，全仓 **无任何 ≥ 1,500 行测试 `.rs` 文件**）：
    - `ziyuan-tui/src/tests.rs`（1,884 行）→ 共享夹具＋`tests/{court_flow,edicts_and_ops,human_and_modals}.rs`；
    - `ziyuan-runtime/src/agent_loop/tests.rs`（1,512 行）→ 共享夹具＋`tests/{core_loop,parallel_and_cancel,compaction_and_dedup}.rs`；
    - `ziyuan-app/tests/human_drafts.rs`（2,277 行）→ `tests/human_drafts/{main,drafts_and_locks,submissions,markup_and_targets,approval}.rs`（保留子进程 `--exact draft_process_worker` 路径）；
    - `ziyuan-cli/tests/text_project.rs`（2,018 行）→ `tests/text_project/{main,import_and_basics,workflow_and_export,refs_human_and_qa}.rs`；
    - `ziyuan-cli/tests/recovery_commands.rs`（1,921 行）→ `tests/recovery_commands/{main,v1_recovery,v2_recovery,interrupted_and_real}.rs`；
    - `ziyuan-sandbox-windows/tests/startup.rs`（1,662 行）→ `tests/startup/{main,w1_w2_isolation,w3_pipes_and_door}.rs`（保持 `#![cfg(windows)]`）。
- 登记修订版 `1.58.1`（序号 98，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.58.1 验收记录](docs/acceptance/1.58.1.md)。

## 1.58.0 — 2026-12-14

- **翰林院整书审校报告导出、TUI 版本对比与跨章待查对齐及 Web 译稿交互增强（零新增事件与玉玺代码）**：
  - **整书审校汇总报告离线导出（[review_report.rs](crates/ziyuan-app/src/translation/verification/review_report.rs) + CLI `ziyuan text review-report` + Web `GET /api/text/{project}/review-report`）**：将全书进度统计、确定性 QA 明细（含已忽略数）、跨章待查清单与源/译字数异常比例段（原文 ≥ 15 非空白字符且译/原 `< 0.25×` 或 `> 4.0×`）汇总为只读审校报告，支持 Markdown（`--format md`）与 RFC-4180 CSV（`--format csv [--bom]`，对前导 `=`/`+`/`-`/`@`/`\t`/`\r` 中和防表格公式注入）；CLI 另支持 `--output` 写文件与 `--json` 结构化摘要，Web 在「通读交稿 → 整书质检总览」提供「导出审校报告 (MD) / (CSV)」只读按钮（观政令牌 200 可读、绝不写盘）。
  - **TUI「4 人工译稿」三端能力对齐（[human.rs](crates/ziyuan-tui/src/human.rs) + [modals.rs](crates/ziyuan-tui/src/render/modals.rs)）**：
    - 按 `v` 打开当前块「译稿版本快照与差异对比」弹窗（`↑↓` 切换各自动/手工快照、`Tab` 在「对比现行译稿」与「对比人工草稿」间切换、实时渲染段落增删与标记变化）；
    - 按 `i` 打开当前项目「跨章待查」弹窗（浏览全部待查条目与过期标记、`a` 就地为当前段新增跨章待查、`d` 将选中条目记为 `resolved`）；同步更新底栏与 `?` 全快捷键速查。
  - **Web「奉天门」翰林院译稿体验增强（[text-render.mjs](crates/ziyuan-web/src/text-render.mjs) + [human-editor.mjs](crates/ziyuan-web/src/human-editor.mjs) + [text-controller.mjs](crates/ziyuan-web/src/text-controller.mjs)）**：
    - 左侧章节与译稿组大纲上方新增实时快筛框（`#text-outline-filter`，支持按章节名、块号或状态同步纯 DOM 筛选、无额外轮询请求，且始终保留当前选块可见，观政可用）；
    - 手工译稿逐段新增「译/原字数比例软提示」（`.human-ratio-warn`，采用宋韵五境语义变量 `--warn`，仅作防漏译/串段软提示，绝不阻止保存或定稿）；
    - 切换译稿组、切换项目或 QA 跨块跳转前检测未保存人工草稿并经确认防护（连同既有 `beforeunload` 页面离开保护），`node --test` 增至 **211** 条。
- 登记次版本 `1.58.0`（序号 97，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.58.0 验收记录](docs/acceptance/1.58.0.md)。

## 1.57.0 — 2026-12-14

- **工部编程 Agent 闭环稳健性进阶与离线多轮回归评测（不堆新工具，零新增事件与玉玺代码）**：
  - **`run_tests` 失败自动建议白名单定向过滤词（[failures.rs](crates/ziyuan-runtime/src/tools/failures.rs) + [exec.rs](crates/ziyuan-runtime/src/tools/exec.rs)）**：当 `cargo test`、`cargo nextest`、`pytest`、`go test`、`node --test` 或 `jest`/`vitest` 测试未通过且当前基命令支持 `run_tests(filter)` 时，自动从失败测试名规范化抽取最多 5 个可复用过滤词（如剥离 `nextest` crate 前缀与 `pytest` 参数化 `[...]`），逐项经与 `build_filtered_test_command` 完全同源的 fail-closed 白名单终审后附于 `〔失败测试〕` 末尾（`〔建议定向复测〕`），不支持 `filter` 的组合预设或含非法字符的失败名绝不输出建议。
  - **长对话二阶段压缩保留「工作现场账本」（[compaction.rs](crates/ziyuan-runtime/src/agent_loop/compaction.rs)）**：`compact_turns` 的折叠摘要新增「工作现场账本（当前仍在暂存区）」集合（准确反映 `write_file`/`replace_text`/`delete_file`/`rename_file` 入账与 `revert_staged` 撤销出账），并在折叠 `run_tests` 记录时同步保留 `filter` 参数、失败测试名与定向复测建议，避免超长会话压缩后遗忘已改文件或反复盲测。
  - **`write_file` 大文件全量覆写温和防误覆提示（[edit.rs](crates/ziyuan-runtime/src/tools/edit.rs)）**：整篇覆写已有 ≥ 80 行文本文件时，在暂存回执末尾附温和提醒建议局部修改优先使用 `replace_text`（不改变新建、小文件与 `FileChange` 语义）。
  - **离线确定性编程 Agent 多轮回归评测示例（[agent_eval.rs](crates/ziyuan-runtime/examples/agent_eval.rs)）**：新增 `cargo run -p ziyuan-runtime --example agent_eval --locked`，零联网、零密钥以脚本化模拟模型跑通真实 `agent_loop::run` + `sealed_tools` + `compact_turns` 全链路（`rank_code` → `read_symbol` → 同纪元只读去重命中 → `replace_text` 写后缓存失效重读 → `staged_diff(stat_only)` → 长对话压缩工作现场账本保真），输出结构化 JSON 评测报告。
- 登记次版本 `1.57.0`（序号 96，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.57.0 验收记录](docs/acceptance/1.57.0.md)。

## 1.56.0 — 2026-12-14

- **主文档总账校准、TUI「紫禁城」全快捷键速查弹窗（`?`）与 Web 前端剩余大模块收尾（零新增事件与玉玺代码）**：
  - **主文档与实机能力全面对齐**：修订 [README.md](README.md) 中已过时的 Windows 号舍表述（同步 `1.34`/`1.38` W3 断网 stdio 外藩、命名管道门吏 `ZIYUAN_SANDBOX_ALLOW`、只读 `ZIYUAN_SANDBOX_TOOLCHAIN` 快照与快照内受控 `haoshe.write`）；同步 [使用指南](docs/guide.md) 补齐 `read_symbol`、`run_tests(filter)`、同暂存纪元只读去重防空转、`ZIYUAN_LLM_PROMPT_CACHE=openai`（仅官方 `api.openai.com` 自动注入非机密哈希 `prompt_cache_key`）、Gemini `thoughtsTokenCount`/`cacheTokensDetails` 与 TUI `?` / `b` 键速查；同步 [翰林院译书指南](docs/novel-translation.md) 补齐 `cjk_spacing_anomaly`、`unregistered_term_variant`、Web 词级对照 Diff 与 TUI `b` 键受控批量推演弹窗。
  - **TUI「紫禁城」全局 `?` 快捷键速查弹窗（[app.rs](crates/ziyuan-tui/src/app.rs) + [modals.rs](crates/ziyuan-tui/src/render/modals.rs)）**：在四个页签任意处按 `?` 呼出可滚动快捷键速查弹窗（`↑↓`/`j`/`k`/`PgUp`/`PgDn`/`Home` 滚动，`?`/`Esc`/`q` 关闭），按当前所在页签将专属按键置顶展示并完整收录全局、诏令、百官、起居注与人工译稿键位；四个页签底栏同步加入 `? 帮助` 入口并补齐单元测试。
  - **Web 前端剩余大模块无损拆分**：从 [text-controller.mjs](crates/ziyuan-web/src/text-controller.mjs)（972 → 776 行）抽离懒加载子模块工厂 [text-modules.mjs](crates/ziyuan-web/src/text-modules.mjs)，从 [materials-editor.mjs](crates/ziyuan-web/src/materials-editor.mjs)（804 → 553 行）抽离纯 DOM 表单控件构建器 [materials-editor-fields.mjs](crates/ziyuan-web/src/materials-editor-fields.mjs)，全仓全部前端 `.mjs` 单文件均控制在 780 行以内且严守纯 DOM 防 XSS；配齐 [text-modules.test.mjs](crates/ziyuan-web/src/text-modules.test.mjs) 与 [materials-editor-fields.test.mjs](crates/ziyuan-web/src/materials-editor-fields.test.mjs)（`node --test` 增至 **207** 条）。
- 登记次版本 `1.56.0`（序号 95，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.56.0 验收记录](docs/acceptance/1.56.0.md)。

## 1.55.0 — 2026-12-14

- **全工作区剩余超千行后端业务文件清零与六大巨型单测模块无损拆分（纯内部工程重构，零新增事件与玉玺代码，零公共 API 与运行时行为变动）**：
  - **七个剩余超千行后端业务文件无损模块化（拆分后全工作区 12 个 crate 所有生产 `.rs` 单文件均低于 1,000 行）**：
    - `ziyuan-app`：`translation/materials/termbase.rs`（1,472 → 370 行）拆出 `termbase/{csv,tbx,propose,a3_tests}.rs`；`text_project/document.rs`（1,349 → 574 行）拆出 `document/{inlines,tests}.rs`；`translation/updates.rs`（1,030 → 459 行）拆出 `updates/tests.rs`。
    - `ziyuan-storage`：`lib.rs`（1,320 → 287 行）拆出 `event_log.rs`、`releases.rs` 与 `tests.rs`（对外 `pub use` 完整不变）；`json_file.rs`（1,032 → 450 行）拆出 `json_file/tests.rs`（保留 `json_file::tests::*` 子进程 `--exact` 路径）。
    - `ziyuan-memory`：`index.rs`（1,289 → 538 行）拆出 `index/tests.rs`。
    - `ziyuan-runtime`：`haoshe.rs`（1,235 → 618 行）拆出 `haoshe/tests.rs`（与既有 `haoshe/{proxy,windows}.rs` 并列）。
  - **六个 2,200–4,006 行巨型单测文件按主题拆分为高内聚子模块（测试覆盖零减少，全部 `unsafe_code = "forbid"` 边界不变）**：
    - `ziyuan-app/src/tests.rs`（4,006 行）→ 共享夹具＋`tests/{court_routing,censor_debate,works_review,dag_and_replay,staging_and_revise}.rs`。
    - `ziyuan-app/src/translation/tests.rs`（3,506 行）→ `Fx` 夹具＋`tests/{workflow,lifecycle_export,refs_and_verify,human_and_qa}.rs`。
    - `ziyuan-web/src/text_tests.rs`（3,402 行）→ 共享夹具与 `memory_api_child`＋`text_tests/{context_export,workflow_and_refs,human_and_assets,delivery_and_qa}.rs`。
    - `ziyuan-web/src/tests.rs`（2,573 行）→ 共享服务夹具＋`tests/{auth_and_court,edicts_and_dag,ops_and_neo}.rs`。
    - `ziyuan-governance/src/tests.rs`（2,261 行）→ 共享辅助＋`tests/{modes_and_censor,dag_and_personnel,translation_events}.rs`。
    - `ziyuan-runtime/src/tools/tests.rs`（2,215 行）→ 共享工作区夹具＋`tests/{core_tools,apply_and_symbols,editing_and_analysis}.rs`。
- 登记次版本 `1.55.0`（序号 94，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.55.0 验收记录](docs/acceptance/1.55.0.md)。

## 1.54.0 — 2026-12-14

- **工部编程 Agent 实战效率与多厂商成本控制再进阶（零新增事件与玉玺代码）**：
  - **受控单测过滤参数 `run_tests(filter)`（[exec.rs](crates/ziyuan-runtime/src/tools/exec.rs)）**：在既有的 `ZIYUAN_TEST_COMMAND` / `ZIYUAN_TEST_COMMANDS` 白名单预设之上，新增可选只读过滤词 `filter`（严禁 `-` 开头防选项注入、严禁 `..` 防路径穿越、严禁空白与一切 POSIX/Windows shell 元字符，仅允许 ASCII 字母数字与 `_`/`-`/`.`/`/`/`:`/`@`），仅当基命令为单条受支持的测试运行器（`cargo test`、`cargo nextest run`、`pytest`、`go test`、`node --test`、`jest`、`vitest`）且不含管道/串联元字符时才按运行器语义安全拼接，其余命令与组合脚本一律 fail-closed 拒绝。
  - **按符号名直读定义体 `read_symbol`（随 `Capability::ReadFile` 授予，[read_symbol.rs](crates/ziyuan-runtime/src/tools/read_symbol.rs)）**：复用 `.ziyuan/index/symbols-v1.json` 增量符号表与起止行号，一步直读函数／结构体／枚举／trait／impl／类／接口等完整定义体及行号（支持 `path`、`kind`、`context_before`、`max_lines`、`line_numbers`，暂存改动优先于磁盘，同名超过 3 处时返回候选清单供缩小范围），减少 `find_symbols` + `read_file` 两轮往返。
  - **工具循环同纪元只读去重与防空转提醒（[agent_loop.rs](crates/ziyuan-runtime/src/agent_loop.rs) + [compaction.rs](crates/ziyuan-runtime/src/agent_loop/compaction.rs)）**：按规范化参数键（递归按字段排序）跟踪同一暂存纪元内成功的只读工具调用（含并行只读批次内去重），若前次输出仍完整留在上下文中则跳过重复磁盘／检索 I/O 并返回精简的防空转提示指向前次 `call_id`；只要发生任意非只读调用（写／删／改名／回退／跑测／外部 MCP）或前次输出已被节略／折叠，缓存立即失效重读。同步更新 `output_retention_tier` 与 `summarize_tool_args` 覆盖 `read_symbol` 与 `run_tests(filter)`。
  - **多厂商提示词缓存与思维链用量对齐（[ziyuan-llm](crates/ziyuan-llm/src/lib.rs)）**：`PromptCache` 新增 `openai` 选项（`ZIYUAN_LLM_PROMPT_CACHE=auto|anthropic|openai|off`）；`auto` 下仅对 OpenAI 官方主机（`api.openai.com`）自动注入确定性非机密 `prompt_cache_key`（`zy-pc-<24hex>`，覆盖 Chat Completions 与 Responses API，绝不向第三方兼容网关滥发、绝不含原文或密文），并扩展兼容 `input_tokens_details.cached_tokens` 与 `cache_creation_tokens`；`GeminiNative` 接入 `with_prompt_cache`，将思考模型 `thoughtsTokenCount` 准确并入输出用量并兼容 `cacheTokensDetails` 缓存命中回退解析。
- 登记次版本 `1.54.0`（序号 93，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.54.0 验收记录](docs/acceptance/1.54.0.md)。

## 1.53.0 — 2026-12-14

- **翰林院译书打磨（词级对照 Diff、跨块专名与中排空格 QA）、TUI 受控批量推演对齐与 Web 前端彻底瘦身（零新增事件与玉玺代码）**：
  - **确定性 QA 规则引擎拆分与进阶检查（[qa.rs](crates/ziyuan-app/src/translation/verification/qa.rs) + [qa_rules.rs](crates/ziyuan-app/src/translation/verification/qa_rules.rs)）**：将纯函数确定性检测器拆入 `qa_rules.rs`，新增两项高信噪比检查并全面接入 `KNOWN_QA_CODES`、`qa-ignore` 白名单、Web 整书质检筛选与 TUI 质检标签：
    - `cjk_spacing_anomaly`：检出中文正文内的句内全角空格（`U+3000`，保留段首全角缩进不误报）、句内连续半角空格及中文标点旁多余半角空格；
    - `unregistered_term_variant`：在整书 `project_qa_report` 中跨已译块扫描未收入上下文或草稿资料的高频原文专名（日语片假名／西文句中首字母大写专名），仅当各处中文译文无共同汉字双字词时发出只读变体提示（单书上限 100 条，绝不自动改稿）。
  - **TUI「4 人工译稿」受控批量推演弹窗对齐（[human.rs](crates/ziyuan-tui/src/human.rs) + [modals.rs](crates/ziyuan-tui/src/render/modals.rs)）**：按 `b` 打开只读批量推演预览（`Tab`/`t` 切换「批量初译」与「批量双路审校」、`-/+` 调整单次上限 1–50、`r` 刷新），仅按 `y` 凭最新预览指纹确认入队（只入队常规译书诏令，绝不自动执行或准奏），与 CLI／Web 三端完全对齐。
  - **Web 译稿版本词级对照 Diff 抽屉（[text-versions.mjs](crates/ziyuan-web/src/text-versions.mjs) + [theme.css](crates/ziyuan-web/src/theme.css)）**：`text-versions.mjs` 新增中英文混合词/字级差异引擎 `computeWordDiff`（带共同前后缀剥离与大段矩阵保护）与纯 DOM 渲染卡片（红删绿增 `<del>`/`<ins>`、字数统计与可折叠「双栏原文对照」抽屉），严守宋韵五境与玄夜暗色语义变量（`--ok`/`--bad`/`--well`/`--sheet`/`--line`）。
  - **Web `index.html` 尾项脚本清尾与千行 `.mjs` 拆分**：从 [index.html](crates/ziyuan-web/src/index.html) 抽离 [court-shell.mjs](crates/ziyuan-web/src/court-shell.mjs) 与 [text-controller.mjs](crates/ziyuan-web/src/text-controller.mjs)（`index.html` 由 1,996 行压至 **1,034 行**，继续保持经典 `<script>` 入口以防模块异常阻断登录）；将超千行的 [neo-panel.mjs](crates/ziyuan-web/src/neo-panel.mjs)（1,156 → 494 行）与 [materials-panel.mjs](crates/ziyuan-web/src/materials-panel.mjs)（1,061 → 775 行）分别拆出 [neo-submodes.mjs](crates/ziyuan-web/src/neo-submodes.mjs) 与 [materials-assoc.mjs](crates/ziyuan-web/src/materials-assoc.mjs)，全仓全部前端 `.mjs` 单文件均控制在 780 行以内，配齐同名单测（`node --test` 增至 **205** 条）。
- 登记次版本 `1.53.0`（序号 92，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.53.0 验收记录](docs/acceptance/1.53.0.md)。

## 1.52.0 — 2026-12-13

- **翰林院译书工作台深化（受控批量推演入队、中文标点 QA 规则增强、TUI 译稿对齐）与后端七大业务单文件模块化拆分（零新增事件与玉玺代码）**：
  - **受控批量译书推演预览与指纹确认入队（[batch.rs](crates/ziyuan-app/src/translation/batch.rs)）**：支持按章（`chapter`）、块状态（`states`）、任务种类（`translate` 初译／`review` 礼部双路审校）与单次数量上限（默认 `20`、硬上限 `50`）只读推演待入队块清单，计算源文字数、粗略输入 token 估算及确定性 16 位 SHA-256 预览指纹；仅当人工核对预览并回传匹配 `--confirm`／`confirm` 指纹时才逐块调用既有 `issue_translation` / `issue_review` 下发常规诏令（仅入队，绝不自动调用模型、绝不自动批红／落盘，失效与不确定块自动跳过并注明原因）。CLI 新增 `ziyuan text batch-preview` 与 `ziyuan text batch-issue --confirm <指纹>`（含补全词表）；Web 新增 `POST /api/text/{project}/batch/preview`（观政只读可读）、`POST /api/text/{project}/batch/issue`（观政返回 403）及「通读交稿 → 受控批量推演与入队」纯 DOM 模块 [batch-enqueue.mjs](crates/ziyuan-web/src/batch-enqueue.mjs)（配 [batch-enqueue.test.mjs](crates/ziyuan-web/src/batch-enqueue.test.mjs)，全仓前端单测增至 **198** 条）。
  - **确定性中文排版 QA 规则增强（[qa.rs](crates/ziyuan-app/src/translation/verification/qa.rs)）**：新增 `ellipsis_dash_style`（检测中文译文中的 ASCII `...` 与 `--`，自动跳过 URL 与 `--flag` 命令行词元）与 `quote_nesting`（检测同级嵌套 `“”`／`「」` 引号且不与 `punctuation_mismatch` 重复误报），全面接入 `KNOWN_QA_CODES`、`qa-ignore` 白名单、Web 整书质检筛选与 TUI 质检标签。
  - **TUI「4 人工译稿」三端对齐（[human.rs](crates/ziyuan-tui/src/human.rs)）**：在「人工译稿」页签新增只读 `g` 键「原文术语速查」（按当前段原文自动匹配本地资料草稿与已批准上下文，无命中时回退展示前 15 条项目词条）与 `Q` 键「整书确定性 QA 跳转列表」（`↑/↓`/`k/j` 选择、回车 `Enter` 直跳对应块与段落编辑、`Esc` 关闭），补充端到端 TUI 测试。
  - **后端七个超大业务单文件无损模块化拆分**：全部拆为职责单一且每文件不超过 760 行的子模块（对外公共 API、CLI／Web 契约、事件簿格式与 `unsafe_code = "forbid"` 边界零变动）：
    - `ziyuan-storage`：`codec.rs` -> `codec.rs`＋`codec/{encode,decode,tests}.rs`；`workspace.rs` -> `workspace.rs`＋`workspace/{guard,tests,recovery_tests}.rs`；`recovery.rs` -> `recovery.rs`＋`recovery/{validation,tests,v2_tests}.rs`。
    - `ziyuan-sandbox-windows`：`windows.rs` -> `windows.rs`＋`windows/{profile,stdio,tests}.rs`（连同既有 `{acl,door,env}.rs`，全部私有 FFI 仍封装于 `windows/` 模块树内）。
    - `ziyuan-app`：`edicts.rs` -> `edicts.rs`＋`edicts/{apply,revert,tests}.rs`。
    - `ziyuan-cli`：`translation_commands.rs` -> `translation_commands.rs`＋`translation_commands/{batch,materials,tests}.rs`。
    - `ziyuan-runtime`：`mcp.rs` -> `mcp.rs`＋`mcp/{client,tests}.rs`。
- 登记次版本 `1.52.0`（序号 91，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[体系结构](docs/architecture.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.52.0 验收记录](docs/acceptance/1.52.0.md)。

## 1.51.0 — 2026-12-13

- **Web「奉天门」深度模块化瘦身与「宋韵五境」实机浏览器巡检润色（零新增事件与玉玺代码）**：
  - **独立公开主题样式表 `/theme.css`（[theme.css](crates/ziyuan-web/src/theme.css)）**：将 [index.html](crates/ziyuan-web/src/index.html) 内嵌的 1,358 行「宋韵五境」与「宋刻乌丝栏」CSS 抽离为独立内嵌静态样式表并经公开路由 `GET /theme.css`（`text/css; charset=utf-8`，`Cache-Control: no-cache`）提供，确保未登录遮罩与登录页首屏即具完整古典视觉与字距体系。
  - **8 个前端纯 DOM ES 模块抽离与单测全覆盖**：将 `neo-panel.mjs` 的数据汇总与主题配置拆入 [neo-summary.mjs](crates/ziyuan-web/src/neo-summary.mjs)；并从 `index.html` 抽离华盖／文华／武英／起居渲染 [court-halls.mjs](crates/ziyuan-web/src/court-halls.mjs)、全部表单与按钮委派 [court-actions.mjs](crates/ziyuan-web/src/court-actions.mjs)、SSE 实时推送与工具轨迹 [court-events.mjs](crates/ziyuan-web/src/court-events.mjs)、译文记忆与显式参考外发控制 [memory-references.mjs](crates/ziyuan-web/src/memory-references.mjs)、本地资料工具栏与块级协作 [materials-panel.mjs](crates/ziyuan-web/src/materials-panel.mjs)、译书工作台渲染与新建项目弹窗 [text-render.mjs](crates/ziyuan-web/src/text-render.mjs) 以及译书子面板桥接 [text-bridges.mjs](crates/ziyuan-web/src/text-bridges.mjs)。全部新增模块严守纯 DOM API（`createElement` / `textContent`，禁止 HTML 字符串拼接），`index.html` 由 5,239 行压至 **1,979 行**（缩减 62.2%），配齐同名 `*.test.mjs` 与 `index.html` 顶层 VM 启动及桥接标识符防回归单测（`node --test` 增至 **196** 条）。
  - **实机浏览器「宋韵五境」巡检与细节修缮**：于本地临时演示工作区启动 `ziyuan serve` 实机浏览器巡检五境（汝窑天青、墨分五色、青绿山水、宣和缃帙、玄夜秉烛）与宋刻乌丝栏、垂拱枢机、脉案自检浮层、`Ctrl+K` 指令面板及翰林院译书工作台，捕获并修复经典脚本启动顺序与 `statusLabel` 桥接缺失、将未登录前的 `ensureCourtOverlays()` 延迟至鉴权通过后避免多余 `401`、调和「玄夜秉烛」暗色模式下译书工作区与资料页签激活态（改用语义变量暗色浮起高亮而非刺眼浅底）、收紧文华殿百官表单元格留白、修正暗色模式下 `.neo-swatch` 边框变量及空人物时临时关联下拉框单行紧凑高度。
- 登记次版本 `1.51.0`（序号 90，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.51.0 验收记录](docs/acceptance/1.51.0.md)。

## 1.50.0 — 2026-12-13

- **工部编程 Agent 混合代码检索、批量只读上下文、多语种符号扩展与优先级感知上下文裁剪（零新增事件与玉玺代码）**：
  - **离线混合代码检索工具 `rank_code`（随 `Capability::SearchCode` 授予，[ranked.rs](crates/ziyuan-runtime/src/tools/ranked.rs)）**：零外部依赖、零网络调用，在玉玺范围、禁区（`.ziyuan`/`.git`/`.jj`/`.env*`）与暂存视图约束下，结合 `.ziyuan/index/symbols-v1.json` 增量符号表、路径词、轻量词干与 BM25 词法相关性进行排序定位（可执行代码实现优先于同名说明文档，长复合标识符按概念词项防单段噪声误报，默认尊重根 `.gitignore` 且支持 `respect_gitignore: false` 显式关闭）；新增离线对比评测示例 [code_search_r1.rs](crates/ziyuan-runtime/examples/code_search_r1.rs)（同基准 `fixtures/code-search-v1.json` 下 `macro_recall_at_5` 由 R0 的 `0.818` 升至 `0.909`，`natural_english` 首命中 `src/auth.rs:1` 且 `gitignored_file` 零误报）。
  - **批量只读文件工具 `read_files` 与只读归属工具 `vcs_blame`（随 `Capability::ReadFile` 授予）**：新增 [batch_read.rs](crates/ziyuan-runtime/src/tools/batch_read.rs)，支持单轮合并读取最多 12 个文件或行窗口（共享 64 KiB 总预算、支持顶层或单项 `line_numbers`、暂存优先，先对全部路径执行玉玺与禁区预检、任一越界整批失败关闭）；[vcs.rs](crates/ziyuan-runtime/src/tools/vcs.rs) 新增 `vcs_blame`（支持 `jj file annotate` 与 `git -c color.ui=never blame`，严格限制单文件与 200 行单次跨度上限、校验 `rev` 严防注入，并将单测拆入 [vcs/tests.rs](crates/ziyuan-runtime/src/tools/vcs/tests.rs)）。
  - **SQL / YAML / Shell / CSS 轻量符号大纲扩展**：新增 [symbols/scripts_style.rs](crates/ziyuan-runtime/src/tools/symbols/scripts_style.rs)，将 `file_outline` / `find_symbols` / `find_references` / `symbol_impact` 的零外部依赖词法提取扩展至 `.sql`（表／视图／函数／过程／触发器／索引）、`.yml`/`.yaml`（顶层与二级映射节，跳过块标量与注释）、`.sh`/`.bash`/`.zsh`/`.ps1`（函数与导出变量）以及 `.css`/`.scss`（`@media`/`@keyframes`/`@layer`、`@mixin`/`@function`、自定义属性 `--*` 与顶层选择器），全部复用既有符号类别以保持 `.ziyuan/index/symbols-v1.json` 100% 兼容。
  - **优先级感知的旧工具输出节略（[compaction.rs](crates/ziyuan-runtime/src/agent_loop/compaction.rs)）**：`abridge` 升级为三档优先级压缩——当上下文接近上限时，优先压缩可随时重读的大段只读输出（`read_file`/`read_files`/`list_files`/`vcs_log`/`vcs_blame`），其次压缩检索与结构输出，最后才触碰高价值验功与暂存／错误现场（`run_tests`/`staged_diff`/写工具/`tool error:`，迫不得已压缩时保留前 600 字）；`summarize_tool_args` 与二阶段压缩摘要同步覆盖 `read_files` 与 `rank_code`。
- 登记次版本 `1.50.0`（序号 89，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [README](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.50.0 验收记录](docs/acceptance/1.50.0.md)。

## 1.49.1 — 2026-12-04

- **Windows 原生号舍 AppContainer 配置与临时目录清理瞬态共享冲突退避重试（零新增事件与玉玺代码）**：
  - **修复 `DeleteAppContainerProfile` 进程终止后瞬态 `HRESULT 0x80070020`（`ERROR_SHARING_VIOLATION`）竞态**：[windows.rs](crates/ziyuan-sandbox-windows/src/windows.rs) 在 `Profile::cleanup` 中新增 `cleanup_profile_with_retries`，仅对 Windows 瞬态清理错误（`0x80070020` 共享冲突、`0x80070005` 拒绝访问、`0x80070021` 锁冲突、`0x80070091` 目录非空）及删除后目录异步延迟消失执行有界退避重试（`20–250ms`，最多 8 次、总上限约 1.2s；正常首次成功零额外开销，非瞬态错误或首次 `0x80070002` 立即失败），并在显式清理耗尽重试后避免 `Drop` 重复阻塞重试。
  - **号舍临时目录清理同步重试与单元测试**：为 `temp_dir` / `home_dir` / `appdata_dir` 的 `fs::remove_dir_all` 新增 `remove_dir_all_with_retry`（同样仅针对瞬态共享／目录非空错误有界退避），并在 `ziyuan-sandbox-windows` 补充 3 条单元测试覆盖瞬态恢复、部分删除后的 `NOT_FOUND` 判定与非瞬态快速失败。
- 登记修订版本 `1.49.1`（序号 88，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[稳定性约定](docs/stability.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.49.1 验收记录](docs/acceptance/1.49.1.md)。

## 1.49.0 — 2026-12-03

- **工部编程 Agent 下一档升级、TUI「紫禁城」三端对齐与前后端剩余超大文件模块化拆分（零新增事件与玉玺代码）**：
  - **`staged_diff` 统计模式与 `search_code` 排除通配符**：[staged.rs](crates/ziyuan-runtime/src/tools/staged.rs) 为只读工具 `staged_diff` 新增可选布尔参数 `stat_only`（为 `true` 时输出紧凑的各文件改写类型、段数与 `+新增 -删除` 行数汇总，省略或 `false` 时与既有统一 diff 输出逐字节一致，[agent_loop.rs](crates/ziyuan-runtime/src/agent_loop.rs) 同步在实时轨迹中注明 `（仅统计）`）；[read.rs](crates/ziyuan-runtime/src/tools/read.rs) 为 `search_code` 新增可选参数 `exclude_glob`（可排除测试目录、文档或生成物路径，省略时行为与输出不变）。
  - **Java / C# / TOML 轻量符号提取与 `cargo nextest` / `biome` / `golangci-lint` 诊断摘录**：新增 [symbols/jvm_config.rs](crates/ziyuan-runtime/src/tools/symbols/jvm_config.rs)，将 `file_outline` / `find_symbols` / `find_references` / `symbol_impact` 的无外部依赖词法符号大纲扩展至 Java（`.java`）、C#（`.cs`）与 TOML（`.toml` 配置节），并保持 `.ziyuan/index/symbols-v1.json` 缓存结构完全兼容；将 `tools/failures.rs` 拆分为 [failures.rs](crates/ziyuan-runtime/src/tools/failures.rs) 与 [failures/diagnostics.rs](crates/ziyuan-runtime/src/tools/failures/diagnostics.rs)、[failures/tests.rs](crates/ziyuan-runtime/src/tools/failures/tests.rs)，新增 `cargo nextest` 失败名单与 STDERR 摘录及 `biome`、`golangci-lint` 结构化诊断解析（测试成败仍只看退出码）。
  - **打回修订／中断续办自动附带前次失败测试提醒**：[revise.rs](crates/ziyuan-app/src/revise.rs) 与 [resume_failed.rs](crates/ziyuan-app/src/resume_failed.rs) 在前次工部或中断诏令最近一次 `run_tests` 未通过时，自动以隔离围栏附带验功失败提醒（仅据事件簿 `ToolInvoked` 成败状态，绝不回显原始命令参数或密文）。
  - **TUI「紫禁城」三端对齐（`M` 脉案自检与 `B` 译书四阶段度支／QA 忽略汇总）**：[ziyuan-tui](crates/ziyuan-tui/src/lib.rs) 新增全局 `M` 键打开严格只读的「脉案自检」弹窗（复用 `ziyuan_app::diagnose_workspace`，按 `r` 刷新、其他键关闭，绝不创建 `.ziyuan/` 或回显密文）；`B` 键「翰林院译书概览」同步展示各项目的 QA 忽略计数与四阶段关联诏令／token 度支小计（复用 `Session::translation_usage`）。
  - **前后端剩余超大单文件全面模块化拆分**：从 [index.html](crates/ziyuan-web/src/index.html) 抽离奉天殿诏令卡片、逐段 diff 审阅与御定排程模块 `/assets/court-edicts.mjs`（附 `court-edicts.test.mjs`，全仓前端单测增至 183 条）；将 `ziyuan-tui` 的 `input.rs` 与 `render.rs` 拆分为 `input.rs`＋`input/modals.rs` 及 `render.rs`＋`render/{tabs,modals}.rs`；将 `ziyuan-cli` 的 `args.rs` 与 `commands.rs` 拆分为 `args.rs`＋`args/{edict,scheduled_tests}.rs` 及 `commands.rs`＋`commands/execution.rs`；将 `ziyuan-app` 的 `translation/draft.rs` 与 `translation/verification.rs` 拆分为 `draft.rs`＋`draft/admission.rs` 及 `verification.rs`＋`verification/{qa,tests}.rs`（对外 CLI／Web／Rust 契约与事件簿格式零变动）。
- 登记次版本 `1.49.0`（序号 87，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [README](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.49.0 验收记录](docs/acceptance/1.49.0.md)。

## 1.48.0 — 2026-12-03

- **翰林院译书深耕（原文专名点标速查、跨卷结构化资料包、通读就地记待查）与 Web 前端第一波瘦身（零新增事件与玉玺代码）**：
  - **多卷长篇「结构化资料包」交换（`translation/materials/bundle.rs`）**：支持仅导出当前项目本地结构化资料草稿（人物、术语、称谓规则，绝不含译稿、上下文快照、凭据或朝廷事件簿），并在导入目标卷时提供只读预览与确认指纹校验（同源术语／同名人物去重合并译法与别名、自动重映射 `term_id`/`person_id` 与称谓规则引用、自动将目标卷不存在的章段范围／可用起点／原段词证重置为全书范围并显式告警），确认后仅合并入目标项目本地资料草稿（绝不自动批准生产上下文）。CLI 新增 `ziyuan text termbase export-bundle <项目ID> <文件.json>` 与 `import-bundle <项目ID> <文件.json> [--confirm <指纹>]`；Web 新增 `GET /api/text/{project}/materials/bundle`、`POST /api/text/{project}/materials/bundle/preview`（观政只读可用）与 `POST /api/text/{project}/materials/bundle/import`（观政返回 403）及「资料 → 交换备份」交互预览面板。
  - **手工译稿左栏「原文专名点标与一键插词」（`/assets/glossary-inline.mjs`）**：[human-editor.mjs](crates/ziyuan-web/src/human-editor.mjs) 对左栏原文中命中本项目资料的术语与人物自动添加宋韵点标（严守宋韵五境语义色变量，ASCII 词整词边界匹配、多字词最长优先、纯 DOM API 防 XSS）；点击即可就地展开速查浮卡查看读音、备注与允许译法，写模式下支持一键插入右侧人工译文光标处并自动维持既有注音／着重／粗斜体标记偏移，观政只读模式仅展示只读药丸标签。
  - **双语通读就地登记跨章待查（[continuity-reading.mjs](crates/ziyuan-web/src/continuity-reading.mjs)）**：通读状态栏同步汇报已准奏／待译段数汇总，每段新增「记为跨章待查」行内登记框（观政模式隐藏），通读发现前后矛盾时不必离开通读页即可关联当前块／段登记待查。
  - **Web `index.html` 第一波模块化抽离**：从 [index.html](crates/ziyuan-web/src/index.html) 无损抽离武英殿作品关注模块 `/assets/subscriptions-panel.mjs`、御笔札记模块 `/assets/notes-panel.mjs`（升级为纯 DOM API 渲染）与翰林院导入导出模块 `/assets/text-import-export.mjs`（全仓前端单测增至 180 条，[index.html](crates/ziyuan-web/src/index.html) 缩减逾 550 行）。
- 登记次版本 `1.48.0`（序号 86，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[翰林院译书指南](docs/novel-translation.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.48.0 验收记录](docs/acceptance/1.48.0.md)。

## 1.47.1 — 2026-11-27

- **同步写工具契约测试与都察院暂存回退验功失效判定（零新增事件与玉玺代码）**：
  - **写工具集合集成测试对齐**：更新 [reference_execution.rs](crates/ziyuan-cli/tests/reference_execution.rs) 中 `assert_writer_tools` 对 `Capability::WriteFile` 工具集合的精确断言，补入 `1.47.0` 随 `write_file` 授予的 `staged_diff` 与 `revert_staged`，修复常规 CI 集成测试失败。
  - **都察院验功失效判定覆盖 `revert_staged`**：[censorate.rs](crates/ziyuan-app/src/censorate.rs) 将 `revert_staged` 纳入 `is_write_tool`（在 `run_tests` 之后调用 `revert_staged` 会改动暂存区，先前测试通过记录即失效须重验；只读 `staged_diff` 不影响验功有效性），并同步补齐都察院系统提示与单测。
- 登记修订版本 `1.47.1`（序号 85，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；验收见 [1.47.1 验收记录](docs/acceptance/1.47.1.md)。

## 1.47.0 — 2026-11-27

- **工部编程 Agent 工具与循环优化及运行时／Web 超大单文件模块化拆分（零新增事件与玉玺代码）**：
  - **`staged_diff` 与 `revert_staged` 暂存闭环工具（随 `Capability::WriteFile` 授予，`tools/staged.rs`）**：新增只读工具 `staged_diff`（可与只读工具并发执行，按 `FileChange::hunks` 输出带 `[第 N 段]` 与 `+add -del` 汇总的统一 diff，支持按授权文件或子目录过滤，上限 32 KiB），弥补 `vcs_diff` 仅检视磁盘工作树、不含内存暂存区的空白；新增有界回退工具 `revert_staged`（支持单文件 `path` 或 `all: true` 清空暂存，立即还原至磁盘原文基线供 `read_file` / `run_tests` 重试），严格校验玉玺范围与禁区。
  - **`replace_text` 的 CRLF 行尾自适应精确匹配**：当目标文件使用 `\r\n` 行尾而模型传入 `\n` 多行片段且字面匹配为 0 处时，自动按 `\r\n` 精确唯一匹配并将替换文本归一化为 `\r\n` 写入暂存（出现多处仍照常报错列出歧义行号，范围外匹配诊断同步适配 CRLF），避免 Windows／批处理文件替换失败或混入混合行尾。
  - **`read_file` 可选 `line_numbers` 与 `agent_loop` 轨迹／压缩增强**：`read_file` 新增向后兼容的可选布尔参数 `line_numbers`（默认 `false` 输出字节完全不变；为 `true` 时在每行前附对齐的 `行号 | `，便于直接锚定 `replace_text` 的 `start_line`/`end_line` 与回奏引用）；`summarize_tool_args` 补齐 `read_file` 的 `offset`/`lines`/`end_line` 行号区间、批量 `replace_text` 处数及 `staged_diff`/`revert_staged` 实时定位摘要；`build_turn_digest` 在二阶段历史压缩中同步记录 `revert_staged` 回退状态与 `staged_diff` 足迹；Web 工具轨迹 `.ok` 配色统一改用宋韵五境 `--ok` 语义变量。
  - **运行时与 Web 超大单文件工程化拆分**：将 `crates/ziyuan-runtime/src/agent_loop.rs`（原 2369 行）拆分为 `agent_loop.rs` 与 `agent_loop/{compaction,tests}.rs`；将 `crates/ziyuan-runtime/src/tools/temp_cleanup.rs`（原 2718 行）拆分为 `temp_cleanup.rs` 与 `temp_cleanup/{sweep,tests}.rs`；将 `crates/ziyuan-runtime/src/tools/symbols.rs`（原 1733 行）拆分为 `symbols.rs` 与 `symbols/{rust_jsts,other_langs,tests}.rs`；将暂存自审与回退独立为 `tools/staged.rs`；从 `crates/ziyuan-web/src/index.html` 抽离全局浮层与垂拱枢机桥接模块 `/assets/court-overlays.mjs`（附 `court-overlays.test.mjs` 单测，全仓前端单测增至 170 条）。
- 登记次版本 `1.47.0`（序号 84，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [README](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.47.0 验收记录](docs/acceptance/1.47.0.md)。

## 1.46.0 — 2026-11-27

- **译文记忆增量建库复用、翰林院度支账本、候选术语交互审定与前后端巨型模块拆分（零新增事件与玉玺代码）**：
  - **译文记忆增量向量复用（`ziyuan-app::memory`）**：`Session::memory_build` 在每次重新核对全部有效定稿资格与水位的前提下，当模型签名（`provider / model / revision / dim / metric`）一致且定稿段落的 `identity`、原文及 `input_sha256` 未变时直接复用现有缓存向量，仅对新增或改动的段落调用嵌入提供方（空库或全量命中缓存时仍执行一次空输入核验以拦截未配置或未授权提供方，已授权远程提供方不触网；切换模型签名或遇到坏缓存时自动回退全量重算并修复索引），确定性提供方下生成的 `index.json` 与全量新建逐字节一致；`MemoryBuild`、CLI `ziyuan text memory build [--json]` 与 Web `POST /api/text/{project}/memory/build` 同步增补 `reused` 与 `embedded` 计数。
  - **翰林院单项目四阶段度支账本（`GET /api/text/{project}/usage` + `/assets/project-usage.mjs`）**：Web 新增只读接口 `GET /api/text/{project}/usage`（观政可读，未建朝时平滑返回 `founded: false` 与四阶段空小计），并在「翰林院 → 通读交稿」（「资料」工具栏附直达入口）与「垂拱枢机 → 译林枢机」接入宋韵五境全主题自适应的「译书度支账本」，按初译、忠实审校、文风审校、修订四阶段展示已记录 token、缓存命中、分币种参考估价、关联诏令逐件明细（支持一键跳往奉天殿诏令或翰林院译块）与非账单边界说明；未报告用量显式标为未知，绝不填零。
  - **候选术语交互审定台与一键收入草稿**：`GET/POST /api/text/{project}/blocks/{block}/term-proposals` 支持观政只读预览（`GET`，不写盘）与写用户提取落盘（`POST`，补入法／俄／西／意语双角引号 `«…»` 识别）；`materials-collab.mjs` 将「资料 → 提取候选术语到 proposals」升级为宋韵候选术语审定台，支持按段落一键定位、智能预选分类、单条或批量填写认可译法并经 `POST /api/text/{project}/materials/quick-add` 收入本地暂定草稿（绝不自动进入生产上下文）。
  - **前后端巨型模块拆分与根仓库约定同步**：将 `crates/ziyuan-web/src/text.rs`（原 2042 行）拆分为 `text.rs` 与 `text/{qa_verify,export_import,memory_refs,human_versions}.rs`；将 `crates/ziyuan-cli/src/text_commands.rs`（原 2333 行）拆分为 `text_commands.rs` 与 `text_commands/{parse,recovery}.rs`；从 `index.html` 抽出 `text-versions.mjs`、`verification-panel.mjs` 与 `materials-collab.mjs`（连同 `project-usage.mjs` 新增 14 条 Node 单测）；新增根仓库 `AGENTS.md`、规范化 Windows 启动批处理 CRLF 行尾，并同步 `README.md`、`docs/novel-translation.md` 与 `docs/stability.md` 的八语种说明。
- 登记次版本 `1.46.0`（序号 83，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[翰林院译书指南](docs/novel-translation.md)、[译文记忆与参考选用](docs/memory.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.46.0 验收记录](docs/acceptance/1.46.0.md)。

## 1.45.1 — 2026-11-23

- **六殿居中阅读布局、手工双语译稿框严格对齐、多语种（含俄／西／意语）全链路对齐与青空文库注音解析修复（零新增事件与玉玺代码）**：
  - **六殿与单栏模块居中阅读布局**：[index.html](crates/ziyuan-web/src/index.html) 将 `.hall`（`max-width: 1400px`）、`.card.narrow`（华盖殿·朝堂，放宽至 `960px`）与 `.card.history`（起居注·事件簿，`1120px`）均改为 `margin-inline: auto` 水平居中，消除宽屏及单栏殿阁贴左导致的右侧大片留白，并与「垂拱枢机」模式视觉统一。
  - **人工双语译稿框彻底等高对齐**：[human-editor.mjs](crates/ziyuan-web/src/human-editor.mjs) 与 [index.html](crates/ziyuan-web/src/index.html) 将 `.human-mark-tools` 与 `.human-tm-suggest` 拆入 Grid 第二行 `.human-target-extras`，彻底去掉 `34px` 硬编码底距，确保原文框与译文框在译文记忆面板展开、工具栏换行、只读模式与窄屏单列下均严格顶底对齐。
  - **多语种全链路同步与「X语」用语规范**：后端 `SUPPORTED_SOURCE_LANGUAGES`（[model.rs](crates/ziyuan-app/src/text_project/model.rs)、[store.rs](crates/ziyuan-app/src/text_project/store.rs)、[text.rs](crates/ziyuan-web/src/text.rs)、[text_commands.rs](crates/ziyuan-cli/src/text_commands.rs)）补齐俄语（`ru`）、西班牙语（`es`）与意大利语（`it`）；[encoding.rs](crates/ziyuan-app/src/text_project/encoding.rs)、[import-decoder.mjs](crates/ziyuan-web/src/import-decoder.mjs) 与 [continuity.mjs](crates/ziyuan-web/src/continuity.mjs) 同步支持西语／意语 Windows-1252 旧编码；[verification.rs](crates/ziyuan-app/src/translation/verification.rs) 补全俄语西里尔字符与西／意语变音词源语残留检测；前端导入区新增默认沿用项目语种的解码语言覆盖与即时重解码，全界面语种称谓统一为「日语／英语／韩语／法语／德语／俄语／西班牙语／意大利语」。
  - **青空文库（Aozora Bunko）导入边界修复**：[document.rs](crates/ziyuan-app/src/text_project/document.rs) 的隐式注音基底补入 `ヶ / ヵ / 〆 / 〇`，新增按深度配对跳过嵌套 `［＃…］` 批注以避免批注内 `《…》` 误报，并阻止普通竖线 `｜` / `|` 跨句或带前导空白时贪婪误吞后方注音；同时完整保留既有 v1 项目清单的警告字节区间与文案兼容性。
- 登记修订版本 `1.45.1`（序号 82，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步补齐 [README](README.md)、[翰林院译书指南](docs/novel-translation.md)、[稳定性约定](docs/stability.md)，以及 `ziyuan --help` 与终端译书概览中的原文语种列表；验收见 [1.45.1 验收记录](docs/acceptance/1.45.1.md)。

## 1.45.0 — 2026-11-22

- **奉天门宋韵五境 UI 升级（含「宣和缃帙」与「玄夜秉烛」夜间模式）、「垂拱枢机 · 御前听政台」全局模式与人工译稿一键准奏／定稿（零新增事件与玉玺代码）**：
  - **宋韵五境设色与宋刻乌丝栏版式**：在完整保留古风朝廷与翰林院文本画风的基础上，统一调和暖宣纸色温，新增第四款宋代秘阁藏书淡雅主题「**宣和缃帙**」（`[data-theme="xiangzhi"]`，熟宣暖白配紫檀沉香）与第五款夜间护眼主题「**玄夜秉烛**」（`[data-theme="ye"]`，明代磁青乌金笺与松烟墨底配素绢暖白字与粉青烛影，`color-scheme: dark`，同步适配 `git-delta` 深色高亮）；页首新增空心朱文小印、单行紧致排布与可开关的「**宋刻乌丝栏**」双线书卷装帧及「疏朗卷轴 / 紧凑奏折」行距偏好。
  - **「垂拱枢机 · 御前听政台」全局模式开关（`/assets/neo-panel.mjs`）**：页首提供独立「**垂拱枢机**」拨动开关（`label.pivotal-switch`＋待理会徽章，亦支持 `Alt+N` 与 `Ctrl+K` 切换），拨开即收起左厢六殿展开全幅听政台，拨回即退回传统六殿分理；内设四柱水牌与「**垂拱总览**（御案急递就地批红／票拟／评定、六部当值路线、六殿巡幸罗盘）、**军机速诏**（六道六部诏令锦囊与拟诏台）、**译林枢机**（读取服务端真实 `statuses` 展示整书进度条与章卷牙牌直达）、**雅集与朝纲**（宋韵五境色卡诗笺、乌丝栏／行距开关与三代官制规制笺卡）」四司模式，配 5 条 Node 单测与 Rust 契约测试。
  - **译稿手工编辑器「一键保存并准奏 / 一键保存并定稿」**：`human-editor.mjs` 新增金色按钮「一键保存并准奏」「一键保存并定稿」及 `Ctrl+Enter`／`Cmd+Enter` 快捷键，要求本组全段非空后顺次复用既有服务端 `draft → submit → approve [→ finalize]` 接口（遇错即停、绝不跳过准奏，观政只读隐藏），配 Node 回归单测。
  - **文档与全套 Web 截图刷新**：刷新 [奉天门首屏](docs/images/web-overview.png)、[华盖殿朝堂](docs/images/web-court.png)、[观政只读](docs/images/web-viewer.png)、[翰林院译稿](docs/images/web-text-translation.png)、[垂拱枢机总览](docs/images/web-neo-overview.png)、[宣和缃帙主题](docs/images/web-neo-xiangzhi-theme.png) 与新增 [玄夜秉烛夜间模式](docs/images/web-neo-ye-theme.png) 共 7 张真实浏览器截图，同步更新 [README](README.md)、[使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[体系结构](docs/architecture.md) 与 [稳定性约定](docs/stability.md)。
- 登记次版本 `1.45.0`（序号 81，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.45.0 验收记录](docs/acceptance/1.45.0.md)。

## 1.44.0 — 2026-11-22

- **`ziyuan doctor` 只读环境自检、翰林院 QA 误报白名单与连续巡检、译稿一键收术语及 `ziyuan-llm` 拆分（零新增事件与玉玺代码）**：
  - **`ziyuan doctor` 与 Web `GET /api/doctor` 纯只读自检**：`ziyuan-runtime::haoshe` 新增 `probe_status()` 探针，`ziyuan-app` 新增 `doctor` 模块（`diagnose_workspace` / `format_doctor_report`），一次核查 `.ziyuan/court.log` 完整性与最低可读版本、符号索引缓存、默认模型环境变量就绪态、`.ziyuan/models.json` 合法性（256 KiB／符号链接／明文密钥字段拦截与各官职路由校验）、号舍沙箱与 `ZIYUAN_SANDBOX*`／`ZIYUAN_TEST_COMMANDS`、`jj`/`git` 及译书项目与记忆配置；严格零副作用（绝不创建 `.ziyuan/`）且绝不回显任何密文值。CLI 新增 `ziyuan doctor [--json]`（含补全与帮助）；Web 新增 `GET /api/doctor`（观政可读）、独立模块 `/assets/doctor-panel.mjs`（2 条 Node 单测）与 `Ctrl+K` 命令面板「环境与配置自检」弹窗。
  - **翰林院 QA 误报白名单与连续巡检栏**：`ziyuan-app::translation::verification` 新增 `QaIgnore` / `KNOWN_QA_CODES` 与每项目 `qa-ignores.json`（不落朝廷事件簿，不影响定稿门控），单块 `qa()` 与整书 `project_qa_report()` 均 O(N) 过滤已忽略项并在汇总中报告 `ignored_issues` 与 `ignores`。CLI 新增 `ziyuan text qa-ignore <项目ID> [<块ID> <段号|-> <问题码> [--note <说明>] [--remove]] [--json]`；Web 新增 `GET/POST /api/text/{project}/qa-ignores`（观政可读、写回 403），`project-qa.mjs` 新增「已忽略 N」徽章、单条「标记忽略」、折叠「恢复检查」列表及译稿页「QA 连续巡检栏」（`createQaNavigator`，支持 `Alt+[` / `Alt+]` 跨块跳转与一键忽略）。
  - **译稿页一键「收术语 / 收人物」**：`ziyuan-app::translation::materials` 新增 `Translations::quick_add_material`（`QuickMaterialInput` / `QuickMaterialReceipt`），同源词／姓名自动合并允许译法或别名，仅写入本地资料草稿（`material-draft.json`），绝不自动批准上下文或改写译稿；Web 新增 `POST /api/text/{project}/materials/quick-add`（观政 403）、独立模块 `/assets/quick-glossary.mjs`（3 条 Node 单测）及手工翻译工具栏「收术语 / 收人物」弹窗（自动捕获当前选中文本，不影响草稿脏状态）。
  - **`ziyuan-llm` 模块化拆分与一页命令速查表**：将原 2420 行 `crates/ziyuan-llm/src/lib.rs` 拆分为 `lib.rs`（639 行：配置、路由目录与参考计价）、`openai.rs`（656 行：`OpenAiCompatible` 流式与提示词缓存）与 `tests.rs`（1141 行：全量单测），零公开 API 与行为变更；在 [使用指南](docs/guide.md) 增补 `ziyuan doctor` 与一页 CLI／Web／TUI 命令及快捷键速查表。
- 登记次版本 `1.44.0`（序号 80，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[使用指南](docs/guide.md)、[翰林院译书指南](docs/novel-translation.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.44.0 验收记录](docs/acceptance/1.44.0.md)。

## 1.43.0 — 2026-11-22

- **整书 QA 引擎 O(N) 化、`tools.rs` 模块化拆分、Web 质检模块抽出与 TUI 交互补齐（零新增事件与玉玺代码）**：
  - **整书质检引擎 O(N) 化**：`ziyuan-app::translation::verification` 抽出内部 `Translations::qa_block`，单块 `qa()` 仅加载一次项目上下文、术语允许集与译块（消除 3 次重复读 `project.json`、无用 `zhupi` 读取与 4 次无用 SHA-256 哈希）；整书 `project_qa_report()` 全书仅加载一次上下文与术语集并复用已解析译块生成 `target_excerpt`，将磁盘读写与 JSON 解析收敛为 O(N)，单测校验与逐块 `qa()` 结果完全一致。
  - **`ziyuan-runtime::tools` 模块化拆分**：将原 4863 行 `tools.rs` 拆分为入口编排 `tools.rs`（915 行）与 5 个高内聚子模块 `tools/{read,code_nav,edit,exec,tests}.rs`，零公开 API 变更、零行为变更，工作区维持 `unsafe_code = "forbid"`。
  - **Web 质检前端模块抽出与 CI 单测全覆盖**：从 `ziyuan-web/src/index.html` 抽出独立 ES 模块 `project-qa.mjs`（配 3 条 Node 单测覆盖摘要徽章、筛选、纯 `textContent` 防 XSS、定位编辑回调与切项目丢弃过期响应），经鉴权 `/assets/project-qa.mjs` 懒加载；`.github/workflows/ci.yml` 切换为 `node --test crates/ziyuan-web/src/*.test.mjs`，把 `import-decoder`、`command-palette` 与 `project-qa` 等全部 140 条前端单测纳入 CI。
  - **TUI 诏令筛选与译书概览 QA 汇总**：`ziyuan-tui` 诏令页新增纯视图层 `/` 实时多词筛选（匹配 `#ID`、部门、状态标签与诏令正文，`Esc` 清空）；`B` 译书项目概览接入 O(N) `project_qa_report` 展示每本书的确定性 QA 问题总数、涉及块数与前 3 类高频问题中文标签。
- 登记次版本 `1.43.0`（序号 79，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [体系结构](docs/architecture.md)、[使用指南](docs/guide.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.43.0 验收记录](docs/acceptance/1.43.0.md)。

## 1.42.0 — 2026-11-22

- **翰林院整书级批量 QA 仪表盘与段旁实时译文记忆推荐（纯只读，零新增事件与玉玺代码）**：
  - **整书级批量确定性 QA 报告**：`ziyuan-app::translation::verification` 新增 `Translations::project_qa_report` 及 `ProjectQaReport`／`ProjectQaSummary`／`ProjectQaBlockSummary`／`ProjectQaIssue`，一次性汇总全书各块的漏段、空译、数字不一致、源语字符残留、标点异常与术语不一致，并按问题类型计数与附带原文／译文短摘录；未译块单独统计为 `untranslated_blocks`，不把 `no_translation` 混入已译块的问题明细；已建朝时同步附带各块状态与已定稿计数。
  - **CLI 与 Web 整书质检总览**：CLI 新增 `ziyuan text qa-report <项目ID> [--json]`（含 bash/zsh/fish 补全）；Web 新增只读接口 `GET /api/text/{project}/qa-report`（观政可读、零落盘）与「通读交稿 → 整书质检总览」面板（支持摘要徽章、按问题类型一键筛选，以及「定位编辑」一键跳回「译稿」页签并直达原段落输入框；「资料」工具栏同步提供直达按钮）。
  - **段旁实时译文记忆推荐（严格只读）**：`ziyuan-app::translation::tm` 新增 `Translations::suggest_tm_for_paragraph`、`score_tm_similarity`（确定性 Unicode 字符双元组 Dice＋子串分值）与 `merge_tm_suggestions`；Web 新增只读接口 `GET /api/text/{project}/blocks/{block}/tm-suggest?paragraph=<段号>&limit=<1..=10>`（观政可读，严格拒绝额外参数以防跨项目扩权，融合本地 `tm.json` 与当前项目已建定稿 `ziyuan-memory`，未建向量索引时平滑降级为仅返回本地记忆并自动排除当前段自身）；`human-editor.mjs` 在聚焦段落时实时展示只读参考卡（支持手动「复制参考」、单调请求令牌防乱序覆盖与纯 `textContent` 防 XSS，绝不自动覆盖译文或触碰草稿脏状态）。
- 登记次版本 `1.42.0`（序号 78，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [翰林院译书指南](docs/novel-translation.md)、[使用指南](docs/guide.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.42.0 验收记录](docs/acceptance/1.42.0.md)。

## 1.41.0 — 2026-11-22

- **辅助编程 Tier 5（符号影响面、多语言静态诊断与中断诏令一键续办，零新增事件与玉玺代码）**：
  - **`symbol_impact` 影响面聚合工具**：`ziyuan-runtime::tools` 随 `Capability::SearchCode` 新增只读工具 `symbol_impact`（不新增玉玺代码），一次返回目标符号的定义位置（带起止行号与签名）、按文件分组的调用／引用点（附去重上下文行 `context_lines` 0–3、`max_call_sites` 1–100，支持 `path`/`glob`/`kind` 过滤）与波及面汇总；跳过注释、字符串与更长标识符子串，暂存改动实时优先于磁盘并复用 `.ziyuan/index/symbols-v1.json` 增量符号索引与布隆过滤器；同步接入 `agent_loop` 长对话压缩探索摘要与 `ziyuan --help` 说明。
  - **Go／Python／JS 快速静态检查诊断摘录**：`ziyuan-runtime::tools::failures` 在 `rustc`/`tsc`/`mypy` 之外新增 `go build`/`go vet`、`ruff`（含 concise 与默认多行块格式）／`flake8`、`eslint`（`stylish` 错误优先、零错误时兜底警告）结构化编译与静态检查定位摘录；测试成败仍只看退出码。
  - **失败／中断诏令一键续办闭环（CLI + Web + TUI）**：`ziyuan-app` 新增 `resume_failed` 模块（`Session::issue_resume_failed`、`ResumeFailedDraft`、`can_resume_failed_task`、`draft_resume_failed`、`resume_failed_edict_text`），对失败或已撤销的非译书诏令沿用原部门与玉玺授权（绝不扩权，已删路径收拢至最近已存在父目录），在隔离围栏 `<前次中断现场 ...>` 中附带原诏令正文、失败／撤销原因与最近最多 10 次 `ToolInvoked` 足迹（仅工具名与成败，绝不带参数或密文）；打通 CLI `ziyuan edict --resume-failed <ID> [--scope <路径>]... [--queue] [--note <补充指示>] [补充指示]`（含 bash/zsh/fish 补全）、Web `POST /api/tasks/{id}/resume-failed`（观政只读 403）＋`/api/state` `resume_failed_draft` 可折叠续办卡片、TUI 诏令页 `C` 快捷键两栏续办弹窗。
- 登记次版本 `1.41.0`（序号 77，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.41.0 验收记录](docs/acceptance/1.41.0.md)。

## 1.40.0 — 2026-11-22

- **原生 Anthropic Messages API 与 Google Gemini API 适配（实验性）**：
  - `ziyuan-llm` 新增 `anthropic.rs`（原生 `/v1/messages`、`x-api-key` + `anthropic-version: 2023-06-01`、SSE `text_delta` / `thinking_delta` / `input_json_delta`、`tool_use` / `tool_result`、最多 3 处 `cache_control: {"type":"ephemeral"}` 断点与 `cache_read_input_tokens` / `cache_creation_input_tokens` 精确计账）与 `gemini.rs`（原生 `models/{model}:streamGenerateContent?alt=sse`、`x-goog-api-key` 请求头鉴权不入 URL、`systemInstruction`、`functionDeclarations` / `functionCall` / `functionResponse`、`thought` 推理捕获与 `cachedContentTokenCount`），支持 `ZIYUAN_LLM_PROVIDER=anthropic|gemini`。两项原生接口均经本地模拟 HTTP 服务单测覆盖，尚未以真实付费账号实测，在 [stability.md](docs/stability.md#实验性) 标为实验性。
- **异构多模型路由表（`.ziyuan/models.json`）与按部／按官职分派**：
  - `ziyuan-llm` 新增 `config.rs`（256 KiB／64 项上限、拒绝符号链接、严格禁止明文 `api_key`/`token`/`secret` 字段，仅存 `api_key_env` 环境变量名）与 `resolve_backend`；`Catalog` 按配置名将不同官职／部门异构路由至 OpenAI 兼容、Anthropic、Gemini 或 ChatGPT 订阅，缺环境变量时仅对调用该配置的官职报错而不波及其他官职。
  - `ziyuan-app` 新增 `Session::set_department_model`（单次提交原子设置整部尚书、侍郎、郎中）并修复 `estimate_cost` / `duzhi_report` / `duzhi_export` 多币种成本混算，按币种分别累计（如 `约 3.0000 USD + 9.0000 元`）；内置主流 Claude / GPT / Gemini 美元参考价与 `.ziyuan/models.json` 单项自定义单价。
  - CLI 新增 `ziyuan model list [--json]` 与 `ziyuan model --dept <部门> <模型|配置名|default>`；Web `POST /api/offices/model` 支持 `{ department, model }` 按部批量分派（观政只读 403），`/api/state` 暴露非机密 `model_profiles` 摘要供前端自动补全与「同部」一键设置。
- 登记次版本 `1.40.0`（序号 76，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.40.0 验收记录](docs/acceptance/1.40.0.md)。

## 1.39.0 — 2026-11-22

- **巨型单文件模块化拆分与工程还债（零行为变更、零新增事件与玉玺代码）**：
  - `ziyuan-sandbox-windows`：将原 2390 行私有 `windows.rs` 拆分为入口核心 `windows.rs`（Profile／PrivateDesktop／Job／执行流程，1433 行）与 3 个内聚子模块 `windows/acl.rs`（重解析点拒绝、目录按深度准入与长路径规范化，259 行）、`windows/door.rs`（全双工重叠 I/O 命名管道门吏与 `.NET BCL` 异步桥接，618 行）、`windows/env.rs`（命令行转义、私有环境构造、有界尾部读取与匿名管道，178 行）；根工作区维持 `unsafe_code = "forbid"`，公开安全 Rust API 与 16/16 原生 Windows 11 隔离测试完全不变。
  - `ziyuan-runtime`：将原 2091 行 `haoshe.rs` 中约 870 行 `#[cfg(windows)]` 号舍编排（工具链快照 staging、`run_shell_windows`、`spawn_stdio_windows`、`haoshe.write` fail-closed 校验与 `WINDOWS_RESERVED_ENV`）独立拆分至 `haoshe/windows.rs`，跨平台公开类型与重导出保持不变。
  - `ziyuan-web`：从 `index.html` 抽出 `import-decoder.mjs`（多语种严解码器，配 4 条 Node 单测）与 `command-palette.mjs`（`Ctrl+K`/`Cmd+K` 命令面板构造与中英文模糊过滤，配 3 条 Node 单测），纳入鉴权 `/assets/{name}` 动态加载（保留登录页内联经典脚本零回归）；同时修复 `index.html` 中 `<div id="cmd-palette">` 误置于 `<head>` 的 HTML5 嵌套错误。
- **稳定性约定补账与架构文档校准**：
  - 在 [稳定性约定](docs/stability.md) 补齐 `1.31.2`–`1.38.0` 全部已发布版本的兼容边界、零新增事件声明、`USAGE` 缓存列读取门槛与非冻结缓存清单（补入 `.ziyuan/index/symbols-v1.json`），同步更新 [体系结构](docs/architecture.md) 的 Windows 号舍模块布局说明。
- 登记次版本 `1.39.0`（序号 75，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [路线图](docs/roadmap.md)、[文档目录](docs/README.md) 与 [发布指南](docs/releasing.md)；验收见 [1.39.0 验收记录](docs/acceptance/1.39.0.md)。

## 1.38.0 — 2026-11-22

- **Windows 原生号舍 W3 零网络能力命名管道门吏（`ZIYUAN_SANDBOX_ALLOW` 与 MCP `haoshe.network: [...]`）**：
  - `ziyuan-sandbox-windows` 新增 `PipeDoorStream`（全双工重叠 I/O＋`try_clone`/`close_write`）、`DoorSpec`、`run_shell_sandboxed_with_door` 与 `spawn_stdio_sandboxed_with_door`：在宿主机先于子进程恢复创建命名管道（`\\.\pipe\ziyuan-door-…`），以保护 SDDL（`D:P(A;;GA;;;SY)(A;;GA;;;{user})(A;;GRGW;;;{app})S:(ML;;NW;;;LW)`）仅授本任务 AppContainer SID 读写权，并在同一 0 能力 AppContainer SID、同一 `PrivateDesktop` 与同一 `KILL_ON_JOB_CLOSE` Job Object 内拉起纯 `.NET BCL` 异步 TCP↔NamedPipe 桥接（无 cmdlet、无 `Add-Type`、随 Job 排空原子退出），注入 `HTTP_PROXY`／`HTTPS_PROXY`／`ALL_PROXY` 与 `ZIYUAN_HAOSHE_DOOR_PIPE`。容器维持 `TokenCapabilities == 0`、零 loopback 豁免、零防火墙／注册表／宿主 ACL 修改，直连宿主端口继续由 WFP 阻断，其他 AppContainer（不同 SID）对命名管道与桥接端口的访问均被拒绝。
  - `ziyuan-runtime::haoshe::proxy` 实现 `Duplex for PipeDoorStream` 与 `start_windows_door`，`haoshe::run_shell`（`run_tests`）与 `haoshe::spawn_stdio_windows`（长连接 stdio MCP）全面支持按域名白名单经门吏代理出站，并在结果注记中记录放行域名与门吏拦下的域名；`ziyuan --help` 同步更新 `ZIYUAN_SANDBOX_ALLOW` 说明。
- **Windows 原生号舍受控快照子目录可写（MCP `haoshe.write`）**：
  - `ziyuan-sandbox-windows` 的 `admit_directories` 按路径深度优先准入外层只读父目录再准入内层可写子目录，确保嵌套在只读项目快照内的可写子目录获得保护 `FA` DACL，而快照根目录与兄弟目录保持 `FRFX` 只读。
  - `ziyuan-runtime::haoshe::spawn_stdio_windows` 对 `haoshe.write` 执行严格 fail-closed 校验（拒绝空项、绝对路径／盘符／UNC、`~`、`.`/`..`、`.ziyuan`/`.git`/`.jj`/`.env*`/`target`/`node_modules` 及宿主重解析点／非目录路径），仅映射到任务私有只读快照内对应子目录；宿主项目目录零写入、零 ACL 修改。
  - 开放联网（`Network::Open`／MCP `"haoshe": true`）、宿主外部 `CARGO_TARGET_DIR` 与宿主家目录／越界 `haoshe.write` 继续显式返回 `SandboxUnavailable` 失败关闭。
- 登记次版本 `1.38.0`（序号 74，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [ADR-0001](docs/adr/0001-windows-sandbox.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[路线图](docs/roadmap.md) 与 [发布指南](docs/releasing.md)；验收见 [1.38.0 验收记录](docs/acceptance/1.38.0.md)。

## 1.37.0 — 2026-11-22

- **基于前件实录的只读「续问／追查」闭环（CLI + Web + TUI，零新事件类型）**：
  - `ziyuan-app` 新增 `follow_up` 模块（`Session::issue_follow_up`、`FollowUpDraft`、`can_follow_up_task`、`draft_follow_up`、`follow_up_edict_text`）：支持基于任意已结诏令（完成／失败／撤销）派生只读追查诏令，代码级剥离 `write_file`、`run_tests` 与外部 MCP 工具并保证授予 `read_file`＋`search_code`，将前件诏令、回奏摘要、变更文件列表与都察院意见包裹进 `<前件实录 ...>` 隔离边界。
  - CLI 新增 `ziyuan edict --follow-up <ID> [--dept <部门>] [--scope <路径>]... [--queue] <追问内容>` 及 bash／zsh／fish 补全；Web `/api/state` 附带 `follow_up_draft`、新增 `POST /api/tasks/{id}/follow-up`（仅限皇帝，观政只读回 403）及可折叠续问表单；TUI 诏令页新增 `Q` 快捷键弹出两栏只读续问窗口（`Tab` 换部、`↑↓` 切换追问与范围）。
- **大型仓库增量符号索引缓存（`.ziyuan/index/symbols-v1.json`，纯标准库＋`serde_json`，零新增依赖）**：
  - `ziyuan-runtime::tools::index` 为 `find_symbols` 与 `find_references` 引入按相对路径与 `(mtime_secs, mtime_nanos, size)` 校验的增量符号索引缓存（单仓上限 20,000 文件、临时文件原子落盘，仅在项目已存在 `.ziyuan/` 目录时持久化），内置 256-bit 3-hash FNV-1a 标识符布隆过滤器使 `find_references` 对未变且不含目标标识符的文件直接免读盘跳过；暂存改动始终实时覆盖缓存且绝不污染持久化索引。
- **户部度支 CSV／JSON 导出与 Web／TUI 体验补齐**：
  - `ziyuan-app::reports` 新增 `DuzhiRow`、`DuzhiBudget`、`DuzhiExport` 与 `duzhi_export`／`duzhi_export_csv`（RFC 4180＋可选 UTF-8 BOM）／`duzhi_export_json`；打通 CLI `ziyuan budget --export <文件> [--format csv|json] [--bom]`、Web `GET /api/duzhi/export?format=csv|json&bom=1`（观政只读可访问）及度支奏销页面 CSV／JSON 导出按钮。
  - Web 奉天门新增可折叠实时工具调用轨迹（`tool-trace-history`，每件任务保留最近 200 条）与 `Ctrl+K`／`Cmd+K` 全局命令面板（支持中英文模糊过滤跳转殿宇、快捷下诏／开常朝／刷新／导出度支，严格 DOM API 无 HTML 拼串）；TUI 新增 `B` 快捷键弹出全库译书项目与各块进度概览弹窗并同步补全底栏热键提示。
- 登记次版本 `1.37.0`（序号 73，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[路线图](docs/roadmap.md) 与 [发布指南](docs/releasing.md)；验收见 [1.37.0 验收记录](docs/acceptance/1.37.0.md)。

## 1.36.0 — 2026-11-21

- **多语种确定性 QA 升级（`source_script_leak` 与 `punctuation_mismatch`）**：
  - `ziyuan-app` 确定性检查新增 `source_script_leak`（按项目原文语种检出中文译文残留日文假名、韩文谚文与法／德文变音原词，屏蔽已批准术语白名单与独立 `・`/`ー`）与 `punctuation_mismatch`（检出 `「」`/`『』`/`“”`/`《》`/`（）`/`【】` 成对标点失配及汉字后紧跟半角 ASCII 标点，自动忽略 URL）；Web 筛选下拉框与 CLI 帮助同步补齐。
- **双语对照成稿导出（HTML + Markdown）**：
  - `ExportOptions` 新增向后兼容 `bilingual` 选项，支持 `html`（响应式双栏对照离线文档，沿用无脚本 CSP）与 `md`（逐段原文＋译文对照）导出，单语成稿保持逐字节不变，`txt` 启用双语显式拒绝；打通 CLI `ziyuan text export-finished --bilingual`、Web `?bilingual=true` 与成稿导出界面勾选框。
- **术语表 Excel UTF-8 BOM 导出与按块确定性候选术语提案**：
  - 新增 `export_termbase_csv_with_bom`（CLI `termbase export --bom`、Web `?bom=1` 与「导出 Excel UTF-8 CSV」按钮），避免 Windows Excel 打开中文 CSV 乱码。
  - 新增 `propose_block_terms`（CLI `termbase propose <项目> <块> [--write]`、Web `POST /text/{project}/blocks/{block}/term-proposals` 与「提取本块候选术语」按钮），按语种确定性提取新词候选并跳过现有术语表／草稿词条，仅写入 `translations/<项目>/<块>/proposals/term-candidates.json`，绝不触碰 `context/` 或 `zh.json`。
- **追更来源扩展（Kakuyomu 与通用 HTTPS RSS/Atom Feed，只查元数据不抓正文）**：
  - `ziyuan follow add` 与 Web 武英殿作品关注新增支持 Kakuyomu（`kakuyomu:<数字ID>` 或 `https://kakuyomu.jp/works/<ID>`）与显式前缀 `feed:https://<公网域名>/<路径>`；Atom 1.0／RSS 2.0 仅提取标题、作者、条目数与更新时间并直接丢弃正文节点，校验公网 DNS/IP 防 SSRF，拒绝私有／保留地址、端口、凭据与查询串；兵部驿站自动入队按来源使用 `syosetu:<code>#<N>`、`kakuyomu:<id>#<N>`、`feed:<sha256前16位>#<N>`。
- 登记次版本 `1.36.0`（序号 72，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [翰林院译书指南](docs/novel-translation.md)、[作品更新提醒](docs/subscriptions.md)、[路线图](docs/roadmap.md) 与 [发布指南](docs/releasing.md)；验收见 [1.36.0 验收记录](docs/acceptance/1.36.0.md)。

## 1.35.0 — 2026-11-21

- **实时工具执行进度与耗时透明（CLI + TUI + Web，零新事件类型）**：
  - `ziyuan-runtime::ExecutionHooks` 新增向后兼容默认方法 `tool_started(step, tool, summary)` 与 `tool_finished(step, tool, ok, duration_ms)`；`agent_loop` 为串行与并发只读工具调用记录步序、耗时与安全定位摘要（仅提取 `path`、`start_line`/`end_line`、`pattern`、`preset`、`symbol`、`query` 等短定位，绝不泄露文件内容或替换正文）。
  - `Progress` / `RunUpdate` 新增瞬时进度变体（不写入 `court.log`）；CLI `StreamPrinter` 在 stderr 按 `#ID│ [第 N 步] ▸ tool …` 与 `✓/✗ tool (耗时)` 实时输出；TUI 在页头与详情面板展示当前执行工具及实时进度流；Web 通过 SSE `"tool"` 事件在任务流式输出区与当前工具提示栏实时刷新。
- **Windows 原生号舍显式只读工具链快照准入（`ZIYUAN_SANDBOX_TOOLCHAIN`，零宿主 ACL 变更）**：
  - `ziyuan-runtime::haoshe` 新增 `TOOLCHAIN_ENV`（`ZIYUAN_SANDBOX_TOOLCHAIN`）、`toolchain_dirs_from_env()` 与 `ShellRunSpec::readonly_toolchains`；`run_tests` 在 Windows AppContainer 沙箱启用时对用户显式声明的工具链目录执行严格 fail-closed 校验（拒绝相对路径、重解析点／符号链接、磁盘与系统／`%USERPROFILE%` 根目录及 `.ssh`/`.aws`/`.git`/`.env*` 等敏感目录段），按文件数与字节上限有界复制到位于 `sandbox_base` 之外的任务私有只读快照，以 `FRFX` 保护 DACL＋低完整性标签准入并前置到容器 `PATH`，绝不修改宿主目录 ACL，任务结束后自动清理。
- **翰林院译书新增韩语、法语、德语及旧编码支持（`ziyuan-app` + `ziyuan-cli` + `ziyuan-web`）**：
  - 抽出统一受支持原文语种白名单 `SUPPORTED_SOURCE_LANGUAGES`（`ja`、`en`、`ko`、`fr`、`de`，目标语言保持简体中文 `zh-CN`），CLI `ziyuan text init --language`、Web `/api/text/projects` 与前端新建项目下拉框同步放行并更新文档；跨项目记忆与参考隔离保持严格同语种匹配。
  - 文本编码严格解码器扩展支持韩文 **`EUC-KR`／`CP949`** 与西欧 **`Windows-1252`／`ISO-8859-1`**（补齐原日文 JIS：`Shift_JIS`／`ISO-2022-JP`／`EUC-JP`），新增按项目语种路由的 `decode_text_bytes_for_language` 并贯通 TXT／Markdown 预览与导入、原文更新、SRT 字幕、CSV／TBX 术语表及 TMX 翻译记忆（含 `EUC-KR`/`CP949`/`Windows-1252`/`ISO-8859-1` XML 编码声明）；浏览器端同步接入严格逐字节 Windows-1252 映射表与语种提示，继续严格拒绝 UTF-16 BOM、NUL／控制字节、未定义 C1 字节、GBK 与截断字节，零有损替换。
- 登记次版本 `1.35.0`（序号 71，零新增事件类型与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [README](README.md)、[翰林院译书指南](docs/novel-translation.md)、[路线图](docs/roadmap.md) 与 [发布指南](docs/releasing.md)；验收见 [1.35.0 验收记录](docs/acceptance/1.35.0.md)。

## 1.34.0 — 2026-11-21

- **Windows 原生号舍 W3 断网长连接 stdio 外藩沙箱（`ziyuan-sandbox-windows` + `ziyuan-runtime`）**：
  - `ziyuan-sandbox-windows` 新增 `StdioLaunchSpec`、`SandboxedStdioChild` 与 `spawn_stdio_sandboxed`，通过匿名双向管道＋`PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 仅向子进程放行指定标准句柄、在 0 能力 AppContainer＋独立隐藏桌面 `PrivateDesktop`＋`KILL_ON_JOB_CLOSE` Job Object 中托管长连接子进程，析构／中止时自动整树排空清理。
  - `ziyuan-runtime` 新增 `haoshe::spawn_stdio` 并在 `mcp.rs` 接入 Windows 断网只读快照模式（每个外藩实例隔离于独立私有只读项目快照＋私有 scratch 目录，自动规范化 8.3 短路径并拒绝宿主凭据与出站网络）；Windows 下的开放联网、`ZIYUAN_SANDBOX_ALLOW` 按域名放行与 `haoshe.write` 继续显式失败关闭（`SandboxUnavailable`）。
- **Prompt Caching 与缓存用量透明（`ziyuan-core` + `ziyuan-storage` + `ziyuan-llm` + `ziyuan-app` + `ziyuan-web` + `ziyuan-tui`）**：
  - `TokenUsage` 新增向后兼容字段 `cache_read`、`cache_write` 与 `cache_hit_rate()`（零缓存时 JSON 与 `Display` 保持原样不变）；事件簿 `USAGE` 保持 v1 格式，零缓存时仍为 5/6 列旧编码，非零缓存时行尾追加 `cache_read`、`cache_write` 两列（`readable_since` 登记为 `1.34.0` 序号 70，零缓存旧日志不提高读取门槛）。
  - `ziyuan-llm` 新增 `PromptCache` 与环境变量 `ZIYUAN_LLM_PROMPT_CACHE`（默认 `auto`，支持 `anthropic`/`on`/`off`）：在 `auto` 模式下检测到模型名含 `claude` 或接口地址含 `anthropic` 时自动为系统提示、工具定义末尾与倒数第二条历史消息注入最多 3 处 `cache_control: {"type":"ephemeral"}` 断点（OpenAI / DeepSeek / Ollama 请求体原样不变）；统一解析 OpenAI `prompt_tokens_details.cached_tokens`、Responses API `input_tokens_details.cached_tokens`、DeepSeek `prompt_cache_hit_tokens` 与 Anthropic `cache_read_input_tokens` / `cache_creation_input_tokens`。
  - CLI `ziyuan budget`（度支奏销）在有缓存时展示命中 token、命中率与写入量；TUI 页头展示 `缓存命中 X%`；Web `/api/state` 与页面统计栏／诏令卡片展示 `cache_read` / `cache_write` 及命中徽标。
- **TUI 安全回滚预览弹窗与确认热键（`ziyuan-tui`）**：
  - 诏令页新增 `Z` 快捷键（与 `z` 改动视图相邻），调用 `Session::preview_revert` 弹出「安全回滚预览」弹窗，逐文件列出操作（写回原文／删除新建文件／恢复已删文件）与磁盘核验状态（可回滚／已恢复将跳过／落盘后已被改动阻断）。
  - 仅在核验全部通过且存在可回滚文件时允许按 `y` 执行 `Session::revert_changes`（带乐观 `version` 校验与清理诊断提示）；存在磁盘冲突或已全部恢复时 fail-closed 阻断且按 `y` 仅关闭弹窗、绝不触碰磁盘。
- 登记次版本 `1.34.0`（序号 70，零新增事件类型与玉玺代码；仅含非零缓存的 `USAGE` 行要求 `1.34.0` 及以上读取）；同步更新 [使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；验收见 [1.34.0 验收记录](docs/acceptance/1.34.0.md)。

## 1.33.0 — 2026-11-21

- **符号起止行号与 `read_file` 可选 `end_line`**：
  - `file_outline` 与 `find_symbols` 为 Rust、JS/TS、Python、Go、C/C++、Markdown 全部 6 类语言符号计算 1 起始含首尾的结束行号（单行显示 `42`，跨行显示 `42-98`），覆盖跨行签名、原始字符串常量、Python docstring、C/C++ 续行宏、Allman 风格与 Markdown 父子标题范围。
  - `read_file` 新增可选 `end_line`（1 起始含首尾，与 `lines` 互斥并严格校验边界），可直接复用 `file_outline` / `find_symbols` 返回的起止行号并与 `replace_text(start_line, end_line)` 无缝衔接。
- **已落盘诏令安全回滚（CLI + Web，零新事件类型）**：
  - `ziyuan-app` 新增 `Session::preview_revert` / `Session::revert_changes`（及 `RevertReport` 等结构化预览类型）：仅针对当时实际落盘的文件（尊重 `--skip` 逐段驳回）构造逆向 `FileChange`，在工作区写锁下经 `base_state` 逐字节核验——一致则还原（改写→写回原文、新建→删除、删除→重建），已恢复则幂等跳过，任一文件落盘后已被别处修改则 fail-closed 拒绝且一处不改。
  - CLI 新增 `ziyuan revert <诏令ID> [--dry-run] [--json]` 及 shell 补全；Web 新增 `GET`/`POST /api/tasks/{id}/changes/revert`（观政只读可预览、执行仅限皇帝、支持 `version` 乐观校验）与已落盘奏本「安全回滚」按钮。
- 登记次版本 `1.33.0`（序号 69，零新增事件与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[体系结构](docs/architecture.md) 与 [路线图](docs/roadmap.md)；验收见 [1.33.0 验收记录](docs/acceptance/1.33.0.md)。

## 1.32.0 — 2026-11-21

- **`run_tests` 主动取消传播（撤销 / 超时 / 度支停支）**：
  - `ziyuan-runtime::ExecutionHooks` 新增向后兼容默认方法 `cancel_flag() -> Option<Arc<AtomicBool>>`，`scheduler::CancelToken` 同步维护 `Arc<AtomicBool>` 并提供 `flag()`，`TaskHooks::cancel_flag()` 将手动撤销、单任务超时与度支停支信号透传至执行层。
  - `agent_loop::Tool` 新增默认方法 `execute_with_cancel`，`RunTests` 据此在启动前短路跳过复制、运行中经 `haoshe::ShellRunSpec::cancel` 立即终止在途子进程及 Windows AppContainer＋Job 进程树。
- **`replace_text` 行范围锚定与失配／歧义诊断**：
  - 单处替换与批量 `edits[]` 均新增可选 1 起始含首尾 `start_line` / `end_line` 参数，严格校验范围边界、保持精确唯一替换（不做模糊替换）。
  - 匹配多处时报错附带具体行号与 `start_line`/`end_line` 消歧建议；找不到时若范围外有完全匹配则直接给出实际行号，否则给出最接近的 Top-3 候选行号与代码摘录。
- **长对话二阶段可控历史压缩（`agent_loop::compact_turns`）**：
  - 经单条 `abridge` 节略旧工具输出后，若估算 token 仍超 `context_tokens` 且积累不少于 6 轮完整对话，则确定性（不调用模型）将更早的完整轮次折叠为单条带外来文书围栏的结构化摘要（保留已修改文件、近期测试诊断与查阅足迹，完整保留最近 4 轮），严守 `CallPrelude`/`ToolCall`/`ToolOutput` 配对与角色交替协议，同步重映射 `read_file` 去重索引并重置 `Metered` 用量基线。
- 登记次版本 `1.32.0`（序号 68，零新增事件与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [使用指南](docs/guide.md)、[体系结构](docs/architecture.md) 与 [路线图](docs/roadmap.md)；验收见 [1.32.0 验收记录](docs/acceptance/1.32.0.md)。

## 1.31.2 — 2026-11-21

- **Windows 原生号舍 8.3 短路径生产修复（`ziyuan-sandbox-windows`）**：
  - `run_sandboxed_inner` 在 `reject_reparse_point` 之后新增 `normalize_win32_long_path`，将 `program`、`cwd` 与 AppContainer profile 目录统一展开为无 `\\?\` 前缀的 Win32 长路径，修复 Windows 用户名超过 8 字符（8.3 短路径如 `RUNNER~1`）时 `.NET`／PowerShell 在 AppContainer 内触发 `GetLongPathNameW` 枚举父目录导致的 `UnauthorizedAccessException`。
- **Windows Server 2025 CI 全绿闭环与测试稳定性修复**：
  - 新增 `scripts/prepare-windows-null-device.ps1` 并接入 `.github/workflows/ci.yml`（在 Windows Server 2025 对齐 Windows 11 桌面默认 `\Device\Null` AppContainer 权限，桌面端自动跳过）；`startup.rs` PowerShell 验收脚本改用纯 .NET BCL 并拆分 `git --version` 与 `git hash-object` 断言；`tools.rs`／`haoshe.rs` 移除测试对 `>nul` 的非必要依赖。
  - `crates/ziyuan-web/src/text_tests.rs` 补齐 `.header("Expect", "100-continue")`，消除 Windows Winsock 下提前返回 `403` 偶发 `WSAECONNABORTED (10053)` 竞态。
- 登记补丁版本 `1.31.2`（序号 67，零新增事件与接口变更）；验证见 [1.31.2 验收记录](docs/acceptance/1.31.2.md)。

## 1.31.1 — 2026-11-21

- **文档全量同步至 1.31.0 现行行为**：
  - 更新 [使用指南](docs/guide.md)（补齐 Windows 原生 AppContainer 号舍生产说明、Windows 长连接 stdio 外藩 W3 边界、`run_tests` 跳过 Python 缓存与 `ZIYUAN_TEST_COMMANDS` 预设、同轮只读工具并发与 `AGENTS.md`/`CLAUDE.md` 受控围栏注入）。
  - 修正 [体系结构](docs/architecture.md) 中 3 处过时表述（`haoshe::run_shell` 已接入 Windows 原生号舍、同轮只读工具已并发执行）。
  - 在 [稳定性约定](docs/stability.md) 冻结环境变量表补齐 `ZIYUAN_TEST_COMMANDS`，并在 `ziyuan --help` 明示 `ZIYUAN_SANDBOX_ALLOW` 限 Linux／macOS。
- **Windows Server 2025 CI 号舍兼容性修复（`ziyuan-sandbox-windows`）**：
  - `PrivateDesktop` SDDL 补齐显式低完整性标签 `S:(ML;;NW;;;LW)`，确保在提权宿主（High IL，如 GitHub Actions `windows-2025`）下 Low-IL AppContainer 仍可稳定初始化 `user32.dll`。
  - 修复 `w2_real_toolchain_runs_tests_in_sandbox_while_blocking_host_and_user_profile` 在提权 CI runner 上的三项环境差异：PowerShell 私有环境校验兼容 8.3 短路径（`RUNNER~1` vs `runneradmin`）、`git hash-object` 增加 `-c safe.directory=*` 避免 `BUILTIN\Administrators` 属主触发退出码 128、改用未准入 `host_secret_dir\unadmitted-tool.exe` 做确定性宿主可执行文件阻断断言。
- **`docs/` 冗余历史截图清理**：移除 6 张仅由早期 1.4／1.13 历史验收记录引用且已被现行指南截图取代的 PNG（共约 1.09 MiB，原图保留于 git 历史），27 张现行文档截图与测试夹具完整保留。
- 登记补丁版本 `1.31.1`（序号 66，零行为与事件变更）；验证见 [1.31.1 验收记录](docs/acceptance/1.31.1.md)。

## 1.31.0 — 2026-11-21

- **Windows 原生号舍 W2 正式接入生产（`run_tests` AppContainer＋Job Object）**：
  - `ziyuan-sandbox-windows` 完成 crates.io 首发与 Trusted Publishing 配置及维护者签核，由 `ziyuan-runtime` 在 `cfg(windows)` 下正式接入；工作区与 `ziyuan-runtime` 保持 `unsafe_code = "forbid"`，所有 Win32 FFI 仍封装在 `ziyuan-sandbox-windows` 私有 `windows.rs` 模块内。
  - `haoshe::run_shell` 在 Windows `Mode::Auto`／`Mode::Require`（`Network::Off` 且无外部 `CARGO_TARGET_DIR`）下自动核验 `FileSystemAndNetworkIsolated` 能力后，经 `run_shell_sandboxed` 在 0 能力 AppContainer＋独立隐藏桌面 `PrivateDesktop`＋`KILL_ON_JOB_CLOSE` Job Object 内运行测试副本；自动过滤 12 项宿主保留环境变量、按 `max_output`/`max_failure_scan` 有界采集输出、支持主动取消与整树排空清理，结果如实标注 `号舍（Windows AppContainer＋Job）`。
  - 显式维持 W2 边界失败关闭：`ZIYUAN_SANDBOX_ALLOW`（`Network::Only`）／`Network::Open`、外部 `CARGO_TARGET_DIR` 以及配置了 `haoshe` 的长连接 stdio 外藩（`mcp.rs`）仍返回 `SandboxUnavailable`（留待 W3）；宿主 `%USERPROFILE%` 下未经准入的工具链继续被内核拒绝。
  - `.github/workflows/release.yml` 升级为十二个 crate 自动发布顺序（`ziyuan-sandbox-windows` 排在 `ziyuan-runtime` 之前）；`.github/workflows/ci.yml` Windows 作业同步切为原生号舍实测。
- 登记版本 `1.31.0`（序号 65，零新增事件与玉玺代码，不提高旧事件簿读取门槛）；同步更新 [ADR-0001](docs/adr/0001-windows-sandbox.md)、[SECURITY.md](SECURITY.md)、[README.md](README.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md) 与 [发布指南](docs/releasing.md)；本地验证见 [1.31.0 验收记录](docs/acceptance/1.31.0.md)。

## 1.30.0 — 2026-11-21

- **Windows 原生号舍 W2 工程加固、模块拆分与真实工具链实测（`ziyuan-sandbox-windows`，仍为未发布实验 crate）**：
  - 将 W1a–W1d/W2 探针 CLI 迁入独立私有模块 `probe.rs`，生产核心 `windows.rs` 收窄至仅含 AppContainer/LPAC、ACL/SID、Job Object 与句柄生命周期 Win32 FFI（零 WinSock、零探针代码），显著缩小独立 unsafe 审阅面。
  - `AppContainerChildCapable` 新增按任务独立隐藏桌面（`PrivateDesktop` / Alternate Desktop，动态加载 `%SystemRoot%\System32\user32.dll`，仅授本任务 SID `0x000200C3` 最小无界面初始化权限、禁切换桌面与钩子，Job 排空后即销毁），解决静态链接 `user32.dll` 的真实工具链在非默认／无头桌面下 `0xC0000142` 启动失败问题，同时保持严格 LPAC 与 crate 本身零静态 `user32.dll` 导入。
  - `LaunchSpec`/`ShellSpec` 新增 `max_output_bytes`（默认 16 MiB），`RunResult` 新增 `output_truncated` 与 `total_output_bytes`，改为按文件尾偏移有界读取；`build_environment` 显式将 `USERPROFILE`/`HOME`/`APPDATA`/`TEMP`/`TMP` 指向本任务私有 profile 子目录并提供 `WINDIR`/`ComSpec`/`SystemDrive`/`PATHEXT`（12 项保留变量禁覆盖）。
  - 原生非管理员 Windows 11 实测通过 12/12 用例：验证真实内置 Windows PowerShell 与 `Program Files` Git 在 0 能力 AppContainer＋`PrivateDesktop` 内正常运行且宿主秘密文件与回环网络均遭阻断（`hits == 0`），同时证实宿主 `%USERPROFILE%\.cargo\bin\cargo.exe` 未经准入被拒绝访问（不放宽宿主用户目录 ACL）。
- **运行时取消透传与 Windows MCP 边界明示（`ziyuan-runtime`）**：`haoshe::ShellRunSpec` 新增 `cancel: Option<&AtomicBool>` 并在 `run_shell` 等待循环中即时终止响应（`已取消（被主动终止）`）；`mcp.rs` 在 Windows 下对配置 `haoshe` 的长连接 stdio 外藩显式返回 `SandboxUnavailable`，明示 W2 首批仅覆盖一次性断网命令（`run_tests`），stdio 外藩双向管道留待 W3。
- 登记版本 `1.30.0`（序号 64，不提高旧事件簿读取门槛）；同步更新 [ADR-0001](docs/adr/0001-windows-sandbox.md)、[README.md](README.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.30.0 验收记录](docs/acceptance/1.30.0.md)。

## 1.29.0 — 2026-11-21

- **Windows 原生号舍 W2 隔离实测与安全 Shell 接口（`ziyuan-sandbox-windows`，仍为未发布实验 crate）**：新增 `SandboxMode`（`StrictLpac` / `AppContainerChildCapable`）、`run_sandboxed_with_mode`、`ShellSpec` 与 `run_shell_sandboxed`（`%SystemRoot%\System32\cmd.exe /D /S /C`，禁 AutoRun、拒重解析点与换行控制字符）。原生非管理员 Windows 11 实测通过 10/10 用例：证实 0 能力 `AppContainerChildCapable`＋`KILL_ON_JOB_CLOSE` Job 在支持 `cmd.exe` 派生子进程的同时，完整保留文件隔离（宿主源码、`.ziyuan`、模拟 `.ssh`/`.git` 与 peer 目录全返回 `ERROR_ACCESS_DENIED`）、零网络隔离（`NET_CAPS=0`、WFP 阻断且宿主监听零抵达）及超时／取消整树收尾（`active_processes_after == 0`）。
- **运行时号舍 W2 执行所有权边界重构（`ziyuan-runtime::haoshe` + `RunTests`）**：按 ADR-0001 §平台边界 #2 新增由号舍统一拥有进程／代理／超时／采集生命周期的 `haoshe::run_shell`（`ShellRunSpec` / `ShellRunOutput`），`RunTests::run_in_copy` 已完全切至该接口；Windows 受保护模式前置校验并明示拒绝 `Network::Only`/`Open` 与外部 `CARGO_TARGET_DIR`，待独立 unsafe 审计与 crates.io 首发后即可单点切换接入，此前继续保持方案 A 失败关闭且工作区维持 `unsafe_code = "forbid"`。
- 登记版本 `1.29.0`（序号 63，不提高旧事件簿读取门槛）；同步更新 [ADR-0001](docs/adr/0001-windows-sandbox.md)、[README.md](README.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.29.0 验收记录](docs/acceptance/1.29.0.md)。

## 1.28.0 — 2026-11-20

- **同轮只读工具并发执行（`ziyuan-runtime`）**：`agent_loop::Tool` 新增默认 `false` 的 `is_read_only()`，10 项纯只读工具（`read_file`、`list_files`、`search_code`、`file_outline`、`find_symbols`、`find_references`、`search_records`、`vcs_status`、`vcs_diff`、`vcs_log`）在同一模型回合内连续调用 ≥ 2 次时自动通过受限线程池（每批最多 8 线程）并发执行，并严格按原始顺序触发审计钩子、锦衣卫扫描与结果回传；写操作、测试与外部 MCP 工具维持串行。
- **仓库约定受控注入（`AGENTS.md` / `CLAUDE.md`）**：玉玺授予 `ReadFile` 且范围覆盖仓库根目录时，`AgentBackend` 按 `AGENTS.md` 优先于 `CLAUDE.md` 读取首份非空常规 UTF-8 文件（不跟随符号链接、单读上限 64 KiB、注入摘要 4 KiB UTF-8 边界截断），经锦衣卫劫持扫描与本轮随机 `nonce` 外来文书围栏包裹后写入系统提示。
- **TUI 交互能力对齐（`ziyuan-tui`）**：诏令页新增 `F`（jj 并行写分办，非 jj 仓库 fail-closed）、`A`（运行中向已分办原诏令追加子诏令）、`E`（运行中修改待办子诏令前置依赖）；`V`（打回再改一轮）同时汇总上轮被驳回段号与都察院逐段批注段号。
- 登记版本 `1.28.0`（序号 62，不提高旧事件簿读取门槛）；同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.28.0 验收记录](docs/acceptance/1.28.0.md)。

## 1.27.0 — 2026-11-20

- **代码搜索增强（`regex`／`glob`／上下文行）与跨文件引用查找 `find_references`（零新增事件与玉玺代码）**：
  - `ziyuan-runtime` 新增 `tools::glob` 线性时间路径通配器（支持 `*`、`?`、`**`、`[a-z]`／`[!a-z]` 与 `{rs,toml}`）；`list_files` 新增可选 `glob` 参数，同时过滤磁盘与暂存新建文件。
  - `search_code` 新增可选 `regex`（线性时间、受 1 MiB 编译容量保护）、`glob` 与 `context_lines`（0–5，块间以 `---` 分隔），并补全暂存新建文件覆盖；不传新参数时完全保持既有字面量格式。
  - 随 `Capability::SearchCode` 新增 `find_references` 工具：按整词边界跨文件查找符号引用并自动跳过注释、字符串与更长标识符子串，区分 `[定义]` 与 `[引用]`，支持 `path`、`glob`、`include_definitions`、`offset`、`limit`，严守玉玺范围与禁区。
- 登记版本 `1.27.0`（序号 61，不提高旧事件簿读取门槛）；同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.27.0 验收记录](docs/acceptance/1.27.0.md)。

## 1.26.0 — 2026-11-20

- **命名检查／测试预设白名单（`ZIYUAN_TEST_COMMANDS`）与编译诊断结构化摘录（零新增事件）**：
  - `ziyuan-runtime` 新增 `tools::parse_test_presets` 与 `tools::sealed_tools_with_presets`、`AgentBackend::with_test_presets`；`run_tests` 新增可选参数 `preset`，模型可从皇帝预定义的白名单（如 `ZIYUAN_TEST_COMMANDS="check=cargo check --workspace;clippy=cargo clippy -- -D warnings;test=cargo test"`）按名称快速切换检查与全量测试，绝不开放任意 shell 或参数拼接；不传 `preset` 时完全保持 `ZIYUAN_TEST_COMMAND` 原行为。
  - `tools::failures` 新增 `rustc`/`cargo`、`tsc`、`mypy`/`pyright` 结构化编译与类型诊断摘录（`〔编译诊断〕`，上限 8 条）；测试成败仍严格以退出码为准。
  - 搜索与测试副本跳过 `__pycache__`、`.pytest_cache`、`.mypy_cache`、`.ruff_cache` 常见缓存目录。
- 登记版本 `1.26.0`（序号 60，不提高旧事件簿读取门槛）；同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.26.0 验收记录](docs/acceptance/1.26.0.md)。

## 1.25.0 — 2026-11-20

- **只读版本库上下文工具（`vcs_status`／`vcs_diff`／`vcs_log`，零新增事件与玉玺代码）**：
  - `ziyuan-runtime` 新增 `tools::vcs` 模块，随 `Capability::ReadFile` 授予 `vcs_status`、`vcs_diff`（支持 `path`、`rev`、`staged`、`stat_only`）与 `vcs_log`（支持 `path`、`rev`、`limit` 1–30）。
  - 自动检测并优先使用 Jujutsu（`jj`），否则回退 Git（`git`）；禁止任意参数与 shell 拼接，`validate_rev` 严格拦截 `-` 选项注入与 `:` 路径偷渡（如 `HEAD:.env`）；子进程仅继承无害环境变量且设 15 秒超时；输出按玉玺范围与禁区（`.ziyuan`、`.git`、`.jj`、`.env*`）二次过滤，上限 32 KiB，并经外来文书边界包裹防提示注入。
- 登记版本 `1.25.0`（序号 59，不提高旧事件簿读取门槛）；同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.25.0 验收记录](docs/acceptance/1.25.0.md)。

## 1.24.0 — 2026-11-20

- **「打回再改一轮」一键修订闭环（零新增朝廷事件）**：
  - `ziyuan-app` 新增 `revise` 模块（`ReviseDraft`、`can_revise_task`、`draft_revision`、`revision_edict_text`、`Session::issue_revision`）：针对已完成的工部代码诏令，自动汇总原诏令正文、上轮改动状态与截断统一 diff、都察院复核与重点逐段意见、皇帝上轮评定以及本次修订指示，并提醒先核对当前磁盘状态再呈报；盘上已删范围路径自动收拢到最近已存在父目录，沿用原 `run_tests` 与 MCP 授权（可显式覆盖）。仅写入常规 `EdictIssued`，不提高旧事件簿读取门槛；只读条陈与译书任务均明确拒绝。
  - CLI 新增 `ziyuan edict --revise <诏令ID> [--scope <路径>]... [--no-tests] [--queue] [--note <修订指示>] [修订指示]`（与 `--from-plan`/`--plan`/`--template`/`--dept`/`--tools`/`--mcp` 互斥），同步更新帮助与 bash／zsh／fish 补全。
  - Web 奉天门新增 `revise_draft` 状态字段与 `POST /api/tasks/{id}/revise`（观政令牌 403），奉天殿渲染「打回再改一轮（下发工部修订）」面板（遇改动已驳回、有驳回段、都察院弹劾或皇帝驳回时自动展开）。
  - TUI 紫禁城诏令页新增 `V` 快捷键打开预填范围与工具的修订弹窗并下发工部修订诏令。
- 登记版本 `1.24.0`（序号 58，不提高旧事件簿读取门槛）；同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.24.0 验收记录](docs/acceptance/1.24.0.md)。

## 1.23.0 — 2026-11-20

- **工部单次批量补丁替换与文件删除／改名暂存（仍守「人看过才落盘」）**：
  - `replace_text` 新增原子化 `edits: [{ old, new }]` 批量补丁模式（单次最多 50 处，与旧版 `old`/`new` 单处模式完全兼容）：按序逐处精确唯一匹配，任一处缺失或存在多处匹配即整批拒绝、不留半截改动；审计日志 `audit_args` 同步脱敏 `edits` 数组正文。
  - 新增 `delete_file` 与 `rename_file` 工具（随 `Capability::WriteFile` 授予，玉玺编码不变）：`delete_file` 暂存删除授权范围内的单个文本文件（取消新建则直接移出暂存）；`rename_file` 原子拆分为「删旧＋建新」两处暂存改动（拒绝覆盖已有文件）；暂存后 `read_file`、`list_files`、`search_code`、`file_outline`、`find_symbols` 与 `run_tests` 副本立即可见最新状态。
  - `FileChange` 新增 `deleted` 字段（默认 `false`、JSON 缺省兼容）；`ziyuan-storage` 在 `CHANGES` 中以 `after = "-"` 编码删除并登记版本 `1.23.0`（序号 57，不含删除的 `CHANGES` 仍保持 `0.3` 读取门槛），受管写入恢复记录 `TargetState` 开放 `Present -> Absent` 删除目标；`ziyuan-github` PR 建树对删除文件发送 `sha: null`；译书准奏门禁明确拒绝删除译稿与建议文件；都察院测试验功在 `delete_file`／`rename_file` 后自动失效。
  - CLI `render_diffs`（`+++ /dev/null`）、Web 奉天门与 TUI 紫禁城改动预览均标注「（删除）」并支持 `--skip` 逐段驳回删除。
- 同步更新 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md) 与 [路线图](docs/roadmap.md)；本地验证见 [1.23.0 验收记录](docs/acceptance/1.23.0.md)。

## 1.22.0 — 2026-11-20

- **文本导入新增日文 JIS 编码支持（`Shift_JIS`／`ISO-2022-JP`／`EUC-JP`）**：
  - `ziyuan-app` 新增 `text_project::decode_text_bytes`（基于 `encoding_rs`）：带 UTF-8 BOM 或有效 UTF-8 保持零拷贝原样归档；自动严格识别并解码 `ISO-2022-JP`（7 位转义序列）、`Shift_JIS`（CP932／青空文库默认格式）与 `EUC-JP`（双合法字节序列按日文假名／汉字特征择优消歧），遇到损坏或截断字节直接拒绝，绝不做有损替换。
  - 覆盖 TXT／Markdown 预览与确认导入、传统 `text import`、原文追加与单章修订（`source-update`）、SRT 字幕、CSV／TBX 术语表及 TMX 记忆导入；CLI 与 Web 共用同一规则并统一按规范 UTF-8 归档（保持预览指纹一致、解码后同受 8 MiB 上限约束）。
  - Web 前端（`index.html`、`continuity.mjs`、`continuity-memory.mjs`）取消原先遇 Shift_JIS 即拒绝的限制，改为浏览器端同步严格解码并提示识别出的 JIS 编码。
- **文档与 README 修订**：同步修正 [README.md](README.md)、[使用指南](docs/guide.md)、[体系结构](docs/architecture.md)、[稳定性约定](docs/stability.md)、[DAG 排程速查](docs/dag.md) 与 [翰林院译书指南](docs/novel-translation.md) 中已过时的表述（包括 `1.17.0`–`1.21.0` 新增能力、`ziyuan-sandbox-windows` W1a–W1d 验证进展、DAG 运行中调整与并行写 `jj workspace` 隔离、`ZIYUAN_JJ_WORKSPACE` 环境变量以及 JIS 导入说明）；登记版本 `1.22.0`（不新增事件类型，不提高旧事件簿读取门槛），本地验证见 [1.22.0 验收记录](docs/acceptance/1.22.0.md)。

## 1.21.0 — 2026-11-20

- **运行中调整 DAG（追加子诏令与调整待办子诏令依赖）**：
  - `ziyuan-core` 与 `ziyuan-storage` 新增事件 `CourtEvent::DagSubtaskAdded`（`DAGADD`）与 `CourtEvent::DagDependenciesUpdated`（`DAGDEPS`），在 `RELEASES` 登记版本 `1.21.0`（序号 55）并补齐 `compat.tsv` 兼容样本与编解码往返测试；未使用运行中调整的旧事件簿不提高读取门槛。
  - `ziyuan-governance` 新增 `Court::propose_dag_add_subtask` 与 `Court::propose_dag_update_deps` 及重放逻辑：仅允许在原诏令仍为 `Pending` 且已分办时生效；追加子诏令严守单层 2–8 件上限、本部在任官员资格、非空内容、唯一幂等键与完整无环校验；依赖调整仅允许作用于尚未开始（`Pending`）的子诏令，拒绝改写已指派／已完成／已失败／已撤销节点，并支持在上游失败或撤销后通过改线／清依赖立即解除下游阻塞。
  - `ziyuan-app` 新增 `AddedSubtask`、`Session::dag_add_subtask`、`Session::dag_update_deps` 及起居注事件摘要。
  - `ziyuan-cli` 新增 `ziyuan dag add <父诏令ID> <官员ID:子诏令> [--deps ...] [--artifact ...] [--attempts ...] [--budget ...] [--deadline ...] [--approval] [--key ...]` 与 `ziyuan dag deps <子诏令ID> (--deps ... | --clear)`（含三壳补全与帮助）。
  - `ziyuan-web` 新增仅皇帝令牌可用的 `POST /api/tasks/{id}/dag/add` 与 `POST /api/tasks/{id}/dag/deps`，并在已分办未结束诏令卡片中提供「运行中追加子诏令」折叠区与待办子诏令「改依赖」按钮（观政只读模式隐藏）。
- 同步更新 [DAG 排程速查](docs/dag.md)、[路线图](docs/roadmap.md)与命令行帮助；本地验证见 [1.21.0 验收记录](docs/acceptance/1.21.0.md)。

## 1.20.0 — 2026-11-20

- **并行写诏令工作副本隔离（`jj workspace`）**：
  - `ziyuan-runtime` 为 `Job` 增加可选 `workspace_override` 与 RAII 租约 `WorkspaceLease`（随工作线程彻底退出后自动释放，超时或取消时绝不提前删除仍在使用的目录）；`AgentBackend::execute` 按 `workspace_override` 运行全部项目工具与 MCP 服务，同时保持 `workspace_root()` 指向主项目目录以便 `.ziyuan/` 校验。
  - `ziyuan-app` 新增 `EphemeralJjWorkspace`、`supports_jj_workspace`、`prune_stale_workspaces` 与 `ZIYUAN_JJ_WORKSPACE=auto|always|off`（默认 `auto`）：当同一批 `Session::run` 并发执行 ≥ 2 件含写／测权限的诏令且位于 `jj` 版本库时，自动为每件写诏令从 `@` 检出独立临时 `jj workspace`，结束后自动 `jj workspace forget` 并清理临时目录，不留孤立工作副本或多余空提交。
  - 写分办新增显式并行开关：`ziyuan split <id> --parallel-writes`（及三壳补全与帮助）、`Session::{split,split_scheduled,plan_split}_with_options`、Web `POST /api/tasks/{id}/split` 可选 `parallel_writes` 字段，以及 `/api/state` 的 `jj_workspace` 能力标识与「御定排程」勾选框。非 `jj` 仓库下请求写并行分办失败关闭；并行写落盘仍须皇帝逐件准奏，冲突文件按既有 `FileChange.before` 核验安全拒绝、绝不静默覆盖。
- 同步更新 [DAG 排程速查](docs/dag.md)、[路线图](docs/roadmap.md)与命令行帮助，登记版本 `1.20.0`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.20.0 验收记录](docs/acceptance/1.20.0.md)。

## 1.19.0 — 2026-11-20

- **Windows 原生号舍（`ziyuan-sandbox-windows`）W1b–W1d 隔离验收与安全库接口**：
  - W1b 文件与路径边界：新增大小写不敏感拒绝（`SOURCE.RS`、`.GIT/CONFIG`）、Unicode＋空格私有路径、`>=160` 字符深层嵌套路径读写以及 NTFS 目录联接（reparse point）拒绝核验。
  - W1c 网络阻断：建立本机 IPv4 TCP／IPv4 UDP／IPv6 TCP 监听与宿主正向连通对照，确认 LPAC 令牌 `TokenCapabilities == 0`、内核级拒绝 Winsock 初始化（Windows 11 实测 `WSASYSCALLFAILURE` 10107，或套接字层 `WSAEACCES` 10013）且三类监听零抵达。
  - W1d 生命周期与并发：确认严格 LPAC 下超时、主动取消与三路并行隔离执行均实现 `ActiveProcesses == 0` 且 profile 清零，并补充普通 0 能力 AppContainer＋`KILL_ON_JOB_CLOSE` Job 的超时／取消／父退孙留孙进程树终止实测；在 [ADR-0001](docs/adr/0001-windows-sandbox.md) 如实记录 Windows 11 零能力严格 LPAC 拒绝 `CreateProcessW` 的内核行为供 W2 评审。
  - 提炼 W2 就绪的安全 Rust 库接口（`SandboxCapability`、`LaunchSpec`、`ExitOutcome`、`RunResult`、`probe_capability`、`run_sandboxed`），所有 Win32 FFI 仍完全隔离在 `ziyuan-sandbox-windows` 私有模块，根工作区维持 `unsafe_code = "forbid"`。
  - `ziyuan-sandbox-windows` 保持 `publish = false` 且不接入生产 `ziyuan-runtime`，Windows 受保护执行继续按 ADR-0001 方案 A 失败关闭。
- 修复 `file_outline`／`find_symbols` 在 Python 类方法内未跳过嵌套局部 `def` 的问题，并补全 `reference_execution` 集成测试工具清单。
- 同步更新 [ADR-0001](docs/adr/0001-windows-sandbox.md)、[路线图](docs/roadmap.md) 与 CI 说明，登记版本 `1.19.0`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.19.0 验收记录](docs/acceptance/1.19.0.md)。

## 1.18.0 — 2026-11-20

- **轻量代码符号大纲与定义查找**：
  - 新增只读工具 `file_outline`（随 `read_file` 授予，不另设玉玺代码）：提取单个 Rust／JavaScript／TypeScript／Python／Go／C／C++／Markdown 文件的符号大纲、所属容器（如 `impl`、`trait`、`class`）与行号，支持 `kind` 过滤与 `offset`/`limit` 翻页。
  - 新增只读工具 `find_symbols`（随 `search_code` 授予，不另设玉玺代码）：按符号名跨文件查找定义，跳过行／块注释（含 Rust 嵌套块注释）、原始／多行字符串与 Markdown 代码块，支持 `path`、`kind`、`exact`、`ignore_case`、`offset`、`limit`。
  - 两个工具均严格遵循玉玺查阅范围与禁区（`.ziyuan`、`.git`、`.jj`、`.env*`），跳过 `target` 与 `node_modules`，不追踪符号链接，且优先读取本次任务已暂存的修改与新建文件。
- **多测试框架失败摘录**：
  - 修复 `cargo test` 在 Rust 1.89+ 输出带线程 ID（`thread 'name' (12345) panicked at`）时无法提取断言摘录的问题。
  - 扩展 `run_tests` 失败摘录至 `pytest`、`node --test`（spec 与 TAP 格式）、`go test` 与 `jest`/`vitest`；未识别格式仍仅返回输出末尾，测试通过与否及都察院核验仍以退出码为准。
- 同步更新[使用指南](docs/guide.md)、[路线图](docs/roadmap.md)与命令行帮助，登记版本 `1.18.0`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.18.0 验收记录](docs/acceptance/1.18.0.md)。

## 1.17.0 — 2026-11-20

- **都察院逐段审 diff 与验功修复**：
  - 修复 1.16.0 引入 `replace_text` 后验功依据未随之失效的遗漏：`write_file` 与 `replace_text` 的成功暂存写入均会使旧测试记录失效，御史系统提示同步补全 `replace_text`。
  - 都察院复核呈报改动时，将 diff 包入 `guard::fence` 外来文书隔离边界（消除 diff 内容提示注入缺口），附带文件数与总段数概览，提高 diff 截断与回复字数上限，并要求逐段输出 `第 n 段：驳回建议／关注／无异议——理由`。
  - 三端对应展示逐段御史意见：`ziyuan diff` 在段头下附注 `[御史·…]`（`--plain` 保持纯 diff 不附注）；Web `/api/state` 将意见挂在各 hunk 上并在段头下展示，另附「取消勾选御史建议驳回的段」辅助按钮（只改勾选，不自动驳回或落盘）；TUI 在段头下彩色展示御史批注。
- **轻量版「条陈」（先方案、后授写权）**：
  - 翰林院新增内置只读模板「条陈」，要求官员先在回奏中单列「拟改路径：」并写明改动方案、验证方式与风险。
  - 新增 `ziyuan edict --plan` 与 `ziyuan edict --from-plan <id> [--scope ...] [--no-tests] [--queue] [extra]`（及三壳补全）；Web 详情页新增「依条陈授写权」折叠面板（`条陈` 模板默认展开，观政只读模式隐藏）与 `POST /tasks/{id}/from-plan` 接口；TUI 诏令页在已完成的只读诏令上按 `P` 弹出预填建议范围的工部写诏令弹窗。
  - 从条陈提取拟改路径时自动过滤越界与 `.env*`/`.git`/`.jj`/`.ziyuan` 禁区，将尚未创建的拟新建文件收拢至最近已有父目录并折叠冗余子路径，提取不到时回退原范围；下发后的写诏令照常暂存改动并由皇帝逐段准奏。
- 同步更新 `README.md` 与[使用指南](docs/guide.md)，并登记版本 `1.17.0`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.17.0 验收记录](docs/acceptance/1.17.0.md)。

## 1.16.1 — 2026-11-20

- 修复 Web 界面弹窗与局部控件画风及排版问题：为「向导式新建」弹窗（`#material-wizard`）与无 `type` 文本输入框补齐天青／墨分／青绿三主题纸墨样式，统一本地资料编辑器页签、条目选中态与分组框样式；补齐文华殿底部「官职配置」「户部度支」连续表单行距，移除武英殿空实录占位项前的 `1.` 编号并使「作品关注」勾选项与输入框底线对齐；修复 390px 窄屏下殿阁角标遮挡文字及配色切换组左缩进问题。
- 改进终端（TUI）下诏弹窗可读性：为当前焦点栏位增加 `▶`（Windows 控制台回退为 `>`）高亮指示与底部 `↑↓ 换项 · Enter 下诏 · Esc 取消` 提示，并对小终端光标纵坐标作边界保护。
- 刷新[使用指南](docs/guide.md)、[本地译文记忆](docs/memory.md)与[作品更新提醒](docs/subscriptions.md)中过时或排版未对齐的 6 张 Web 截图（`web-officials.png`、`web-dag.png`、`web-dag-schedule.png`、`web-follow.png`、`web-text-memory.png`、`web-text-memory-narrow.png`）并修正图注。
- 登记版本 `1.16.1`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.16.1 验收记录](docs/acceptance/1.16.1.md)。

## 1.16.0 — 2026-11-19

- 工部读文件可按行窗口读取（`offset` 从第 1 行起，`lines` 为行数），说明总行数和后面是否还有。窗口里返回的正文同样不超过 64 KiB。不带这两个参数时仍从开头读，超过 64 KiB 截断。越出玉玺或禁区仍拒绝。
- 授了 `write_file` 即同时有 `replace_text`：只替换文件中恰好出现一次的旧文本，按不重叠的字面次数计；找不到或多处匹配就拒绝，不模糊匹配，不删除、不改名。越界路径在其他判断之前就拒绝。改动进入原有暂存和逐段准奏。不另设玉玺代码。
- `search_code` 可限定目录、忽略大小写并分页（一页最多 50 条）。先按授权范围和禁区过滤，不搜 `target`、`node_modules`。不带新参数时仍是区分大小写的前 50 条。不做符号索引。
- `run_tests` 在 `cargo test` 未通过时另附失败测试名和断言摘录；其他命令仍只给输出末尾。命令仍由皇帝设定，仍入号舍。都察院仍按这次调用的成败核验。
- 终端下诏可选部门、查阅范围和工具，校验与命令行相同。留空范围是整个项目，留空工具是只读玉玺。
- 登记版本 `1.16.0`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.16.0 验收记录](docs/acceptance/1.16.0.md)。

## 1.15.5 — 2026-11-19

- 更正 1.15.0 的发行说明：标签 `v1.15.0` 指向 `ac67b034`，已于 2026-11-13 公开，附四个平台包。
- 准备生产资料后的下一步改到资料工具栏的「批准上下文」，与使用指南一致。
- 确定性检查的筛选与 `text qa` 实际返回的类型对齐，去掉不会出现的「人物名」。未关联人物时这道检查只看独立术语；人物仍在段旁提示里看。
- 网页译文记忆的说明改为 `local`、`deterministic` 和已授权的 `remote`。
- 命令补全补上现有的 `text` 子命令。
- `text source-update`、`read`、`preflight`、`search`、`draft-replace`、`issue`、`backup`、`restore` 和 `tmx preview`／`import` 默认打印中文摘要；加 `--json` 才输出原来的 JSON。`tmx export` 不指定文件时仍输出 TMX 正文。
- 登记版本 `1.15.5`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.15.5 验收记录](docs/acceptance/1.15.5.md)。

## 1.15.4 — 2026-11-14

- 提升 Web 译书工作台易用性：将「注音 / 着重号 / 粗体 / 斜体」工具栏移入右侧「人工译文」栏并优先检查选区，新增「下一空白段（余 N）」跳转、`已填 X/Y 段` 与空段标注、`Ctrl+S` / `Cmd+S` 保存快捷键及未建立朝廷前置提示；「资料」工具栏直接提供「批准上下文」，并补全向导重置、TBX 自动刷新、评论异常处理与自动刷新、上传文件逐个移除、全文检索回车提交与跨面板段落定位。
- 完善后端、CLI 与启动脚本体验：交稿预检改用可读章组位置并对未定稿阻塞块去重，通读页预填章节列表并区分仅保存草稿与已准奏译稿；补全 `text comment reply/assign` 与 `text tbx export/import` 的 `--json` 输出；Unix 启动脚本支持复用运行中服务与 `.ziyuan/serve.log` 诊断。
- 同步刷新[翰林院译书指南](docs/novel-translation.md)、[使用指南](docs/guide.md)及三张工作台截图，并更新版本至 `1.15.4`（不新增事件类型，不提高旧事件簿读取门槛）；本地验证见 [1.15.4 验收记录](docs/acceptance/1.15.4.md)。

## 1.15.3 — 2026-11-14

- 修正人工译稿送审校验报错：后端将 `ValidationIssue` 结构体列表按章、段聚合并合并连续空段（如`第1章 · 第3～14段`），网页端在送审确认前先定位未填写段落、高亮错误提示并滚动聚焦到首处空白输入框；同步修正送审绑定与准奏时的结构检查诊断输出。
- 全面排查并清理用户可见报错与 CLI/Web 提示中的调试格式与英文残留：修正 `DraftConflict` / `MaterialError::Conflict` 的 `Option` 调试输出（`无（尚无草稿）`）、QA `number_mismatch` 引号输出（`原文含 …，译文含 无`）、CLI `text context diff` / `text status` / `text preview` 的 `Option`/`Vec`/格式枚举输出、译文记忆结构配对错误描述及工作区写锁超时时间格式（`秒`/`毫秒`）。
- 统一 Web 前端异常提示：将资料编辑器本地暂存提示全量中文化，并为非 JSON HTTP 错误响应（如表单参数校验拒绝）补充中文状态码兜底说明。
- 不新增朝廷事件类型，不提高旧事件簿读取门槛；本地全量验证见 [1.15.3 验收记录](docs/acceptance/1.15.3.md)。

## 1.15.2 — 2026-11-14

- 调整翰林院「译稿」页签优先级：默认开启独立的「手工翻译」开关并置顶双语编辑器、章节汇总进度与组间切换，收起时自动展开「三栏对照、逐段朱批与模型译校」抽屉；「全文检索与草稿替换」及「逐段勘校」默认折叠置底并统一间距，点击检索结果可直接定位编辑段或自动展开对应对照视图。
- 合并并刷新译书文档与截图：将原 `text-projects.md`、`translation-continuity.md` 与 `novel-translation.md` 整合为统一的[翰林院译书指南](docs/novel-translation.md)，清理过时文档与早期截图，刷新 10 张 Web 界面截图，并同步更新 `README.md`、`docs/guide.md`、`docs/memory.md`、`docs/subscriptions.md` 与全仓链接。
- 不新增朝廷事件类型，不提高旧事件簿读取门槛；本地检查与浏览器布局／流程验证见 [1.15.2 验收记录](docs/acceptance/1.15.2.md)。

## 1.15.1 — 2026-11-14

- 翰林院设为独立主导航入口，工作台按译稿、资料、通读交稿、项目管理分区；保留旧译书深链接，切换分区保留编辑器与页面暂存。新增直接打开翻译工作台的启动脚本，不改变登录、批准或定稿规则。
- 翰林院工作区突出书名，段落与目录改用「第1章 · 第1段」「译稿第1组」等显示名称；内部编号保持不变，已有译稿与批注仍能对应原文。
- 完善整本 TXT 导入：网页导入请求上限由 2 MiB 提至 24 MiB JSON（匹配 8 MiB UTF-8 原文上限），超 200 段章节与超 50 条警告在预览区默认折叠并支持展开；TXT 默认按非空行分段、可选空行分段，并支持将过长自然段拆为工作段（归档原件保持原样）；CLI `text preview` 与 `text import --confirm` 同步支持 `--text-paragraphs` 与 `--split-long-paragraphs`。
- 导出 TXT、Markdown 与 HTML 成稿时，将同一自然段的连续工作段接回，避免长段拆分改变成稿分段。
- 增加手工翻译开关与上一组／下一组导航，收起编辑器仍保留草稿；送审、准奏与定稿按钮按当前稿件状态开放，避免重复送审或跳步操作。
- 复用已核对的项目数据，减少整本书切组、通读、检索和加载草稿时的重复读取；旧项目的解析警告记录保持兼容。
- 非 UTF-8 原文、术语表和翻译记忆导入显示可操作的编码提示；Windows 启动脚本修复中文与空格路径、就绪等待和错误提示，并在发行包中统一换行。
- 精简 `README.md` 与 `docs/`，移除过时的内部批次计划与临时设计草稿，统一网页入口、限制说明与文案风格。

## 1.15.0 — 2026-11-13

- 原文追加和修订可以选 UTF-8 TXT、Markdown、DOCX、EPUB。先预览，再确认。修订时段落数和所属的块必须与原来一样；拆段、合段或重排会拒绝。按 TXT 或 Markdown 导入的项目，不能再用 DOCX 或 EPUB 更新。命令行 `text import` 的纯 TXT 没有归档原件，修订时不会新建。已经有 DOCX 原件的，单章修订只接受 DOCX；已经有 EPUB 原件的，只接受 EPUB。覆盖前按内容摘要把旧原件放进原文历史。追加新章，或者项目不止一章时，已有原件保留，这次只改正文。DOCX 和 EPUB 里最多 4096 个文件，每个解开后不超过 32 MiB。已有译稿和批准不会被改掉。
- 终端「人工译稿」可以查看、改段、保存草稿、送审、准奏和定稿。送审、准奏、定稿都要再按 `y`。保存不改正式译稿。改过的字会去掉这一段的注音、着重、粗体和斜体，标记仍在网页里改。
- 译文记忆默认不联网。`local` 与 `deterministic` 都只在本机计算。远程嵌入要先 `text memory authorize`。建库时发送已授权项目里已定稿段落的原文，每次查询只发送这一次的查询文字。没授权、地址或模型变了、项目不在名单里，都会拒绝，并且不联网。不读取 `ZIYUAN_LLM_*`。`text memory search` 和 `text tm suggest` 的结果只供参考，不写入本地记忆，不自动插入，也不自动批准。
- 不新增朝廷事件，不提高旧事件簿的最低读取版本。出现索引和候选插入不在本版里。验证见 [1.15.0 验收记录](docs/acceptance/1.15.0.md)。标签 `v1.15.0` 指向 `ac67b034`，已于 2026-11-13 公开发布，附四个平台包。

## 1.14.1 — 2026-11-13

- 网页「章节导出」补上 HTML。应用层与导出接口在 1.14.0 已接受该格式；HTML 成稿保留注音、着重、粗斜体及同范围叠加样式。Markdown 仍拒绝着重号和同一范围叠加的标记，TXT 仍拒绝带标记稿。
- 网页取回原件不再套用定稿的格式与编排，固定按归档字节、逐章请求。接口仍拒绝原件的其他格式或编排。说明改为与该行为一致。
- 统一 README、当前使用指南及前端文案：保留朝廷用语，补上操作解释，区分页面暂存、草稿、准奏稿与定稿；资料预览改用中文标签，原文更新、恢复和记忆用途的说明与现行入口对齐。
- 修复窄屏下的下拉框拥挤：全书、格式和荐举官职可完整显示，表单空间不足时换行；新增三主题、五页面、弹窗与长文本的真实浏览器布局检查。
- 文本项目指南按上述能力改正 `--format txt|md|html`、扩展名，以及人工定稿的导出说明。
- `ziyuan text help`：写明 TAR 可含 HTML 定稿；连续翻译帮助补上已有的 `search`、`draft-replace` 与 `tmx`。
- 补充开发流程：推送 `work/` 或 `codex/` 书签会触发常规 CI；合并后用 `jj git fetch` 同步，已删除远端书签的本地记录按指南清理。
- 不新增事件类型，不提高旧事件簿的最低读取版本。验证与发行进度见 [1.14.1 验收记录](docs/acceptance/1.14.1.md)。

## 1.14.0 — 2026-11-12

- 完整译书工作区备份与新目录恢复：校验清单、文件哈希和审批历史，排除凭据配置、缓存及锁；备份包含全部译书项目和共用历史，不能当作单本书分享包。
- TXT 原文追加与单章修订：先预览差异和受影响块，再凭材料指纹确认；保留旧原件与旧译，结构冲突或相关任务未结束时拒绝更新。
- 跨章待查：关联原译文与相关段，记录待查、确认问题、有意异译、已解决及复核理由；依据变化后旧处置须重新核对。
- 连续双语通读与 TXT／Markdown／HTML 交稿预检；HTML 成稿保留注音、着重、粗斜体及同范围叠加样式。导出仍要求有效定稿，原件导出拒绝不适用的成稿格式及排版选项。
- 全文检索覆盖原文、现行译文、人工草稿与历史快照；草稿字面替换先预览再确认，检查修订与文学标记冲突，不自动修改批准稿。
- 纯文本 TMX 导出、预览与合并，校验语种、重复项及 XML 安全边界；翻译记忆和评论保存加锁、校验并原子写入，补齐网页管理与评论重开入口。
- 网页可向空项目导入 DOCX／EPUB／SRT，并导出有效定稿；无法保留译文标记时明确拒绝。SRT 时间轴、段落对应与导出资格同步加固。
- 修复译书资料面板窄屏横向溢出：网格子项可收缩，人物关联输入按可用宽度排列；浏览器检查覆盖三套主题与 390／768／1440 CSS 像素。
- 修正 Windows 规范路径前缀的父目录检查，备份与文档暂存可使用系统返回的真实路径；仍拒绝符号链接祖先。macOS 测试夹具先解析系统临时目录别名，再验证相同规则。
- 第二版资料勘校复用范围／可见性底座，逐段筛选术语、人工关联人物与称谓；未关联人物、未满足说话人／对象条件的规则不再提示，单段关联不会扩散到同块其他段。人物检查认可本段适用的关联术语译法。
- 确定性检查复用同一范围判定；没有人工人物／说话人关联时只检查独立术语，不自动认人。本地回顾使用尚未通过块首可见性门槛的资料时明确标注；模型请求的自动候选门槛不变。旧数组词表行为不变。
- 校正工作台与路线图的过时状态，区分已交付能力、历史规划和待核对目标。
- 支持范围、验证结果与未测项目见[翰林院译书指南](docs/novel-translation.md)及 [1.14.0 验收记录](docs/acceptance/1.14.0.md)。复杂文档版式与文学质量仍须人工核对。

## 1.13.1 — 2026-11-09

- Web 新建项目：译书页可直接创建空项目并继续原有的文件预览／确认导入，不再要求先运行 `ziyuan text init`／`import`；来源与权利仍为必填自述，观政只读，CLI 行为不变。
- 界面文案：新建项目、版本面板与导入提示按现有页面文风收紧，去掉冗长说明性句子；表单仍沿用原有衬线标题、细边框与配色。

## 1.13.0 — 2026-11-09

- 译稿版本快照：保存草稿、准奏与定稿时自动写快照（草稿／准奏／定稿三态），同状态同内容不重复；新增 `ziyuan text version list|save|compare|compare-draft|prune` 与 Web「译稿版本」面板，可对比现行译稿或人工草稿，逐段列出新增、删除、改写与标记变化。
- 版本清理：自动快照每个状态默认保留最新 3 份；`version prune` 与 Web「清理旧快照」默认只预览，加 `--yes`／再次确认才删除，手工快照默认保留。快照只是本地辅助材料，不批准、不外发、不作导出凭据。
- DOCX／EPUB 标记保留：导入不再拒绝粗体、斜体、表格与图片，并把原件保留在项目内；新增 `ziyuan text export-docx`／`export-epub`，按已定稿译稿回填原件文字，保留原有 run 标记、表格与图片。段落数不一致或输出文件已存在时整批拒绝。
- 术语表完整字段：CSV／TBX 新增类别、范围、可用起点、读音、证据、关联术语、声线与称谓规则（目标、说话人、范围、术语、备注、证据）；旧八列 CSV 仍可读，往返不丢字段。
- 本地翻译记忆与审校评论：新增 `ziyuan text tm list|add|update|delete|adopt|build` 与 `ziyuan text comment list|add|resolve|reopen|reply|assign`；记忆和评论分项目保存在本地，命中不自动替换译文，评论不改译稿、不批准。Web 本地资料面板提供列示与采纳／解决入口。
- 字幕与旧稿对比：新增 `ziyuan text import-srt`／`export-srt`（时间轴存 `srt.json`，段数与字幕数不符即拒绝）与 `ziyuan text compare`（逐段对比现行译稿与旧 PromptBlock JSON）。
- Web：译书卡片新增版本快照列表、对比与清理；本地资料文案与批准边界和当前能力对齐。
- 修复 `ziyuan text` 未路由 `termbase`／`tm`／`comment`／`concordance`／`qa`／`compare`／`version` 子命令的问题；此前这些命令会报「未知的 text 子命令」。补齐 SRT 导入导出的命令帮助。
- 依赖安全：升级 `zip` 至 9.4.2、`quick-xml` 至 0.41，清除 RUSTSEC-2026-0367／0368／0369／0429 与 RUSTSEC-2026-0194／0195；DOCX／EPUB 读写随新 API 调整，输出与测试不变。
- CI：补齐 `cargo fmt` 差异；`cargo audit` 仅余 `bincode` 未维护警告（不阻断）。Windows 上 MCP 测试的临时目录清理改为短暂重试，避免子进程句柄晚释放造成偶发失败。
- 文档：README、文本项目指南、稳定性约定、路线图与 1.13.0 验收记录同步以上边界，并加入版本面板真实浏览器截图；复杂 DOCX／EPUB 版式与真实文件往返仍未验收。

## 1.12.0 — 2026-11-09

- 向导式新建：资料面板用对话框分步创建术语/人物，自动生成 ID，默认暂定状态。
- 关联多选：人物/对象选择器支持多选并转为可移除标签；说话人保持单选。
- 文档：README 补术语表 CSV、双语检索、向导与多选说明；更新启动与本地资料流程。

## 1.11.0 — 2026-11-09

- 确定性翻译检查：新增 `ziyuan text qa` 与 Web「确定性检查」；空译、疑似未翻译、段号、重复、数字、术语、人物名。
- 术语表交换：新增 `ziyuan text termbase export/import` 与 Web 导入/导出 CSV；导入只合并本地草稿，不批准。
- 双语检索：新增 `ziyuan text concordance`，按字符相似度检索本项目已有原文/译文。
- 可用性：简易模式、关联标签、错误下一步、备份文件、新手帮助、启动脚本（Windows/macOS/Linux）。
- 不改变批准、权限或外发边界。

## 1.10.0 — 2026-11-08

- 启动：发布包內新增 Windows/macOS/Linux 双击脚本，自动初始化、启动 Web、复制登录令牌并打开浏览器。
- 关联：人物/对象/说话人的选择结果以可移除标签显示，仍支持手填与多值。
- 文档：README 增加“第一次启动（不用命令行）”。

## 1.9.0 — 2026-11-08

- 可用性（面向非计算机用户）：关联选择器与段旁提示显示人物姓名；资料差异用中文摘要与字段名；错误信息附“下一步”；新增「导出备份文件」；空资料给三步引导；冲突提示改为导出备份/载入服务器；面板内加“新手帮助（不用命令行）”。
- 文档：README 增加“第一次使用本地资料（不用命令行）”五步。
- 不含批准、权限或外发行为变化。

## 1.8.0 — 2026-11-08

- 本地资料关联：人物/称呼对象/说话人输入旁增加选择器，可直接选人物 ID 追加，仍保留手填与多值。
- 测试：新增旧快照在重新批准后仍可按版本读取的测试（回滚/重建基础）。
- 文档：关联选择器与快照保留边界见 N0 第 27 节。

## 1.7.0 — 2026-11-08

- 本地资料差异：新增只读对比（草稿修订、已批准版本与历史、术语/人物新增/删除/改动字段）；CLI `text context diff`，Web 资料面板「对比草稿与生产」。不写盘、不批准、不外发。
- 文档：N0 第 27 节记录边界；验收见 `docs/acceptance/1.7.0.md`。

## 1.6.1 — 2026-11-08

- 验证：新增真实 Chrome 复核关联端到端（v2 资料→批准→写译稿→临时关联→称谓提示）与本地 mock LLM 闭环（读 v2 context、写 zh、apply 落盘）；不改变产品行为。
- 文档：1.6.0 验收记录补两项端到端证据。

## 1.6.0 — 2026-11-08

- Web 复核：新增“重新读取（含关联）”，复用资料面板的临时关联，称谓条件在复核中按关联过滤；无关联时保留条件提示。
- 本地资料：临时关联的“人物/称呼对象/说话人”输入增加人物 ID 建议；段旁提示的术语/人物项可点击定位到原文段落。
- 文档：补 1.5.x 验收记录，重写文档目录并统一版本说明。

## 1.5.3 — 2026-11-08

- Web：段旁提示并入「临时关联」流程，去掉重复的 JSON 输入；段旁提示移到临时关联下方，改关联后点「刷新段旁提示」即可重算；文案统一为“只读、未批准、不外发”。
- 文档：README 以列表重写本地资料/段旁提示/复核关联用法，与界面用词对齐。

## 1.5.2 — 2026-11-08

- 第二版资料复核：`context.json` 导出形状加测试；`verification_with_associations` 与 CLI `--associations` 按段落关联过滤称谓规则（段旁提示的旧 JSON 输入在 1.5.3 被临时关联取代）。

## 1.5.1 — 2026-11-08

- 生产批准第二版资料（N2c）：`ContextSnapshot.glossary` 改为 `Glossary`（旧数组／第二版对象分派），生产快照、导出、勘校与批准可读 v2；新增 `ziyuan text context prepare` 与 Web“准备生产资料”，只写 `context/glossary.json`、不批准；v2 勘校覆盖术语、人物姓名/别名与称谓规则术语；旧版 1.5.0 二进制复验仍拒绝 v2。札记术语并入仍拒绝 v2。
- 文档：N2c“生产批准第二版资料”设计记录（本地草稿与生产资料分离、生产表示、批准流程、消费者改造、兼容与分批验收）；本版已按 26a/26b 实现。
- Web 段旁提示（N2b）：译书当前块显示本地资料草稿适用的术语与人物（仅 ID、段号、状态），只读、未批准、不外发；无草稿时明确说明；空关联不显示称谓规则。

## 1.5.0 — 2026-11-07

- Web：本地资料编辑器接入工作台（读取、保存草稿、校验、恢复副本、预览与临时关联/报告卡片、409、三态状态栏、焦点保持；皇帝与观政角色均经 Chrome 真实浏览器验证）。
- 测试：新增 `scripts/browser-smoke.mjs`，用本机 Chrome CDP 跑真实浏览器烟测（登录、读取本地资料、编辑器渲染、校验与截图），无 npm 依赖。
- 测试：CI 的 Node 步骤加入 `materials-model`／`materials-editor`／`materials-preview` 三份测试，本地五份共 113 项通过。
- 测试：新增 `browser-race-smoke.mjs`，两个页面同基线保存仅一个成功，另一个 409 且输入保留。
- 测试：新增 `materials-bench.mjs`（5000 条/760KB 性能烟测）与旧 CLI 兼容复验（`9f9c44dc` 通过）；双页面同基线保存仅一个成功。


- 人物／术语本地判定（N2a 首批）：新增人物可选可用起点与纯应用层范围／可见性接口，区分段内适用和块首自动候选；人物整卡按证据、术语及人物依赖闭包保守过滤，可见循环保留、未来依赖传播排除。称谓按显式人物／目标／说话人及双重范围匹配，条件词条不能绕过规则；冲突规则和暂定状态原样保留。报告仅含本地 ID、段号、状态与排除诊断，重复诊断合并段号，不生成提示正文；本批先无 CLI／Web 入口；后续 §24.8 已接 Web 本地资料入口，第二版批准与实际外发仍关闭，旧自由文本范围不执行、不自动升级。
- 上下文第二版格式与兼容底座：沿用 `glossary.json`，旧数组仍按原字节批准与导出；新增 `format: 2` 对象及人物、术语、称谓规则、范围、可用起点与证据的类型化解析，校验 ID／引用、实际章段顺序及原文短引。生产批准、快照读取、提示导出、勘校、札记并入与 Web 显示仍拒绝第二版并提示“人物／术语资料尚未开放”，拒绝前不补文件、建锁文件或留空版本目录；不自动升级旧资料，不开放编辑或外发。补旧／新 CLI 字节对照与文件／目录不变测试；不升包版本、不改事件或快照清单格式。
- Web 人工译稿：新增只读快照、章节进度与保存／送审／准奏／定稿六接口，沿用 CLI 应用层事务与修订冲突规则；Web 送审／准奏记录网页渠道，CLI 仍记本地渠道，入口复核来源。观政只能读取，四个写接口均拒绝；坏事件簿单独报错，不误报未开国。网页现可完成保存→送审→准奏（落盘）→定稿，不必编辑 JSON；TUI 仍未开放。
- Web 标记编辑器：逐段双语编辑，支持注音、着重号、粗体、斜体的选区录入、安全预览与删除；浏览器 UTF-16 选区转换为服务端 UTF-8 字节范围，校验字素、标记关系与整稿上限。保留本地冲突稿，明确选择恢复会话镜像，保存成功清理镜像；组合输入期间不重绘编辑框。编辑器按需加载，两份模块沿用令牌认证；Node 单测纳入 CI。真实中文输入法与长文性能尚未验收，导出着重号／同范围叠加仍整批拒绝。
- 只读修复：人工草稿查看与进度统计不再创建目录或缺失的锁文件，仍拒绝符号链接、非目录祖先与损坏草稿；进度使用应用层类型化读取，不将坏稿误计为未起草。补只读盘面（含目录）与鉴权回归测试。
- 文档：新增 Web 人工闭环指南，同步规划、稳定性与 README；下列历史条目的“Web 入口未开／网页只能显示”已由本批取代。未升包版本、未发版。
- 人工译稿·准奏即落盘（N1a-2c-4c-6）：`ziyuan text human approve <项目ID> <块ID>` 改为一次受管写入，按第 20.4 节次序完成锁内预检（送审绑定须在记录固定前缀内、当前来源等于绑定的前一来源、磁盘现状等于送审基准、原文／上下文／朱批未变、事件簿无残行）→ 预留奇数代次 → 发布第二版人工恢复记录 → 写 `zh.json`（同目录临时文件刷盘后改名，Unix 同步目录，Windows 跳过目录同步）→ 追加“可选一条 Clock＋唯一一条人工准奏” → 标记完成 → 偶数代次 → 移除记录。发布后任何失败保留现场并提示 `ziyuan text recovery status` 与 `finish`／`abandon`；落盘格式由冻结候选的批准目标决定，无标记的第二版候选按第一版落盘。调试构建另加三个真实中断点（发布后／写稿后／追加后），发布构建不含钩子。Web／TUI 入口未开。
- 人工译稿·请求身份与文案（N1a-2c-4c-6）：请求 ID 由草稿修订号派生（送审 `submit-r<修订号>`、准奏 `approve-<送审请求 ID>`），同一块可多轮人工流程，同请求重试幂等；终端文案统一为“已保存／已送审／已准奏（并已落盘）／已定稿”，草稿字段称“修订号”，每条回执给出完整的下一步命令，`ziyuan help` 与 bash／fish 补全列出 `text human`。
- 人工译稿·状态与导出（N1a-2c-4c-6）：状态按当前准奏来源（事件顺序最后者）分支，人工签押只对当前人工 `operation_id` 生效，模型签押只在来源为模型时生效，人工定稿让位于待准奏；新增“版本失效（人工）”状态 `human_stale`，理由含新的 `zhupi_changed`（“朱批已变”）——人工送审或定稿后原文、批准上下文或朱批变化即失效，须重新保存送审。`ziyuan text export-finished` 接受人工定稿块：纯文本同模型形状，带标记稿在 `--format md` 下无损写出（ruby／粗体／斜体），着重点与同范围叠加整批拒绝，TXT 遇带标记稿整批拒绝并提示改用 `--format md`；清单记 `source: human`。
- 恢复收尾加固（N1a-2c-3b-8）：`finish`／`abandon` 动盘前先核代次，只接受“当前代次等于记录前代次加一”或“已是后代次且记录为终态（只清理）”；人工批次的送审绑定须位于固定前缀之内；零目标仅用于同字节准奏（`before` 必须等于 `after`）；发布前（`Prepared`）记录显式继续时先在事件簿锁内核对通过再改为 `Published`；`--confirm-prepared` 用在非 `Prepared` 记录上是用法错误（退出码 2）；标记完成与放弃前锁内再核目标；`finish` 对第二版人工记录在“目标已写、准奏未入簿”补记前锁内复核来源与材料，不符拒绝且不改盘；第二版信封与人工事件行按实际字节限 8 MiB；`text recovery status` 的下一步按状态区分并写真实操作号与完整命令。模型第二版规则不变。
- Web 人工状态（N1a-2c-4c-6）：译书卡片补 `human_approved`、`human_finalized`、`human_stale` 三种徽章，复用既有配色类，标签取服务端 label；这三种状态下禁用“初译／修订／御览定稿”等按钮并给出下一步提示；失效理由除 `stale` 外也对 `human_stale` 显示，并补“朱批已变”。网页仍不能创建人工状态，只有只读显示。
- 文档：N0 新增第 22.30 节记录本批范围、行为、不做什么与本机验收；更正 22.27（准奏“不写译稿”）、22.29（`apply` 落盘、“仍未写恢复记录”、断电说法过强）、22.23 缺“落盘”一步与“入口未开”等已被取代的表述，并补注指向 22.30；20.4 “`finish` 不放行”补注说明后来改为“补记前锁内复核”；“金样”全部改称“定本”；同步更新规划、稳定性与文本指南。
- 人工译稿·`apply` 改为只读核对（N1a-2c-4c-6）：`ziyuan text human apply <项目ID> <块ID>` 保留但不再写盘，只核对“准奏时已落盘”（无未收尾恢复记录、当前来源是人工准奏、磁盘 `zh.json` 等于该准奏的 `target.after`），通过后提示下一步 `ziyuan text human finalize`；磁盘被外部改动时拒绝，不顺手重写。
- N1a-2c-4c-5f：新增 `ziyuan text human apply <项目ID> <块ID>`，把已准奏候选写入 `zh.json`，补上准奏与定稿之间的落盘步骤；送审→准奏→落盘→定稿全流程当时打通。同目录临时文件写完再改名，常规失败不留下半写目标（当时写“断电不会留下半写目标”过强）；仍未写恢复记录，文件已替换而未定稿时只能重试收尾。**已由“人工译稿·准奏即落盘（N1a-2c-4c-6）”取代**：落盘并入准奏事务并自带第二版恢复记录，`apply` 改为只读核对。Web／TUI 入口未开。
- N1a-2c-4c-5e：新增 `ziyuan text human finalize <项目ID> <块ID>`，只记定稿事实；要求磁盘 `zh.json` 已是准奏目标，未落盘即拒绝。未新增受管落盘入口（后由准奏事务并入）；定稿成功路径由应用层测试覆盖。Web／TUI 入口未开。
- N1a-2c-4c-5d：新增 `ziyuan text human approve <项目ID> <块ID>`，持锁重查来源与材料后按已发布送审写准奏事实；同请求幂等，未送审先准奏被拒。本批当时不写 `zh.json`，后由“准奏即落盘”改为同时落盘。定稿入口未开。
- N1a-2c-4c-5c：新增 `ziyuan text human submit <项目ID> <块ID>`，冻结当前草稿并发布送审绑定；同请求重试幂等；无朝廷事件簿时拒绝并提示先开国；有朝廷的成功送审与重复发布已补端到端测试。准奏／定稿入口未开。
- N1a-2c-4c-5b：新增 `ziyuan text human save <项目ID> <块ID> --file <草稿.json>`，按 `DraftSave` 只写人工草稿，修订冲突拒绝、重试同请求返回原回执；读文件与 JSON 错误改为中文；补真实命令行保存与读回端到端测试。送审／准奏／定稿入口未开。
- N1a-2c-4c-5a：新增 `ziyuan text human show <项目ID> <块ID> [--json]`，只读查看人工草稿修订号、段落与文本；不取写锁、不写盘、不推进世代。保存／送审／准奏／定稿入口未开。
- 文档：补停写确认清单：开放人工入口前须人工确认旧进程退出、备份与四步分离，并用只读检查核对锁、世代、恢复记录、写协议与项目换版；未新增入口。
- 文档：补 1.4.1 旧二进制兼容验收：对 `HUMANAPPROVED`／`HUMANFINAL` 与第二版恢复记录均拒绝并提示升级，未静默忽略。
- N1a-2c-4c-4b：人工定稿可进入本地记忆，`Origin` 增加人工来源（批准操作、事件位置、目标格式、上下文与朱批摘要）；索引格式升第二版，旧版仍可读，旧程序会拒绝新索引并要求重建。
- N1a-2c-4c-4a：状态页新增人工定稿只读状态（磁盘一致才显示）；记忆显式跳过并记录原因。人工定稿尚未收入记忆，需扩展来源与索引格式。
- N1a-2c-4c-3b：第二版标记译稿在 Markdown 下按 ruby／粗体／斜体无损写出；着重点、同范围叠加与 TXT 仍整批拒绝，不静默丢标记。未新增入口。
- N1a-2c-4c-3a：格式诊断新增 `MarkdownHtml` 只读能力：ruby／粗体／斜体可表达，着重点与同范围叠加仍不支持；正式导出未开放。
- N1a-2c-4c-2：应用层新增持锁人工定稿 API，核对工作区／项目换版、无恢复记录、当前人工来源、材料与磁盘目标后，只追加“可选 Clock＋人工定稿事件”；不写正文、不开入口。
- N1a-2c-4c-1：新增 `HumanTranslationFinalized` 事件与 `HUMANFINAL` 编码，回放更新人工签押（来源可辨、未运行模型双审）；最低读本 `1.5.0-dev.3`、会典标签 `human-finalize-v1`。定稿入口、导出与记忆仍未接；状态页遇人工定稿仍报不确定。
- N1a-2c-4b：状态页在无模型准奏、但有人工准奏且磁盘摘要一致时显示“已人工准奏（未接定稿）”；磁盘不符仍报不确定。定稿仍只认模型 writer，记忆不收人工块。
- N1a-2c-4a：`resolve_translation_source` 识别人工准奏事件，按事件顺序把当前来源记为人工并取目标摘要；模型来源规则不变。状态、定稿、导出、记忆与入口尚未接通。
- N1a-2c-3b-7：固定发布前（`Prepared`）恢复记录的处置：默认拒绝，`finish`／`abandon` 加 `--confirm-prepared` 后，目标全旧且批次未追加可放弃，目标全写且批次未追加可继续（先显式推进为 `Published` 再补固定批次）；批次已在固定位置、半批或混合仍拒绝。
- N1a-2c-3b-6：收尾流程新增仅调试构建可用的真实中断点（补事件前／补事件后／推进世代后），测试用真实子进程中止并重跑；已完成／已放弃记录在偶数代次只删记录、不再推进。发布构建不含中断钩子；`Prepared` 与正文写入中的中断未覆盖。
- N1a-2c-3b-5：第二版 model 记录共用现场判据与收尾路径（只收尾、补记固定批次、放弃与已放弃清理），空目标视为无物理文件；`Prepared` 现场仍拒绝。现有测试用构造文件状态模拟，不是真实 kill 注入。
- N1a-2c-3b-4：补齐恢复收尾终态：`Completed` + 固定批次直接清理；`Abandoned` + 未追加可重入清理；半批、目标外部改动与第二版 model 记录拒绝且不改盘。故障现场由构造文件状态模拟，不是 kill 进程注入。
- N1a-2c-3b-3：`text recovery finish` 在目标已写、事件未追加时按记录补记固定批次；`abandon` 支持目标全旧、事件未追加的第二版记录；`status` 提示奇数代次无记录的空窗。继续与放弃都在持锁下核对，冲突或批次已出现则拒绝；真实故障注入与第二版 model 支持未接。
- N1a-2c-3b-2：为第二版人工恢复记录新增“只收尾”路径：按原始前缀区分批次未追加／固定位置／半批／分歧，仅当批次在固定位置且目标已新时推进世代并清理记录；不补事件、不改正文。`complete_second_format`／`remove_second_format` 保持第二版记录，其余现场明确拒绝；显式继续与放弃未接。
- N1a-2c-3b-1：`text recovery status` 支持恢复记录第二版的只读展示（来源、项目／块／准奏请求、目标格式与下一步），第一版输出新增 `format` 字段；`finish`／`abandon` 对第二版明确拒绝且不改盘。完整现场收尾矩阵未接。
- N1a-2c-3a：恢复记录新增第二版解码分派与校验。`application.kind` 显式区分 model／human；人工来源校验准奏请求、前一来源、唯一目标与“可选 Clock＋唯一人工准奏”事件批，至多一个物理目标。旧的 `decode_record` 仍只认第一版，遇第二版报更新版本。只读解码，不写记录、不改代次／译稿，CLI 现场分类未接。
- N1a-2c-2：新增批准目标表示。纯文本仍写旧 `zh.json` 第一版字节，含注音／着重等标记的译稿写 `zh-json/2`（`ReviewCandidate` 形状）；读取按版本分派，拒绝 v1 夹带标记、无标记的空第二版、未来版本、未知字段与块 ID 不符。定稿导出遇到带标记译稿会整批提示暂不能无损保留，不再静默丢标记。不写盘、不生成批准事件、不开入口。
- N1a-2c-1：新增人工准奏事实的事件类型、请求摘要与回放回执，引用已入簿的送审绑定，记录前一来源、唯一目标与操作身份；最低读本为预留的 `1.5.0-dev.2`，会典标签换为 `human-approvals-v1`。不写译稿、不开命令／网页入口，不更新当前批准来源，也不接定稿／导出；绑定事件的日志位置仍待持锁准入核对。
- 修复 `ziyuan migrate` 的会典现行判定：此前拿内部状态标签与裸包版本号比较，本版会典也会显示「本版不沿用」；现与会话层用同一标签规则判定，文字报告不再打印内部标签。只改判定与文案，不改会典加载、重修或事件读取。
- N1a-R1：人工草稿新增译文自身范围上的 ruby、圆点着重、粗体和斜体，保存／去重／修订冲突／恢复均包含标记；检查字素边界、同范围叠加与容量，拒绝未知字段、重复、嵌套或交叉。草稿簿新写 v3，旧读写器拒绝；含标记稿明确阻断纯文本提交，不静默丢标记。不新增 UI、格式适配、批准或导出。
- N1a-2a：应用层新增纯文本人工审阅快照，完整候选检查、不可变历史、提交重试去重与草稿簿 v2 旧读写器阻断；不赋予批准／定稿资格、不新增 CLI／Web 入口。细化审批事件及恢复 v2 待实现协议；根据注音／着重号工作台需求，前置文学标记契约与验收样本，尚非富标记编辑功能。
- N1a-1：应用层新增独立人工草稿读取／保存，支持修订冲突、持久重试去重和进程重开；正文与回执同文件发布，损坏／新格式拒绝重置。不新增 CLI／Web 编辑入口，不改译稿、批准、定稿或记忆资格；本地验证与原生验收边界。
- 4A：区分历史测试结果与当前改动的适用性；成功写入或部分准奏后明确提示旧测试不再覆盖当前状态，保留历史证据与人工审批，三端提示及跨平台 CI 已通过。
- W1a：新增未发布、未接入生产的 Windows LPAC／Job 启动探针及恢复前拒绝、句柄白名单对照，原生 Windows CI 验收待完成；不表示文件／网络隔离或生产号舍已经可用，`auto`／`require` 仍失败关闭。边界见 [Windows ADR](docs/adr/0001-windows-sandbox.md)。

## 1.4.1

- 调整 Web 导入预览与原文区的 ruby 注音字号，从正文的 72% 缩为 60%；正文大小、读音与基字的配对及长读音折行规则不变。
- 文本指南改用不含危险标签的正常小说注音主图，安全测试图留在验收记录；明确区分汉字上方的注音与行内普通括号，不把普通括号自动当作读音。
- 统一 1.4 文档状态，并记录后续代码任务闭环的风险与分批计划；不包含 4A／4B／4C 的产品实现。不改变导入解析、事件格式、工具权限或审批规则，不新增模型调用。

本版是 1.4.0 的界面与文档补丁，验证及发布进度见 [1.4.1 验收记录](docs/acceptance/1.4.1.md)。

## 1.4.0

本版完善章节导入导出、显式参考与逐段勘校，并新增可解释用量账本。仍由用户逐块决定执行、准奏与御览，不自动推进整部小说。发布流程、工程证据与未验证范围见 [1.4.0 验收记录](docs/acceptance/1.4.0.md)；不据工程测试宣称文学质量或实际节费收益。

### 原文导入与注音

导入预览、Markdown 分章与可选注音的行为及限制见[第一批验收记录](docs/acceptance/1.4-first-batch.md)；各批次的历史结果不替代最终发行包验收。

- 新增 `text preview` 与带 `--confirm <预览指纹>` 的一次性导入，接受 UTF-8 TXT／Markdown；可选 `--ruby`、`--heading-level 1|2` 和按章序重复的 `--chapter-title`。先人工检查预览与警告，文件、顺序、来源、标题或选项改变必须重新预览。无选项的旧纯 TXT 命令保持不变，不追加、不覆盖。
- Markdown 默认整文件；显式分章保留标题前正文，空章或只有代码的正文拒绝。新解析跳过派生正文开头的 BOM，原件字节不变；不猜编码。注音仅显式开启，限定文本语法与简单 HTML 子集，普通括号不作注音，复杂或破损标记保留字面并报告警告，详见[翰林院译书指南](docs/novel-translation.md)。不宣称兼容完整青空或其他站点方言。
- Web 为 CLI 已创建的空项目新增文件排序、预览／警告、章名覆盖、重新预览与确认导入；原文注音安全显示，不执行上传 HTML。上传 JSON 请求上限 2 MiB；应用层新导入原文合计上限 8 MiB、清单 32 MiB，可能更早触限；48 KiB 提示块预算包含完整编码与注音字段。
- 原文段落的 `inlines` 保留配对的 `base`／`reading` 供模型参考，译文仍只写 `id`／`text`，不自动把注音复制到中文。空的新字段不序列化，旧块编码保持不变；偏移仍指向未改动原件。不保证模型质量。
- 文本项目清单外壳新写入 schema 2；新应用可读 schema 1 的旧 TXT 项目，不重解析、不改变段号或提示字节。旧 1.3 无法读取新写入的 schema 2，须升级；导入功能不新增朝廷事件。

### 成稿导出

原件取回与定稿打包的操作及边界见[导出指南](docs/novel-translation.md#原件与成稿导出)。定稿资格与下载确认共用 CLI／Web 规则，不修改审批状态。

- 分开新增 `text export-originals` 与 `text export-finished`，均支持重复 `--chapter`、`--output <new.tar>` 与 `--json`。定稿另有 `--format txt|md`（默认 txt）、`--layout chapters|book`（默认 chapters）；不指定输出只读预览文件、警告与清单。原件按归档路径去重并逐字节取回，选一章可能包含同一源文件中的其他章，不是裁剪后的原件。
- 定稿只收当前有效 `Finalized`，重查原文、译稿、已批准上下文、朱批和结构；收集前后重新读取并比较双快照。章选择始终按项目顺序，未知／重复 ID 拒绝；所选范围缺块、未定稿、退回或失效则整批拒绝，不用原文／草稿补洞。不修改审批、材料或记忆资格。
- TAR 含逐章 TXT／MD（或 `book.txt`／`book.md`）与 `manifest.json`，记录章序、来源任务／定稿、版本摘要、文件摘要、规则版本与警告。MD 模板保留块级代码及分隔线原位置，译文安全转义，不套源注音、行内样式或图片／链接目的地址；仅批准译文的结构化 ruby 与正文一致且可安全表示时输出 TXT 显式注音或 MD 简单 ruby。**原段含行内代码时 MD 拒绝**：逐段译稿没有位置锚点，不能无损回填；TXT 可导出正文，但明确警告代码／排版等损失。
- CLI 父目录须已存在，拒绝覆盖、`..`、符号链接目录链／目标和工作区 `.ziyuan`、`translations`、`.git`、`.jj` 控制目录。完整 TAR 在同目录临时文件写入并刷盘后，以硬链接单一原子发布，避免逐章落盘形成可见半本书；硬链接不可用直接失败，不退化为复制／覆盖。允许控制目录之外的绝对路径，不是文件系统沙箱；不抵御恶意目录并发替换，不承诺断电持久性。
- Web 共用资格与打包规则：章节选择、格式与编排、文件及警告预览，确认后重新检查下载；viewer 只读令牌可用。内部接口为 `GET /api/text/{id}/export`，`kind=original|finished`、`format=txt|markdown`、`layout=chapters|book`、逗号分隔 `chapters`、`preview=true`；下载为 `application/x-tar`。具体用法见[翰林院译书指南](docs/novel-translation.md#原件与成稿导出)。
- 导出功能不新增朝廷事件，不改变参考选择规则，不宣称新增文学质量收益。

### 显式选用参考

从已有有效定稿中主动选择参考，预览后确认，只将选中材料交给本次初译或修订；默认不选择。工程证据见[第三批 3A 记录](docs/acceptance/1.4-third-batch-3a.md)。

- 搜索 JSON 保留旧字段，新增 `hits[].selection`（身份、摘要、定稿来源），可组成 `ReferenceRequest` 文件；不接受任意参考正文。新增 `text references preview <项目> <块> --kind translate|revise --selection <文件> [--json]`，核对所选原译文、出处／版本、完整参考外发文本、字节数与指纹；`ReferencePreview.prompt` 是随常规任务发送的精确**额外参考材料**，不是完整模型对话。默认不选，专用接口要求 1–8 条、完整参考提示不超过 8192 UTF-8 字节，超限拒绝不截断，空选择用旧无参考流程。
- 初译／修订同时给 `--references <文件> --confirm <指纹> --submission <ID>` 才明确绑定参考；ID 为 1–128 位 ASCII 字母数字、`-`、`_`。预览不发送、下诏只入队；同目标／用途／请求／指纹与 ID 的持久重试返回原任务，同 ID 改内容拒绝。新增 `text references show <任务ID> [--json]` 查看原快照及当前／失效原因，来源失效或缓存不可用也不隐藏历史内容。
- CLI 跨项目须在文件 `authorized_projects` 中逐项列出当前与来源项目，省略或空数组默认仅当前项目；搜索的 `--project` 不代替下诏授权。该授权不是工具 ACL，不扩大文件路径、写入或网络权限。Web 只支持当前项目、拒绝跨项目授权，viewer 可预览／查看快照不可确认下诏；页面保存原提交身份供响应丢失时重试。用法与隐私边界见[译文记忆](docs/memory.md#显式选用参考)。
- 确认与提交重查来源资格及目标材料；执行在取得 scheduler worker permit **之后**、进入后端之前再核验，失效或无法核验时拒绝调用后端。`resume`、审校不自动取参考；发送后来源变化不新增依赖式准奏／御览门控或级联撤销，不把发送前检查当作文学质量保证。
- v1 事件簿增量新增 `TranslationReferencesBound`／`TRANSREFS`，最低读取版本 **1.4.0**，旧事件编码字节不变。`Task.references` 是 `serde(default)` 可选内部字段；会典 tag 增加 `-references-v1` 后缀，防止旧 1.3 通过缓存绕过未知事件的失败关闭。任务快照含所选作品原译文并保留在 `.ziyuan/court.log`，不是可删除的记忆缓存，分享事件簿及备份前须核对私密内容。详见[稳定性约定](docs/stability.md#140显式选用参考)。

<a id="14-第三批-b词证与逐段复核本地验收通过未发布"></a>
<a id="14-第三批-b词证与逐段勘校本地验收通过未发布"></a>

### 词证与逐段勘校

词证记录词义依据，勘校记录人工判断；两者保留历史，不自动成为专家结论或定稿。工程与界面证据见[第三批 3B 记录](docs/acceptance/1.4-third-batch-3b.md)。

- 新增离线 `text evidence add <项目> <块> --file <evidence.json>`、`text verification show <项目> <块>`、`text verification record <项目> <块> --file <checks.json>`，均支持 `--json`。词证是词义核对的出处和说明；严格 JSON 输入形状与六类清单见[操作指南](docs/novel-translation.md#词证与逐段勘校)。意见处理 `disposition` 与问题状态 `resolution` 独立；本块已完成审校的真实短引及本段词证 ID 可关联，模型回奏不自动成为人工结论。
- 词证与复核记录保存在项目内部 `verification.json`，只追加、不改原记录。保存必须有结构有效现行译稿及 `show` 的当前指纹（材料确认标识）；指纹绑定材料快照和项目记录序号。材料变化或他人追加记录后，请重新 `show`、人工核对并填入新指纹再保存。历史保留原译文、朱批、来源／审校与前次记录关系，显示材料是否仍适用、失效原因及前后译文，不把旧快照冒充当前复核。
- 批准词表复用 `allowed`／`scope`／`note`，只按原文命中而译文未见允许译法提示；`scope` 为自由文本，须人工判断适用性，不新增禁译清单、不判语义错译。词证来源只存文字，不自动抓取链接、不导出给模型；人工选择并入现有上下文草稿后仍须显式 `text context approve`，不自动修改批准快照。
- Web 新增「词证与逐段勘校」六项表单、「本块词证」及「复核历史（保留原记录）」，初始待查／未检查，保留输入并要求主动重新核对过期材料；viewer（只读角色）可查看，不能保存。六项文案采用言行归属、事理正反、数目分寸、前后次第、称谓名分、谐趣留白，内部 JSON 键不变，直白说明与短例见[指南六事表](docs/novel-translation.md#逐段勘校六事意见处理与问题状态分开记录)。结构通过、关联意见已处理、人工复核、有效御览定稿分别显示；不新增定稿门槛，不保证语义正确或专家终审。仍按块人工核对后再启动下一块，有争议可停下，不自动批量推进。
- 本批不新增朝廷事件；内部文件、`text` JSON、Rust API 与 Web 内部 API 不冻结，不改变现有结构检查或定稿资格。完整边界见[稳定性约定](docs/stability.md#140词证与逐段勘校)。

### 逐阶段账本与请求材料精简

只读查看已报告小计，不把未知用量填成零，也不把估价当账单。工程字节变化不代表文学质量、token 或节费收益。具体检查与对照见[第三批 3C 记录](docs/acceptance/1.4-third-batch-3c.md)。

- 新增只读 `ziyuan text usage <项目ID> [--json]`，按初译／忠实审校／文风审校／修订列出所有关联任务，含失败、撤销、旧稿与重试。执行 `ModelUsage` 按事件发生时最近的 `TaskAssigned` 模型归账，治理开销按原始事件／廷议发言所记模型归账，不用当前模型重算历史归属。详情见[账本指南](docs/novel-translation.md#逐阶段用量账本与请求材料精简)。
- `recorded_usage` 为已报告小计，`null` 为未知而非零；即使有用量或累计对账一致也不证明覆盖全部调用。`budget=null` 表示未设本件限额，不等于免费或取消朝廷、官员限额。缺模型／费率的用量单列，估价按币种分别汇总；价目为本次读取，非历史锁价。内置 DeepSeek 2026-10 价目未实时核对，缓存折扣与实际账单未知，订阅额度不等于按 token 计费。用量记录、指派尝试、工具调用都不是 HTTP 请求数；历史完整 HTTP 数及精确耗时未知。
- 运行时在既有 `abridge`（历史节略）后，为发送给模型的请求另建材料副本：仅当本次运行成功的 `read_file`（读取文件）参数与完整返回字节完全相同，才把较早副本替换为指向最新完整副本的短提示；保留工具调用／输出配对，不将替换写回原始历史。不同参数、变化重读、错误及其他工具不精简。仅本地 HTTP 模拟服务的测量不外推到真实 token、费率或小说收益。
- 不改变预算／停止策略，不减少词义核对、朱批、审校、手工分批，不自动启动下一块。首批只交付 CLI 账本，不新增 Web 表单、持久化账本文件或朝廷事件格式；既有兼容边界见[稳定性约定](docs/stability.md#140逐阶段用量账本与请求材料精简)。

## 1.3.0

新增本地译文记忆：主动查找以前御览定稿的原译文对，供人判断是否适用。已发布的 1.2.3 及以下历史保留不变。已执行的检查、发布结果与边界见 [1.3.0 验收记录](docs/acceptance/1.3.0.md)。

### 新增

- 新增内部 crate `ziyuan-memory`，提供按段号配对、记录与来源摘要、本地字符哈希、可重建索引和检索。应用层只收当前有效的 `Finalized`（御览定稿）：核对原文、磁盘译稿、已批准上下文与朱批版本，段号缺失、重复、乱序、陌生段号或空译文时整块不收。读取时重新核对资格与资料水位，退回重修或资料改变后不继续沿用旧参考。
- CLI 新增 `ziyuan text memory status|build|search`，支持 `--json`。默认只用当前项目；跨项目建库和查询都要逐个显式给出 `--project`，没有 `--all`。搜索须给 `--query`，`--limit` 默认 5、范围 1–50；建库授权不等于以后查询自动获准跨项目。
- 搜索 JSON 另有 `reference_prompt`，导出带出处与外来文书边界的参考译法，明确朱批与术语优先、不增加权限；仅供主动选用，不自动发送给模型，空结果不附参考文本。
- Web 武英殿译书卡片新增「译文记忆」：查看状态、手动重建和查询，展示原文、译文及项目／块／段出处，最多 8 条。Web 只允许当前项目；重建会替换工作区记忆缓存，不改原文、译稿或定稿状态。服务端须设置 `ZIYUAN_MEMORY_PROVIDER=local` 后重启；页面不会自动启用、建库或检索。

### 限制与兼容性

- 默认关闭；未设置、空值或 `none` 时建库与搜索明确报不可用，不冒充没有匹配。唯一可选的 `local` 使用 `char-hash-v1`，按字符与位置计算并结合相邻字符重合排序，**不理解文意，不是语义模型**；分数不是可信度或文学评分，不设自动适用阈值。
- 没有远程嵌入提供方，记忆计算不联网，不继承 `ZIYUAN_LLM_*` 的地址或密钥。正常译书调用聊天模型仍是独立流程；查询结果不会自动采纳、注入初译／修订提示、改术语表或朱批，更不会自动准奏。未完成双语盲评、连续章节质量与时间／费用对照，不声称改善文学质量或一致性。
- `.ziyuan/memory/` 仅为可丢弃并重建的查询缓存，不是原文或译稿备份；损坏、格式或计算方法不兼容、资料有变时拒绝使用并提示重建，不静默清空。查询会显示作品内容，分享终端或 JSON 时仍须核对权利。
- 既有命令不变；记忆命令为新增，不新增事件类型。内部 Rust API 与缓存格式不作稳定承诺，用法和边界见[本地译文记忆](docs/memory.md)。

### 发布与检查

- 工作区增加到十一个 crate，`release.yml` 已补入 `ziyuan-memory`，排在依赖它的 `ziyuan-app` 之前。
- 新 crate `ziyuan-memory 1.3.0` 已完成手工首发，注册表下载包的源码与已审阅提交一致；维护者已确认保存可信发布配置并撤销临时令牌。后续版本使用 GitHub 短期凭据，不保存长期发布令牌，详见[发布指南](docs/releasing.md#登记与首发要求)。
- 修正两处跨平台测试：macOS 在创建非法编码目录时提前拒绝的情况，以及 Windows 并发准奏测试里的重试判断；不放宽生产环境的写入规则。六项 GitHub CI 检查均已通过。
- [1.3.0 正式发行](https://github.com/YuuUehara/Ziyuan/releases/tag/v1.3.0)的四平台实际下载包已通过原生检查，十一个 crate 均可用；原有十项经可信发布上传，新 memory 本版因已首发而跳过。Linux 下载包符合 glibc 2.35 基线，上下文配置及记忆默认关闭／本地空库检查通过。一次 Windows HTTP 连接中断未重现，已补诊断但不声称根因修复，详见验收记录。

## 1.2.3

修复 1.2.2 遗留的两处 CI 问题，不增加功能，不改临时文件清理规则或界面。1.3 翻译记忆库仍在独立开发，不包含在本版。

- 修正跨平台测试中多余的 `mut`，恢复 Linux 的严格 clippy 检查。
- 临时文件探针按系统分别核对 `C:temp`：Windows 把它看成带盘符的路径，Linux / macOS 则把它看成普通文件名。两者都必须保留文件；新增 `../temp` 的一致拒绝检查，并逐字节核对文件未变，不放宽生产环境的清理规则。
- 版本登记为 1.2.3，内部依赖同步；事件簿仍为 v1，最低读取版本不变。保留已公开的 1.2.2 标签与下载包，不覆盖旧资产。

验收经过与限制见 [1.2.3 验收记录](docs/acceptance/1.2.3.md)。本版没有界面变化，沿用已有截图，不以旧截图冒充新功能演示。

## 1.2.2

准奏的原子替换现在带租约：进程被强杀留下的 `.ziyuan-tmp-*` 不再需要手工删除。正常写入会顺带清理每个目标所在目录里可证明陈旧的项，另有 `ziyuan text recovery temps` 清理整个工作目录，默认只预览、显式 `--yes` 才删。验收结果与未测项目见 [1.2.2 验收记录](docs/acceptance/1.2.2.md)。

### 兼容性

- 事件簿仍为 v1，**没有新增事件类型**，`readable_since` 不变（最高仍为 1.2.0），旧事件簿照常可读，无需迁移；1.2.1 及更早的二进制读本版写下的事件簿也不会因本版新增内容而拒绝。
- 新增 `text recovery temps [--json] [--yes]` 一个子命令，为新增；已冻结的子命令、参数、退出码与既有 `--json` 字段不变，已有命令的输出字段也不变。
- 新增控制文件 `.ziyuan-lease-<id>`（建在目标文件所在目录，不在 `.ziyuan/` 内），随建随删、可重建，不属于用户数据，格式暂不冻结。它只在写入期间短暂存在；读不懂或不是普通文件时一律保留，不据此删除任何东西。

### 新增

- `text recovery temps [--json] [--yes]`：列出工作目录里遗留的 `.ziyuan-tmp-*` 与其租约，默认只预览。报告分「临时文件」与「租约」两行给出候选、可清理、已删除、未删除，再逐项列出相对路径、处置与原因。退出码 0 表示这一轮完成（预览里列出可清理项时，退出码仍是 0），扫描／删除的 I/O 失败与读不了的目录为 1，用法错误为 2；「可清理 N」是待办提示，不是失败。与 `text recovery status` 在仍有未收尾写入时退 1 的约定不同，这是有意为之：`status` 的 1 意思是「状态读到了，但不能写」，清理的 1 只表示「这一轮没跑完」。
- 原子替换从建临时文件起就由一份租约覆盖，直到改名完成后才删：清理者据此判断写入者是死是活，不看文件年龄，也不信 PID。

### 修复

- 进程在落盘期间被杀会留下 `.ziyuan-tmp-*`，此前须手工删除。现在下一次受管写入会清理该目标所在目录内的陈旧项，也可用 `text recovery temps --yes` 一次清理整个工作目录。证明不了陈旧的项仍然保留并写明原因，`--yes` 不是强制删除。
- 工作区控制文件的报错原本是英文，会混进中文提示（例如「此工作区上次受管写入未收尾（workspace write generation 1 is unfinished）」）。现在一律写中文并给出下一步；拒绝写入时的提示不再把「未收尾」说两遍。

### 内部

- `apply_changes` 在落盘之前先清理每个目标所在目录内可证明陈旧的临时文件；返回值带上清理诊断。命令行与 Web 把它们打到 stderr，TUI 在状态栏那一行追加条数（「（N 项临时文件未能清理）」），路径与原因只在 `text recovery temps` 的完整报告里给。已有输出字段不变，诊断不混进 JSON 成功载荷。
- 受保护集合由未收尾恢复记录的目标路径构造，比较用 `/` 分隔的工作区相对路径；记录读不出来时整轮不清理（失败关闭），并记一条路径为 `.` 的 `Problem`。因「内容已等于新内容」被记录略过的目标不在该轮集合内。
- 清理只删通过租约核验、且同目录没有读不懂的租约的候选；符号链接、junction、目录、命名不符者与恢复记录引用项一律保留。类型与受保护路径的判断在打开任何句柄之前完成。

## 1.2.1

准奏落盘改成可恢复的受管写入：同一工作目录的多进程写操作先取工作目录锁，逐个文件原子替换，并留下恢复记录；中途崩溃后下次写入会拒绝覆盖，须先按提示完成或放弃那次写入。修复了此前「文件已写、事件未记」无从察觉的问题。验收结果与未测项目见 [1.2.1 验收记录](docs/acceptance/1.2.1.md)。

### 兼容性

- 事件簿仍为 v1，**没有新增事件类型**，`readable_since` 不变（最高仍为 1.2.0），旧事件簿照常可读，无需迁移；1.2.0 及更早的二进制读本版写下的事件簿也不会因本版新增内容而拒绝。
- 新增 `text recovery status|finish|abandon` 三个子命令，均为新增；已冻结的子命令、参数、退出码与既有 `--json` 字段不变。
- 新增内部状态 `.ziyuan/write.lock`、`.ziyuan/write.generation`、`.ziyuan/write-protocol`、`.ziyuan/recovery.json`，格式暂不冻结。旧版本不认识它们，也不会据此阻断写入；**不要用 1.2.0 及更早版本写入了受管写入的工作目录**，否则本版的恢复记录可能对不上实际状态。

### 新增

- `text recovery status [--json]`：只读报告当前受管写入的世代号与恢复记录状态，未完成时给出下一步该用哪条命令。
- `text recovery finish <操作ID> --yes`：目标文件已是新内容、或本批事件已入事件簿时，推进到偶数世代并清理记录，不再执行业务写入。记录停在「已发布」而全部目标仍是旧内容、事件也未记时**拒绝收尾**并说明两条去路（重新准奏或明确放弃），因为「一个都没写」与「写到一半」在盘上无法区分，不能替你决定。
- `text recovery abandon <操作ID> --yes`：先逐项核对全部目标仍是旧状态、本批事件未入事件簿，核对通过才放弃；目标已被改写时拒绝并提示改用 `finish`。
- 准奏（`apply_changes` / `apply_reviewed`）现在是受管写入：锁内复核世代号与恢复记录，记录意图与每个目标的改动前后摘要后才落盘，成功后再推进世代并清理。

### 内部

- 存储层新增工作目录写锁：同进程内按规范化根路径登记，跨进程用 `.ziyuan/write.lock` 的文件锁，两层共用同一个等锁预算（默认 5 秒）；五秒是等锁预算上限，不是强行终止写入的时限。
- 世代号 `.ziyuan/write.generation` 为十进制加换行，偶数表示无进行中的受管写入，奇数表示上一次没有完成。只增不减，溢出时拒绝而不是回绕。
- 写入协议标记 `.ziyuan/write-protocol` 为 `1`；内容为更高版本、损坏或不是普通文件时一律拒绝写入，并明确提示升级，绝不静默重置。
- 控制文件与恢复记录限制读取长度（控制文件 32 字节、恢复记录 8 MiB），损坏时报错而不清空。`.ziyuan` 与控制文件若为符号链接、junction 或其他非普通文件则拒绝，不对其写入。
- 原子替换：同目录临时文件（固定短名称，不受目标文件名长度影响）、刷盘、改名覆盖；不改权限位、不清只读标记，已有文件的权限在写入内容之前先复制到临时文件。Windows 遇到访问拒绝与共享冲突在独立 250 ms 预算内重试，绝不先删目标再改名。
- 恢复记录 `recovery.json` 为带格式版本与 SHA-256 校验的外壳，记录事件簿位置与历史摘要、事件批次、以及每个目标改动前后的 `sha256:` 摘要；不复制译稿或代码全文。`history_sha256` 与 `expected_bytes` 取本批追加**之前**的口径，`expected_events` 为追加**之后**应有的条数；本批是否带一条时辰在发布记录时一次定下，实际追加沿用同一决定，两者始终一致。
- 已知边界：只保证单个文件完整发布，不保证一个批次的多个文件对外同时可见；不防外部任意写入者绕过紫垣直接改文件；原子替换会生成新的文件身份，不保留所有者、ACL、扩展属性与硬链接关系；进程被杀后可能留下临时文件，需手工删除。

## 1.2.0

新增完整的小说翻译闭环（初译、审校、修订、朱批、御览、断点续做与 Web 审阅），以及独立的御笔札记；作品关注并入武英殿，并可把新章节提醒自动入兵部驿站。发布流程增加 crates.io 可信发布。验收结果与未测项目见 [1.2.0 验收记录](docs/acceptance/1.2.0.md)；长篇连续翻译的文学质量不在本轮验收范围，文档不据此声称出版质量。

### 兼容性

- 事件簿仍为 v1，新增 `TranslationLinked`、`TranslationFinalized`、`TranslationReopened` 三种事件，`readable_since` 为 1.2.0（独立发布序号 17）。1.1.0 及更早的二进制打开含这些事件的事件簿会拒绝并提示升级；旧事件簿照常可读，无需迁移。`ziyuan migrate` 报出最先要求 1.2.0 的行。
- 新增 `note` 子命令与 `text translate|review|revise|zhupi|finalize|reopen|context approve|status|resume`、`follow queue`；全部为新增，已冻结的子命令、参数、退出码与既有 `--json` 字段不变。
- `text`、`note` 的 `--json` 字段与 `.ziyuan/notes.json`、`.ziyuan/text-projects/` 的内部格式暂不冻结，变化会写进本文件；`translations/<项目>/` 是用户可见材料，不是内部格式承诺。
- 旧版本不认识这些新命令与新文件，不能用这些功能；不要把它理解成旧版能安全忽略译书数据。

### 新增

- 译书命令行：`text translate <项目> <块> [--dept works]` 导出本块材料并下工部初译诏令（只入队）；`text review <项目> <块>` 在同一批次下两件礼部只读审校（忠实度、文风）；`text revise <项目> <块>` 按朱批优先下工部统稿诏令；`text finalize` 御览定稿；`text reopen --reason` 退回重修；`text context approve` 把 `translations/<项目>/context/` 草稿校验为不可变快照 v<N>；`text status` 列出各块状态、失效原因与对账提示；`text resume [--yes]` 只为未开始的块下初译，`--yes` 才重试失败/撤销。全部支持 `--json`；初译、审校、修订等须先 `ziyuan init`，朱批与上下文批准不需要。
- 逐段朱批：`text zhupi <项目> <块> <段号> <意见>`，可用 `--clear` 清除、`--show` 查看单段或全块；按段存于 `.ziyuan/text-projects/<项目>/zhupi.json`，带版本，下诏时导出为 `zhupi.json` 并优先于审校意见。
- 御笔札记：`ziyuan note add|list|show|edit|remove|promote`，记录词语或段落的认可译法、备注与可选出处，存于 `.ziyuan/notes.json`，不需要朝廷；`promote` 只并入上下文草稿（word 进术语表，passage 进文体范例），须 `text context approve` 才生效，重复并入不重复写。
- 作品关注自动入队：`follow queue [on|off]` 默认关闭；开启后 `follow check` 与 Web 定时检查把未读新章节提醒按站名 `syosetu:<作品代码>#<章节数>` 入兵部驿站（交工部，只入队不执行），按站名去重。未建立朝廷时为 `not_founded`，入队失败不中断检查，下次再补。`follow check --json` 新增 `courier{status, queued[{notice,station,task}], already_queued, errors}`。
- Web：武英殿新增「翰林院 · 译书」卡片，按项目→章→块导航，原文、已准奏译文、待准修订三栏对照，附上下文依据、检查问题与失效原因，并可发起初译、审校、修订、逐段朱批、御览定稿、退回重修、上下文批准；只读令牌看得见但不能写，写请求回 403。卡片内另有「御笔札记」栏，可新增、搜索、并入，并注明须上下文批准。长段落在各自栏内滚动，390px 下改为上下堆叠，选中的项目与块在刷新后保持。
- 作品关注移入武英殿：`#subscription-queue` 勾选框配合「保存检查设置」开关新章节自动入队，旧书签重定向到 `#wuying`。
- TUI：诏令详情显示只读的译书关联（项目与块），不在此下诏或朱批。
- Web 字体：只用 SIL OFL 1.1 开源字体。译书原文、译文与朱批用霞鹜文楷（系统语言为日文时优先 Klee One 与日文字形），标题用思源宋体，界面文字用思源黑体，代码用内置的 JetBrains Mono（许可证随发行包附上）；中日文字体不内置，未安装时回落到系统字体，安装方法见[使用指南 · 字体](docs/guide.md#字体)。

### 内部

- 译书材料导出到 `translations/<项目>/<块>/`：`source.json`、`context.json`、`neighbors.json` 与 `zhupi.json`（本块朱批，可为空），修订另有 `reviews.json`；模型玉玺限该块目录，准奏只允许写 `zh.json` 与 `proposals/`。导出不碰 `zh.json` 与 `proposals/`，其他上述导出文件会重写，不应用于保存手改内容。
- 准奏门控接入共用 `apply` 路径：只准写 `zh.json` 与 `proposals/`；按逐段取舍后的最终字节复查结构（漏段、重复、乱序、未知段号、空译文、块声明不符），并核对原文哈希与已批准上下文版本。任何一项不过即整件拒绝，不写任何文件；修订可以只写 `proposals/`，此时要求磁盘译稿仍是此前已准奏的译文。
- 审校只取最近一轮：`reviews.json` 从上一次准奏之后下的审校中，两路各取最近一件已完成的回奏，没有则为空；非修订下诏会清掉上一轮的 `reviews.json`。
- 朱批每块按下诏时的逐段条目登记哈希（`TranslationLinked.zhupi_hash`）：初译与修订都能看到事先写好的朱批；下诏后新增或修改朱批不会被静默忽略，御览会拒绝并要求再下修订。修订稿待准奏时不能定稿；已定稿的块须先退回才能再下初译或修订。定稿事件记录当时的译稿哈希、上下文版本与朱批版本。
- 修订失败、撤销或改动被驳回不阻塞块：最近一件已准奏译文仍为现行稿，可继续审校、修订或御览；修订未改 `zh.json` 时允许准奏，块进入待御览。
- 札记并入上下文草稿时使用目录排他锁、临时文件刷盘后原子替换；并发并入不丢条目。上下文批准写入新快照，最后写清单才视为批准完成；内容未变时沿用现行版本。错误映射：磁盘与存储故障照实报为存储错误，其余前置条件与材料问题归为翰林院不准（`Translation`），不写事件簿。
- `text` 相关命令沿用退出码 0/1/2；状态与检查报告的 `--json` 输出含原因或问题，其他运行失败可能只向 stderr 输出文字错误，脚本仍须检查退出码。

### 文档

- 重写[小说翻译指南](docs/novel-translation.md)：以 1.2.0 工作流为主，说明上下文批准、初译/审校/修订、朱批时机、御览、状态与续做、模型可见材料与准奏门控；把 1.0.0 试点明确标为历史，并新增「还没验证」一节。补充作品关注只是更新提醒、不是翻译授权，以及上传模型是独立的权利审查。
- 新增 [1.2.0 验收记录](docs/acceptance/1.2.0.md)；新增[发布指南](docs/releasing.md)，说明标签、四平台验收、公开 Release 与 crates.io 可信发布。
- 更新[翰林院译书指南](docs/novel-translation.md)的「下一步：翻译」、[作品更新提醒](docs/subscriptions.md)的自动入队、[使用指南](docs/guide.md)、[稳定性约定](docs/stability.md)、[路线图](docs/roadmap.md)、README 与[文档目录](docs/README.md)。
- 发布：`release.yml` 增加 `crates` 作业，在全部平台下载包验收且 Release 公开后，用 GitHub OIDC 换取短期 crates.io 令牌，按依赖顺序发布十个 crate，已在 crates.io 的版本跳过。crates.io 不能删除版本，只能 yank；可信发布须逐 crate 先在 crates.io 配置，且要求 crate 已存在，故首个版本须手工用 API token 发布。若 1.1.0 从未发布，需先手工补发；该作业只发布当前标签的版本，不回溯旧版本。

## 1.1.0

新增两组独立工具：本地原文整理与候选译稿结构检查（`ziyuan text`），以及 syosetu 作品更新提醒（`ziyuan follow` 与 Web「作品关注」页）。它们不需要朝廷或模型配置，不下载正文、不自动翻译、不向外推送。原有命令、事件簿和 `--json` 字段不变。验收结果与未测项目见 [1.1.0 验收记录](docs/acceptance/1.1.0.md)；本机程序连接真实 syosetu 接口时曾超时，联网只经独立工具确认接口字段。

### 兼容性

- 事件簿仍为 v1，本版无新增事件；含 DAG 的事件簿最低读取版本仍为 `1.0.0-rc.2`。登记独立发布序号 16（`1.1.0`），不重编号历史版本。
- 新数据另存于 `.ziyuan/text-projects/` 与 `.ziyuan/subscriptions/`，带格式版本；`text`、`follow` 的命令、参数与退出码只增不改，其 `--json` 字段与内部文件格式暂不冻结。

### 新增

- 网页新增独立「作品关注」页：添加 syosetu 作品链接或代码、手动检查、查看首次记录与每部检查失败、更新提醒及显式标为已读；只读令牌只能查看。可选服务器定时检查默认关闭，默认每 30 分钟、最短 15 分钟，浏览器关闭不影响服务端检查；Web 服务停止后不再检查，在途请求最多约 30 秒完成。官方信息最长约 2 小时延迟，不下载正文、不调用模型、不向外部推送；自动测试使用假数据源，浏览器人工操作使用明确标记的测试作品，未冒充真实 API 验收。
- 命令行新增独立离线的 `ziyuan text` 子命令：`text init` 记录标题、原文语言（ja / en，译入 zh-CN）、来源与用户权利声明并打印项目 ID；`text import <项目ID> <章节.txt>...` 按给出顺序一次性导入，重复导入被拒绝；`text show` 先核对原文副本再列出章节、段落与提示块；`text check <项目ID> --candidate <译稿.json> [--block <提示块ID>]` 检查候选译稿结构，提示块默认取自译稿的 `block_id`，未通过时仍输出报告并以退出码 1 结束。全部支持 `--json`；不需要 `ziyuan init`，不打开事件簿、不读模型配置、不联网。检查只看结构，不评判译文质量。
- 命令行新增独立的 `ziyuan follow` 子命令关注 syosetu 作品：`follow add <作品链接|作品代码>` 只写本地列表、不联网，已关注的不做改动；`follow list`、`follow remove <作品链接|作品代码>`；`follow check` 手动向固定的官方作品信息 API 查询，分别报告首次记录基线、新提醒、无变化、冷却中（60 秒）、未轮到与失败的作品，每次最多 50 部并列出未检查的作品代码，有作品失败时仍输出报告并以退出码 1 结束；`follow updates [--all]` 默认只列未读提醒，`follow read <提醒ID>` 标为已读。取消未关注的作品或标记不存在的提醒退出码 1（`--json` 输出 `"found": false`）。全部支持 `--json`；不需要 `ziyuan init`，不打开事件簿、不读模型配置、不下载正文，也不在后台自动检查。自动测试只用本地状态和假数据源，未连接真实 API。

### 内部

- 关注检查接入 syosetu 官方普通作品 API，仅向固定 HTTPS 地址查询标题、作者、章节数及作品时间，不跟随重定向或返回链接，不读取账号、Cookie 或环境代理；单批最多 50 部，显式设置 `lim`，总超时 30 秒、响应上限 2 MiB。日本本地时间严格校验后换算 UTC，缺失、限流、超时、损坏响应只记每部错误，保留基线与未读。普通 API 无法取得 R18 和搜索排除作品；官方说明信息反映平均约 5 分钟、最长约 2 小时，不保证实时，也不把评分或系统更新时间当作内容更新。
- `ziyuan-app::subscriptions` 新增独立的本地作品关注服务：离线增删列表、首次检查只记基线、稳定提醒 ID 与显式已读；更新检查不清未读，异常倒退保留最后可信观察。状态以带锁、有版本和大小上限的 JSON 原子保存；短事务领取可过期租约，联网时不持锁，删除后重加不会接纳旧请求。定时默认关闭、间隔默认 1800 秒且最短 900 秒，手动冷却 60 秒，失败按 1800 / 3600 / 7200 秒退避。CLI 与 Web 入口见上，不下载正文、不调用模型。
- 文本项目候选译稿检查 API 接受显式 v1 JSON 段号/文本结构：一次报告漏段、重复、顺序、陌生段号、空文本及错误提示块，拒绝损坏或更新格式；先核对已存原文哈希，不保存候选、不改清单，不声称译文质量合格。报告与预览结构可序列化，由 `text check` 输出。
- `ziyuan-app::text_project` 新增独立离线文本项目 API：记录来源与用户权利声明，按给定顺序一次性导入 UTF-8 TXT，保留原始字节、SHA-256 与自然段字节范围；带锁的清单原子发布，失败不展示部分章节。稳定段号与默认不超过 48 KiB（含序列化包装）的提示块分开保存，超大单段明确拒绝；原文合计会使项目记录超过 32 MiB 时，在写入任何文件前报错并提示拆成多个项目。不调用模型或朝廷；文件系统检查不保证防住恶意并发换路径，CLI 入口见上。
- `ziyuan-storage` 新增 `JsonFile`：带格式版本与修订号的 JSON 状态文件，文本项目与作品关注都用它保存状态。固定独立锁文件、有上限的等锁、锁内读改写；读写同一字节上限，经同目录临时文件刷盘后原子替换，序列化或保存失败时保留旧状态；损坏或由更新版本写入的文件报错，不会重置。

### 文档

- 新增 [1.1.0 验收记录](docs/acceptance/1.1.0.md)，分开列出已通过、联网情况和未测项目。
- 新增作品关注教程，说明首次检查、未读管理、冷却与失败、Web 服务运行要求、只读权限及直连限制；补充新文件的版本与安全说明。真实浏览器验证添加、已读、取消、设置保存、只读请求拒绝及 390px 布局，不能代替本机真实接口验收。
- 新增本地文本工具教程，含 PowerShell／Bash 示例和候选译稿格式；在不配置模型、不建立朝廷的独立目录实际走通新建、导入、查看和检查。
- 审阅已有 README、使用指南、小说翻译指南、路线图与安全说明：把安装和最短操作提前，增加常用称呼解释与 PowerShell 示例，将截图来源移到指南末尾；澄清预算不是账单硬上限、管理与只读令牌泄露的区别，以及 1.1.0 首批功能和长期翻译安排的区别。
- 确定 1.1.0 的首批范围：本地文本导入、分块与译稿检查，syosetu 作品更新提醒，以及用户文档简化。完成进度见本节各项，不包含自动下载正文、自动翻译或外部推送。

## 1.0.0

首个稳定版：以已测试的 rc.4 运行时为最终基线，不新增功能。汇总候选期已交付的受控写入与逐段审批、预算预留、外发恢复、DAG 分办和 CLI / Web / TUI 审阅；真实模型及发布包证据见 [rc.2 历史验收与后续解决](docs/acceptance/1.0.0-rc.2.md)和 [rc.4 发布包验收](docs/acceptance/1.0.0-rc.4.md)，不把候选版测试冒充本版下载包测试。

发布流程先保留草稿；Linux、Intel / Apple Silicon macOS、Windows 各自在原生 runner 重新下载上传包并验收，全部通过才公开。常规 CI 也运行共享离线验收脚本，Linux 保留强／弱 GLIBC 引用与启动检查。

### 兼容性

- [稳定性约定](docs/stability.md)正式生效：CLI 子命令与参数、列明的 `--json` 字段、退出码、环境变量和配置／事件格式只增不改；包括 `ZIYUAN_CONTEXT_TOKENS` 与 `ZIYUAN_DELTA`。库 crate 的 Rust API、Web 页面及其内部 API、缓存和人类可读措辞不在冻结范围内。
- 事件簿仍为 v1，新版可读旧事件簿；本版无新增事件或必填字段，含 DAG 的事件簿最低读取版本仍为 `1.0.0-rc.2`，不会仅因用 1.0 打开就要求升级。正式版登记独立发布序号，不重编号历史版本。
- ChatGPT 订阅登录与 HTTP MCP（Streamable HTTP）继续为实验性，仅模拟服务测试，不承诺其行为或凭据格式兼容；本地 stdio MCP 不受此例外影响。OpenAI 真实账号仍未经实测。
- Rust 最低版本仍为 1.89；Linux GNU 发布包沿用 Ubuntu 22.04 / glibc 2.35 基线，rc.4 已解决 rc.3 的 `GLIBC_2.39` 弱引用警告。macOS 与 Windows 保留现有支持范围；Windows 需隔离的执行仍 fail closed，只有显式 `ZIYUAN_SANDBOX=off` 才绕开号舍，见 [ADR-0001](docs/adr/0001-windows-sandbox.md)。

### 已知风险与范围

- 已记录的 `cargo audit` 结果为零已知漏洞，但间接依赖 `bincode 1.3.3`（由语法着色依赖 `syntect` 引入）仍有停止维护警告 [RUSTSEC-2025-0141](https://rustsec.org/advisories/RUSTSEC-2025-0141.html)。警告未忽略；零漏洞不等于零风险，后续须跟踪上游维护与替换评估，本版不为消除提示而冒险改动依赖。
- DAG 创建后不可改写，不保证任意工具调用恰好一次；上游失败或驳回不自动重试，下游只读取准奏后的产物。多日停机、任意并发竞争、系统断电和所有 Linux 发行版均未获全面验证。
- 日／英小说翻译已有短样本实测；长篇分块、断点续做和连续章节文学质量验收仍为 1.1 计划。软件的 MIT / Apache-2.0 许可不授权第三方文学原文、译文或书库品牌，上传与再分发权利须另行核对，见[场景指南](docs/novel-translation.md)。crates.io 仍未发布。

## 1.0.0-rc.4

第四个 1.0 候选版：修复 Linux GNU 发布构建基线，开放上下文节略阈值配置，并补充日英小说翻译场景指南。事件格式与最低读取版本不变；仍为预发布，不替代稳定版。

- Linux GNU 发布构建固定 Ubuntu 22.04 / glibc 2.35 基线；常规 CI 和打包前共享检查全部强/弱 GLIBC 版本需求并实际启动二进制，拒绝超出 2.35 的引用，避免较新 runner 给发布包带入 GLIBC_2.39 弱依赖警告。已发布 rc.3 包不被替换。
- 可用 `ZIYUAN_CONTEXT_TOKENS` 配置旧工具输出的节略触发阈值（正整数，默认 48000），CLI / Web / TUI 启动时读取；Rust 后端提供 `with_context_tokens`。保留既有默认 API，不改变服务商硬窗口、度支预算、最近四份输出保护或单次文件读取上限。
- 新增日语《罗生门》与英语《爱丽丝梦游仙境》短样本的真实工具翻译、校对和准奏记录及[场景指南](docs/novel-translation.md)，明确版权、分块、上下文配置与文学人审边界。

## 1.0.0-rc.3

第三个 1.0 候选版：补齐 DAG 创建入口与准奏交接，统一 delta 主题和排程框体。真实模型、GitHub 外发恢复、CRLF 多文件取舍及进程中断补验见 [验收记录](docs/acceptance/1.0.0-rc.2.md)。事件格式与最低读取版本不变；仍为预发布，不替代稳定版。

- DAG 自定义入口：CLI `split <ID> --plan <JSON文件>` 与 Web「御定排程」可创建依赖、期限、次数、度支、约定产出、批红要求及节点键；依赖采用本批从 1 起的节点序号，统一治理校验，写任务按稳定拓扑顺序补齐串行边。相同方案重试复用原子任务 ID、不追加事件，变更方案拒绝；不提供已创建 DAG 的改写，不承诺任意工具调用去重。见 [输入示例](docs/examples/dag-plan.json) 和 [DAG 边界](docs/dag.md)。
- 修复写任务交接：上游执行完成但改动尚未准奏时，下游继续受阻；只有无改动或改动已准奏落盘才满足依赖。驳回改动也不放行，避免下游按旧文件产出冲突提案；绝不自动应用未经批准的改动。
- git-delta 默认采用 A「天青」：低饱和增删底色、词级强调与明确加减号；B「青绿」保留纸面底、强调行号和词级变化；C「墨分」用灰阶与符号区分。Web 随总体主题切换并分别缓存；TUI 沿用默认方案的深色配色，CLI 仍尊重用户 git 配置。
- Web 排程表单沿用现有主题、细框与输入样式，固定标题和操作栏、正文独立滚动；窄窗口按钮换行，错误不清空草稿。新增配色与排程截图，记录真实模型交接复验及尚未完成的 rc.2 验收项。

## 1.0.0-rc.2

第二个 1.0 候选版：奏本审阅升级、可选 git-delta 渲染与 DAG 分办。新增 `DAG` 事件的事件簿至少需要本版读取；旧事件簿仍可读。此版为预发布，不替代稳定版；正式版前须补做 rc.2 的真实模型全链路验收。

### 新增

- 分办支持 DAG 依赖与排程字段：有写权的子诏令自动串行，只读子诏令仍并行；依赖未完成时不派工，上游失败或撤销不会触发自动重试。受阻关系可在 CLI `--json`、Web 与 TUI 查看；期限或尝试次数用尽时记为失败，约定产出附入承办与汇总提示，内阁制可要求子诏令另行批红。
- DAG 边界：目前只有自动分办可直接使用，尚无 CLI / Web 自定义依赖与排程字段的编辑入口；节点幂等键仅落盘，不代表任意工具调用已具备去重保证。见 [DAG 排程速查](docs/dag.md)。

### 改进

- 奏本审阅（Web）：改动可在「统一」与「左右」两种视图间切换，两边行号、着色与词级标记出自同一份预览；多文件时先列文件树（新建/改写、`+N −N`、原文已变），点文件名跳到该处；各文件标出呈报时原文的 `base_hash`（新建文件注「无原文」）；每段标明处置（待准、已准、驳回）。`--json` 与 `/api/state` 的改动各文件多了 `additions`、`deletions`，各段多了 `status`（`pending` / `approved` / `rejected`）。
- git-delta 渲染：设 `ZIYUAN_DELTA` 为 [git-delta](https://github.com/dandavison/delta) 可执行文件的路径（未设则找 PATH 上的 `delta`），Web 奏本可选「delta」渲染（统一或左右），TUI 按 `z` 在内置、delta、delta 并排间轮换，`ziyuan diff` 在终端中经 delta 显示（`--side-by-side` 并排，`--plain` 不经 delta；管道输出照旧是统一 diff）。同名程序不止一个（如 Zed 的 Delta CLI），故以 git-delta 的参数实跑一小段差异来确认，不认的当作没有 delta，回退内置预览。段的划分、段号与逐段准奏不变，delta 只管呈现。新接口 `GET /api/tasks/{id}/changes/delta?side=&width=&light=` 逐段返回 HTML。

### 文档

- 更新 rc.2 Web 总览与工部奏本截图，补上内置/真实 git-delta 的统一与左右视图、DAG 受阻截图；指南注明截图版本和模拟模型来源。路线图补充正式版验收、DAG 配置入口与小说翻译试点计划。

## 1.0.0-rc.1

1.0 的候选版：号舍缺席时 fail closed、并发预算预留、外部副作用幂等、审阅即所准，并以 DeepSeek 跑通驿站到草稿 PR 的全链路验收（[docs/acceptance/1.0.0-rc.1.md](docs/acceptance/1.0.0-rc.1.md)）。rc 期间只修清单内的阻塞缺陷。

### 变更

- 号舍 fail closed：`ZIYUAN_SANDBOX=auto`（默认）没有号舍时（Windows、未装 bubblewrap）`run_tests` 拒绝运行，不再照常运行并注明；与 `require` 相同。确认风险后设 `ZIYUAN_SANDBOX=off` 才不入号舍运行。拒绝时返回稳定错误 `haoshe::SandboxUnavailable { platform, operation, reason }`，外藩拒绝启动时也用它（见 ADR-0001）。

### 改进

- 度支预留与结算：并发诏令每次调用模型前向国库预留「预计输入 + 输出上限」（输出上限至多 8192），调用后按实际用量结算并释放，不再同时花同一笔余额；余额被别件预留完时等其结算再试。已答复而服务端未报用量的按预留额记账，调用失败的不记。预留只在本次执行的内存中，重启后由事件簿的用量重算。度支仍是软上限（实际用量可超出预留）。
- 审阅即所准：改动预览带版本（`changes.version`，各文件另有原文的 `base_hash`，均为 SHA-256），Web 准奏时回传版本，与服务端记下的改动不符（如页面来自别的项目）即拒绝（409），一处也不写。原文自呈报以来被别处改动的文件在 Web、TUI 与 `--json`（`stale`）中标「原文已变」，Web 不再给准奏按钮。核对逐字节进行：只改行尾（CRLF/LF）或改成非 UTF-8、二进制内容都算被改动。
- 外部副作用可安全重试：回奏评论与草稿 PR 外发前先在事件簿记下意图与幂等键（新事件 `DISPATCHED`），送达后的 `REPLIED` 行尾带同一键。中断后重试时先在远端按键查找（评论里的 `<!-- ziyuan-op: … -->` 标记、PR 正文标记与分支提交的 `Ziyuan-Op` 尾注），找到就补记、不再发第二次；分支或 PR 被别人占用则报错，不覆盖。`apply --commit` 重试时按 `Ziyuan-Edict` 尾注认出近来已有的提交，不再重复提交；落盘写到一半中断后重试，已等于改后内容的文件跳过、续写其余。旧版写的事件簿照常可读；含新事件的事件簿要 1.0.0-rc.1 起才能打开，0.10 及更早版本提示升级；`ziyuan migrate` 照此报出所需版本（序号与版本号对照见 `ziyuan_storage::RELEASES`）。
- 字号：号不再人人都有，约半数官员无号，有无按官员 ID 伪随机决定（同一 ID 结果不变）；无号处在界面作「无」，易名把号写作「无」即去号。

### 修复

- 落盘后未能提交（如未设提交者）时，重跑 `ziyuan apply <ID> --commit`（或 Web 再点「准奏并提交」）只补提交，不再报「没有待决改动」；已有同一尾注的提交则认作已提交。
- `ziyuan officials` 与易名的回复中，无号官员的号作「无」，不再空着。

### 文档

- README 新增「平台支持」表（Linux、macOS、Windows 的常规功能与号舍）；CI 的平台作业改名，分开写明「Windows · 功能可用 · 号舍暂缺」。
- ADR-0001（[docs/adr/0001-windows-sandbox.md](docs/adr/0001-windows-sandbox.md)）：Windows 号舍支持政策。v1.0 在 Windows 支持常规功能与只读工作流，需隔离的受保护执行 fail closed；预留 `ziyuan-sandbox-windows` 扩展点。SECURITY.md 与路线图同步标注。
- 冻结 1.0.0-rc.1 验收清单（[docs/acceptance/1.0.0-rc.1.md](docs/acceptance/1.0.0-rc.1.md)）：RC-01..07 逐条退出条件与阻塞缺陷类。

## 0.10.0

号舍（进程级沙箱）、可按域名放行的门吏代理、带语法着色的改动预览，以及奉天门「三殿分区」改版。

### 新增

- 改动预览：Web 与 TUI 的工部奏本带原、新行号，按语言着色（syntect），成对的删、增行只标出真正改了的字词（similar）；整行重写不逐词标。`--json` 的改动另增 `hunks` 字段。
- 号舍：`run_tests` 关进操作系统的沙箱（Linux 的 bubblewrap、macOS 的 Seatbelt），不能联网，只能写测试副本，读不到 `~/.ssh` 等凭据目录；结果注明是否入了号舍。新环境变量 `ZIYUAN_SANDBOX`（`auto` / `require` / `off`）。
- 外藩入号舍：`.ziyuan/mcp.json` 中本地服务可写 `haoshe`（`true` 或 `{ "network": false, "write": [...] }`），只能写临时目录与所列目录；号舍不可用时拒绝启动。
- 号舍按域名放行：`ZIYUAN_SANDBOX_ALLOW`（`run_tests`）或名册的 `"network": ["域名", ...]`（外藩）。号舍仍断网，只经本机的门吏代理转递名单上域名的 HTTP(S)，其余回 403，被拦的域名记入测试结果。Linux 须装 socat。

### 改进

- 奉天门改版「三殿分区」：左栏分殿（奉天殿诏令、华盖殿朝堂、文华殿百官、武英殿实录、起居注），各殿有自己的地址；奉天殿左列诏令（可筛「待理会」等），右为所选诏令的全文。分区只靠留白与细线，强调色只有诏令编号与「采纳」上的一枚朱印。配色三套可在页首切换：汝窑天青（默认）、墨分五色、青绿山水。API 不变。

## 0.9.0

冻结前收尾：契约测试守住稳定性约定，补上 `--version`、安全说明与依赖审计。

### 新增

- `ziyuan --version`（亦可 `version`、`-V`）。
- [SECURITY.md](SECURITY.md)：各道边界能挡什么、挡不住什么，以及报告漏洞的渠道。

### 改进

- 契约测试以黑盒方式核对稳定性约定：`--json` 的冻结字段、退出码、帮助列出的子命令与环境变量。
- 稳定性约定单列「实验性」：ChatGPT 订阅与 HTTP 外藩只用模拟服务测过，1.0 起不承诺兼容。
- 帮助补列 `ZIYUAN_CONFIG_DIR`；CI 增加 `cargo audit` 依赖审计。

## 0.8.0

朝堂缺位时吏部荐举人选，由皇帝确认任命。

### 新增

- 缺位荐举：朝堂缺位时，吏部从闲居（未任官、未革职、不在降级期）且专长相符的官员中按考绩荐举一位；CLI 给出现成的 `appoint` 命令，Web 朝堂可点「任命」并经确认，TUI 百官页显示荐举人选。无人可荐时提示先招募。荐举只是建议，不写入事件簿。

## 0.7.1

开国即设六部尚书、朝堂缺位有提示；补上真实模型实测中发现的两处小问题，修正文档。

### 改进

- 只读工具 `list_files`：授了 `read_file` 即可列出范围内的文件（含暂存的新文件），官员不必再靠搜索猜文件在不在。随 `read_file` 授予，玉玺与事件簿不变。
- 都察院复核写权诏令时，提示中写明 `write_file` 只是暂存、改动处于何种状态（待准奏、已落盘、已驳回），御史不再把「改动未落盘」当作与工具记录矛盾。
- 开国即设户、礼、兵、刑四部尚书（#7–#10），六部诏令开箱即可承接，礼部修 CHANGELOG 不必先招人；左都御史仍由皇帝任命。
- 朝堂缺位提示：`init`、`court`、Web 朝堂与 TUI 百官页列出空缺的官职及其影响（如无协调者则诏令无从派工、左都御史空缺则无人复核），附补缺命令。

### 文档

- 修正设计文档与使用指南中过时的说明（玉玺上限、写权审批、重试与度支等早已实现；Web 下诏可授外藩；用量附花费估算），设计文档按主题分条。

### 兼容性

- 开国阵容只影响新建的朝廷；旧事件簿照常回放，官员编号不变。新朝廷招募的第一位官员编号为 #11（此前为 #7）。

## 0.7.0

v0.7 是 1.0 的候选：外藩可走 HTTP，接口命名清理完毕并写下稳定性约定，官员添了字号、可以易名。

### 新增

- 外藩扩容：`.ziyuan/mcp.json` 可用 `url` 登记 Streamable HTTP 的 MCP 服务，请求头中的 `${VAR}` 取自环境；明文 http 只许本机地址。`ziyuan mcp` 列出每件工具的参数说明。
- `migrate`、`flags`、`mcp` 支持 `--json`。
- [稳定性约定](docs/stability.md)：写明 1.0 起冻结的接口与不在冻结范围内的部分。
- 字号与易名：官员各有字与号（默认由官员 ID 而定）；`ziyuan rename <官员ID> [--name] [--courtesy] [--art]` 中途改名、改字、改号（如徐珵改名徐有贞），Web 百官表有「易名」，TUI 百官页按 `m`。`officials --json` 增加 `courtesy`、`art` 字段。新事件 `RENAMED` 须 v0.7 起方能读。
- 使用指南补充截图：TUI 起居注与易名、Web 朝堂、考成簿、度支奏销与起居注。

### 改进

- 「恢复默认」统一写 `default`：`ziyuan budget … default` 取消限额（旧写法 `none` 仍可用）。
- 退出码区分用法错误（2）与运行中出错（1）；此前一律为 1。
- 帮助的说明列对齐，补列 `ZIYUAN_LLM_PROVIDER`、`ZIYUAN_TZ` 与 GitHub 相关的环境变量。
- Web 朝堂各部的派工路线等高排列，不再因某部路线折行而参差；户部度支等数字输入框与其他输入框同色同式。

### 修复

- TUI 文字互相覆盖：`·`、`—`、`…`、`→` 等宽度有歧义的符号在中文终端里占两格，ratatui 按一格排版，后文被挤开或盖住；终端界面改用 ASCII 代替。启动前打印的「执行后端：…」也会残留在不支持备用屏的终端里，现于进入界面时先清屏。
- TUI 页头由「奉天门」改为「紫禁城」（奉天门是 Web 界面）；输入框的底栏只在下诏与招募时提示 `Tab 换部门`。

### 兼容性

- 新增事件 `RENAMED`（易名）：v0.6 及更早的版本读到含易名的事件簿会提示升级，`ziyuan migrate` 指出最先要求 v0.7 的一行；未易名的事件簿旧版照常可读。
- `ziyuan budget … none` 仍可用，推荐改写 `default`；用法错误的退出码由 1 改为 2。

## 0.6.0

v0.6 补齐与落实：各前端用得上，长期跑得动，真实环境验得过。

### 新增

- ChatGPT 订阅接入：`ziyuan login` / `logout`，`ZIYUAN_LLM_PROVIDER=chatgpt` 改走 Responses API，计入订阅额度。
- 准奏落盘进版本库：`ziyuan apply --commit`（Web「准奏并提交」、TUI `m`）只把本诏令写入的文件记为一个 jj 或 git 提交，说明含 `Ziyuan-Edict` 尾注；草稿 PR 用同一说明。
- 《大明会典》：每满 5000 条事件修一部快照（`.ziyuan/huidian`），打开时从会典接着回放；整本事件簿只在看起居注时读入。`ziyuan migrate` 显示会典状况。
- 事件簿版本与兼容：`ziyuan migrate` 检查本版能否读、打开它至少要哪一版；新版保证读得回 v0.1–v0.5 写下的事件簿。
- Web 与 TUI 追上 CLI：Web 可开关常朝、授外藩（MCP）、修 CHANGELOG、检索实录、一键回报 GitHub；TUI 补上复勘、平反与实录。
- 观政令牌：`ziyuan serve --viewer` 另发只读令牌（`.ziyuan/web-viewer-token`），凭它只能查看朝廷、起居注与实录，写请求一律 403。
- `ziyuan github pull --tools … --scope …` 给驿传诏令授工部写权，驿传诏令才能开草稿 PR；回奏如实写明改动状态与草稿 PR 链接。

### 改进

- 长期运行：Web 只列待理会与最近 50 件诏令，起居注限条；1 万件诏令时页面由 1.7 秒降到 14 毫秒。
- 内存：回奏全文共用一份、事件枚举瘦身、逐行读事件簿；5 万件诏令时 `serve` 常驻由 648 MB 降到 335 MB。
- 实录检索：5 万件时由 1.4 秒降到 0.01–0.12 秒，结果不变。
- 代码结构：各 crate 的巨型 `lib.rs` 按衙门与职能拆成模块，对外 API 不变。

### 修复

- Windows：`run_tests` 改用 `cmd /C`；`search_code` 返回的路径统一用 `/`；截断事件簿残行不再报拒绝访问；Web 令牌改用系统随机数生成（原先读 `/dev/urandom`，`ziyuan serve` 在 Windows 上无法启动）。
- zsh 补全：修正加载报错与含冒号的官职代码补不出。

### 兼容性

- v0.6 没有新增事件类型，v0.5 可读 v0.6 写下的事件簿；会典（`.ziyuan/huidian`）只是缓存，旧版忽略它，删去也无妨。

## 0.5.0

v0.5 让紫垣从演示走向日常可用：自己转得起来、记得住前事、接得上外界。

### 新增

- 常朝：`ziyuan run --watch` 常驻执行，入队与驿传的诏令随到随办，办完自动请都察院复核（`--no-censor` 可关）。
- 起居注可查：`ziyuan history` 按诏令、官员、事件类型与时间筛选，支持 `--json`；Web 起居注可筛选，TUI 显示时间；模型调用的 trace ID 记入事件簿。
- 翰林院修史：已结诏令归档为实录，`ziyuan records [检索词]` 可查；承办官员可用只读工具 `search_records` 查前例，票拟与廷推附上相关实录。
- 刑部复勘与平反：`ziyuan recheck` 请刑部官员复勘关键词检出（维持或误报），`ziyuan acquit` 平反后不再妨碍司礼监代批；Web 密报框可复勘、逐处平反。
- 兵部对接 GitHub：`ziyuan github pull` 让带标签的 issue/PR 与成员的 `/ziyuan` 评论入队，`github reply` 把已评定的回奏写回评论，`github pr` 把准奏的改动开为草稿 PR。
- 礼部修 CHANGELOG：`ziyuan changelog` 据提交与实录起草，写权限只限 `CHANGELOG.md`，准奏后落盘。
- 外藩朝贡：`.ziyuan/mcp.json` 登记 stdio MCP 服务，`--mcp` 按服务或逐件授权，默认不授，受官职上限约束。
- CI 与发版：GitHub Actions 跑 fmt、clippy、测试与 smoke，检查 Rust 1.89，覆盖 macOS 与 Windows；推送标签即发 Release 并附 Linux、macOS、Windows 预编译二进制。

### 改进

- 小模型适配：授了工具却一次未查就回奏的，发回重办一次；系统提示要求先查后奏。
- 驿站名上限放宽到 80 字。

### 兼容性

- v0.5 写入的事件簿含时辰等新事件，v0.4 及更早版本读取时会提示升级；v0.5 可直接读旧事件簿。

## 0.4.0

v0.3 让朝廷能办事、能分工、能互相监督；v0.4 让它办得稳、花得明白、不被带偏。

### 新增

- 户部度支：皇帝为每件诏令、每个官职或整个朝廷设定 token 上限，用尽即停支并记入事件簿；「度支奏销」按用途、模型、承办官员汇总花费。
- 刑部与锦衣卫：工具输出一律以暗号边界标为「外来文书」；锦衣卫查外来文书中的劫持指令，刑部勘问回奏中的越权与索取机密，标记交都察院与皇帝。
- 工部改动的增量呈报：diff 按段编号，皇帝可以逐段准奏（CLI `apply --skip`、Web 勾选、TUI `W`）。
- 翰林院诏令模板：内置「审查unsafe」「补测试」「写文档」，可自定、覆盖；模板带默认部门、玉玺与验收标准，都察院复核时逐条核验。
- 廷推与廷杖：官职出缺时由吏部会同九卿廷推，任命仍由皇帝；屡遭弹劾者可以廷杖（降级留用、收回写权）。
- 礼部：`.ziyuan/exam/` 中的考题开科取士，按要点判分记入履历；回奏须分结论、依据、未办之事三段；殿试彩蛋。
- 兵部驿传：外部事件经通用驿站（`ziyuan post` / `POST /api/courier`）入队为诏令，仍受批红、玉玺与度支约束；「八百里加急」插队先行。
- CLI：`court`、`officials`、`tasks`、`history` 支持 `--json`；`ziyuan completions bash|zsh|fish` 生成补全脚本。

### 改进

- Agent Loop：API 重试与退避（遵守 `Retry-After`）；步数用尽时据已查阅的内容回奏；按实际用量预判度支；长对话节略较早的工具输出；工具参数按 JSON Schema 校验；每次调用带 trace ID。
- 模型适配：实测 DeepSeek 与 Ollama 本地小模型；兼容 Ollama 的 `reasoning` 字段与正文中的 `<think>`；OpenAI 输出上限改用 `max_completion_tokens`。
- 管道提前关闭时安静退出。

## 0.3.0

### 新增

- 按官职配模型与权限上限：每个官职可用不同模型，并有玉玺上限，诏令的玉玺不能超出承办者官职的上限。
- 内阁票拟：首辅（模型）读诏令后拟定承办人与意见，皇帝可以改票再批红。
- 工部受控写权限：`write_file` 只暂存，`run_tests` 在项目副本中跑皇帝设定的命令；改动以 diff 呈报，皇帝准奏后才落盘。
- 都察院：左都御史（独立 Agent）复核回奏，出具弹劾或背书；可验证的证据计入吏部考绩；考成簿彩蛋。
- 多官协作：尚书把一件诏令拆给多位郎中并行办理，再汇总回奏。
- 人格与廷议：官员有性格与文风，可就一件事廷议辩论；人格只影响措辞，不改变权限与路由。
- 昏君模式：修道怠政时由司礼监代批，工部改动仍须皇帝亲自准奏。
- 花费估算；DeepSeek 思考模式的思维链回传。

### 改进

- 事件簿：增量读取、解码提速，定下 Schema 兼容规则。
- Web：令牌持久化、Cookie 登录与非本机访问（`--bind`）；标题改为「奉天门 · 御门听政」。
- 一键朱元璋合并入改制入口，并株连百官。

## 0.2.0

### 新增

- 真实模型：OpenAI 兼容 Chat Completions 适配器，支持 Tool Calling 与流式输出；官员默认只能用只读工具 `read_file`、`search_code`。
- 调度：Tokio 任务队列，并发上限、超时、撤销与工具调用审计。
- 玉玺：每件诏令的工具与查阅范围，随事件簿审计。
- 吏部：皇帝评定、考绩与荐举。
- token 用量按诏令、官员与朝廷统计。
- 紫禁城：Web 界面（`ziyuan serve`）与终端界面（`ziyuan tui`）。
- 元/明官制：品级与署理、随机官名、各官职所用模型的显示。
- 内阁票拟与皇帝批红；革职与一键朱元璋；改制时的史官记。

### 改进

- 事件簿可供多个 ziyuan 进程同时读写：文件锁、乐观并发与执行者锁。

## 0.1.0

首个版本（未发布）：Rust 工作区，官员、官职与诏令等领域模型，可回放的事件簿，丞相制、废相亲政与内阁制三种政体的改制与路由，以及 `ziyuan` 命令行。
