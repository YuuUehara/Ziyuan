# 紫垣使用指南

从 README 的[快速开始](../README.md#快速开始)进入后，可按需要查阅本指南。版本变化见 [CHANGELOG](../CHANGELOG.md)，兼容范围见[稳定性约定](stability.md)，各版验收记录见[文档目录](README.md)。

先记住四个对应关系：**诏令是任务，玉玺是权限设置，回奏是执行结果，准奏是批准把改动写入文件**。译书时，“朱批”是你给出的修改意见，“御览定稿”是你确认这一块可以作为成稿。界面保留这些名称，操作步骤会同时说明实际作用。

| 你想做什么 | 先看这里 |
| --- | --- |
| 让模型处理真实任务 | [接入真实模型](#接入真实模型) |
| 用浏览器操作 | [Web 界面](#奉天门web-界面) |
| 修改文件前先审阅 | [受控写权限](#工部动手受控写权限) |
| 限制费用和调用量 | [预算与限额](#户部度支预算与限额) |
| 理解哪些内容可能发给外部服务 | [安全说明](../SECURITY.md) |
| 整本导入、手工翻译与模型译校 | [翰林院译书指南](novel-translation.md) |
| 选择参考、确认外发材料 | [译文记忆](memory.md#显式选用参考) |
| 词证勘校、版本快照、通读交稿与用量账本 | [词证与逐段勘校](novel-translation.md#词证与逐段勘校)、[版本与回填](novel-translation.md#译稿版本与格式回填)、[用量账本](novel-translation.md#逐阶段用量账本与请求材料精简) |
| 关注作品更新 | [作品更新提醒](subscriptions.md) |
| 快速体检配置 / 查命令快捷键 | [环境自检（doctor）](#环境自检doctor)、[一页命令与快捷键速查](#一页命令与快捷键速查) |

代码结构和实现取舍见 [architecture.md](architecture.md)。本指南主要用 Bash 示例；PowerShell 设置变量要用 `$env:变量名 = '值'`，不要直接照抄 `export`。示例中的任务 ID 都要换成当前项目的实际编号；同一任务的 `apply`、`discard` 等操作是不同选择，不要依次全执行。

## 接入真实模型

```bash
export ZIYUAN_LLM_MODEL=deepseek-flash                   # 或 deepseek-v4-pro
export ZIYUAN_LLM_BASE_URL=https://api.deepseek.com/v1   # 默认 https://api.openai.com/v1
export ZIYUAN_LLM_API_KEY=...                            # 本地 Ollama 可不设
export ZIYUAN_LLM_PRICE=2,8                              # 可选：每百万 token 输入,输出[,币种]
cd /path/to/your/project && ziyuan init
ziyuan edict --dept works "找出所有 unsafe 代码并说明用途"
```

PowerShell 中可以这样设置。密钥请在本机私下输入，不要复制进共享脚本、任务描述或截图：

```powershell
$env:ZIYUAN_LLM_MODEL = 'deepseek-flash'
$env:ZIYUAN_LLM_BASE_URL = 'https://api.deepseek.com/v1'
# 在本机设置 ZIYUAN_LLM_API_KEY 后，再运行任务；不要把真实密钥提交到仓库。
Set-Location 'D:/你的项目'
ziyuan init
ziyuan edict --dept works '找出所有 unsafe 代码并说明用途'
```

已有朝廷事件簿 `.ziyuan/court.log` 的项目不需要再 `init`；只有文本、札记或关注文件的 `.ziyuan/` 目录不代表已经建立朝廷。未设置模型时只是演示；设置后会发送真实请求，可能产生费用。

**实测情况（2026-10）：** 已用 DeepSeek `deepseek-flash`（默认思考模式）与 `deepseek-v4-pro` 端到端实测：多轮工具调用、流式输出、玉玺越权拦截、超时与 Ctrl-C 撤销均正常；v0.7.0 又跑通了工部改代码的全程（改动暂存并跑测试 → 都察院背书 → `apply --commit` 落盘提交 → 评定），一件约 1.4 万 tokens。思考模式的思维链（`reasoning_content`）不显示，但会按 DeepSeek 要求在后续请求中回传。

**Ollama（本地模型，2026-10 实测）：** 在 4 核 CPU、8 GB 内存的机器上用 Ollama 0.40 的 OpenAI 兼容接口实测 `qwen2.5:1.5b`、`qwen2.5:3b` 与 `qwen3:1.7b`（思考模式）。不设 `ZIYUAN_LLM_API_KEY` 即可：

```bash
export ZIYUAN_LLM_BASE_URL=http://127.0.0.1:11434/v1
export ZIYUAN_LLM_MODEL=qwen3:1.7b
```

- 流式输出、工具调用（`search_code`）、三段体例、用量统计、票拟、廷推、都察院复核都能跑通；`qwen3` 的思维链（Ollama 放在 `reasoning` 字段）不显示，也不混入回奏。
- **小模型能力有限**（v0.5 起未查即奏会被发回重办一次）：1.5B/3B 常不调用工具就凭空回奏，授了 `write_file` 也没有真正改文件；都察院的证据核验能识破这类回奏（引用的行号查无实据即弹劾）。正式使用建议 7B 以上，内存至少 16 GB。
- 本地模型没有内置单价，不显示花费；度支仍按 token 计算。

**ChatGPT 订阅（实验性，不需要 API Key）：** 用 Sign in with ChatGPT 登录，模型调用计入你的 ChatGPT 订阅额度；1.0 不冻结其行为与凭据格式：

```bash
ziyuan login                       # 浏览器登录并授权；凭据存于 ~/.config/ziyuan（仅本人可读），不进项目
ziyuan login --models              # 列出本账号可选的模型
export ZIYUAN_LLM_PROVIDER=chatgpt
export ZIYUAN_LLM_MODEL=<上面列出的模型>
ziyuan logout                      # 撤销令牌
```

- 走 Responses API（`store:false`、流式），访问令牌过期前自动续期，多个进程以文件锁排队续期。
- 订阅额度不按 token 计价，不显示花费；度支仍按 token 计算，但无法给 API 传输出上限。额度用尽时报错并附用量页 https://chatgpt.com/settings/usage。
- **只用模拟的授权服务与 API 测过**（PKCE、ID token 签名校验、续期、令牌被拒后重试、namespace 工具调用、额度用尽）；须在你自己的电脑上 `ziyuan login` 实测，orb 等远端机器无法完成浏览器回调。

**OpenAI：** 按官方文档的响应格式由模拟服务测试覆盖（工具调用分块、`finish_reason`、末块 usage、推理 token），度支将尽时按 OpenAI 要求传 `max_completion_tokens`。**未经真实账号实测**，欢迎有 Key 的用户反馈。

**原生 Anthropic Messages API 与 Google Gemini API（实验性）：** 除 OpenAI 兼容端点外，还支持经 `ZIYUAN_LLM_PROVIDER=anthropic` 或 `ZIYUAN_LLM_PROVIDER=gemini` 直连原生接口（不经第三方中转）：

```bash
# 原生 Anthropic Messages API（实验性，默认 https://api.anthropic.com/v1）
export ZIYUAN_LLM_PROVIDER=anthropic
export ZIYUAN_LLM_API_KEY="你的 Anthropic Key"
export ZIYUAN_LLM_MODEL=claude-sonnet-4-20250514

# 原生 Google Gemini API（实验性，默认 https://generativelanguage.googleapis.com/v1beta）
export ZIYUAN_LLM_PROVIDER=gemini
export ZIYUAN_LLM_API_KEY="你的 Gemini Key"
export ZIYUAN_LLM_MODEL=gemini-2.5-pro
```

- Anthropic 原生实现发送 `x-api-key`、`anthropic-version: 2023-06-01`，解析 `text_delta`、`thinking_delta`、`input_json_delta` 流式事件并自动按 `ZIYUAN_LLM_PROMPT_CACHE` 注入最多 3 处 `cache_control: {"type":"ephemeral"}` 断点，精确记录 `cache_read_input_tokens` 与 `cache_creation_input_tokens`。
- Gemini 原生实现经 `x-goog-api-key` 请求头鉴权（绝不把密钥拼入 URL），使用 `streamGenerateContent?alt=sse` 流式接口、过滤 JSON Schema 保留字段、记录 `thought` 推理与 `cachedContentTokenCount`。
- **两项原生适配均仅经本地模拟 HTTP 服务测试覆盖**（流式文本、思维链、工具调用、缓存用量与重试），尚未以真实 Anthropic／Gemini 付费账号实测，列为实验性功能（见 [stability.md](stability.md#实验性)）。

另有些服务把思维链以 `<think>…</think>` 写在正文开头，也会自动移出回奏。

**异构多模型路由表（`.ziyuan/models.json`）：** 若希望不同官职或不同部门直连不同模型提供方（例如工部用 Claude、御史用 Gemini、翰林／郎中用 DeepSeek），可在项目下建立 `.ziyuan/models.json`：

```json
{
  "default": "deepseek",
  "profiles": {
    "deepseek": {
      "provider": "openai",
      "base_url": "https://api.deepseek.com/v1",
      "model": "deepseek-v4-pro",
      "api_key_env": "DEEPSEEK_API_KEY"
    },
    "claude-sonnet": {
      "provider": "anthropic",
      "model": "claude-sonnet-4-20250514",
      "api_key_env": "ANTHROPIC_API_KEY",
      "prompt_cache": "anthropic"
    },
    "gemini-flash": {
      "provider": "gemini",
      "model": "gemini-2.5-flash",
      "api_key_env": "GEMINI_API_KEY"
    }
  }
}
```

- **安全硬约束**：`.ziyuan/models.json` **严禁写入明文 API Key**（一旦出现 `api_key`／`token`／`secret` 等字段即直接拒绝加载），只允许在 `api_key_env` 中填写环境变量名。`ziyuan model list` 与 Web `/api/state` 只展示配置名、提供方、环境变量名及「已就绪／未设置」状态，绝不泄露密钥值。
- 某项配置缺少环境变量时只在真正调用该配置的官职上报错，不影响朝廷中其他使用正常配置的官职。

**花费估算：** 用量后附估算花费（如 `约 0.1200 元` 或多币种分列 `约 0.3500 USD + 0.1200 元`）。内置 DeepSeek（人民币）及主流 Claude / GPT / Gemini（美元）官方公开参考价，也可在 `.ziyuan/models.json` 单项配置里指定 `"price": {"input": …, "output": …, "currency": "…"}` 或用 `ZIYUAN_LLM_PRICE` 覆盖。估算为未命中缓存上限，以服务商实际账单为准。

**按官职／按部配模型与玉玺上限：**

```bash
ziyuan model list                                   # 查看 models.json 配置与各官职模型分派（不含密钥）
ziyuan model clerk:works deepseek-flash             # 郎中用便宜模型
ziyuan model minister:works claude-sonnet           # 尚书用 models.json 中的配置名；default 恢复默认
ziyuan model --dept works claude-sonnet             # 一键为工部全体（尚书、侍郎、郎中）指定同一模型／配置
ziyuan ceiling clerk:works --scope crates --tools search_code   # default 取消
```

- 指定名命中 `.ziyuan/models.json` 时按对应提供方协议、端点与环境变量名异构路由；未命中时沿用默认服务地址与 Key。每次派工把实际所用模型／配置名记入 `TaskAssigned`，花费按各诏令实际模型与币种分别计价。
- 承办时诏令玉玺与官职上限取交集（工具取交集，范围收窄到上限内），派工路线中注明；诏令范围全在上限之外则判为失败，不予承办。
- Web 百官面板的「官职配置」与 CLI 等效；`officials`、`examine`、Web 与 TUI 显示每位官员的模型与上限。

单件诏令最多 12 步模型调用（`ZIYUAN_MAX_STEPS` 可改）。模型调用失败、超时或被撤销都会记入事件簿（`TaskFailed` / `TaskCancelled`），每次工具调用也记为 `ToolInvoked`（参数与成败，不含输出），可用 `ziyuan history` 审计。

**调用失败、调用次数与上下文：**

- **重试与退避**：网络错误、429 与 5xx 最多重试 3 次（`ZIYUAN_LLM_RETRIES`），间隔 1、2、4 秒，服务端给了 `Retry-After` 就照办（最长 30 秒），退避中也能撤销。4xx 与已开始的流式响应不重试，以免回奏重复。
- **请求编号**：每次模型调用带请求头 `X-Client-Request-Id: zy-…`（重试沿用）；失败原因里附上编号和已重试次数，便于向服务商查询。
- **步数**：用尽时不直接判失败，而是收回工具，请官员据已查阅的内容回奏，回奏以「〔步数用尽，据已查阅的内容回奏〕」开头，没查完的列入「未办之事」。
- **预算预估**：调用前估算输入用量，余额不够就不发请求，余额将尽时尽量限制输出长度。估算不一定准确，服务商也可能不按输出限制执行，所以这不是账单硬上限，实际用量仍会照实记账。并发预留规则见[预算与限额](#户部度支预算与限额)。
- **节略与二阶段历史压缩**：默认对话估算超过 48000 tokens 时，先从最早的起把工具输出压成开头 200 字加一行说明（仍在外来文书边界内），最近 4 份不动；若长对话经单条节略后仍超限且积累不少于 6 轮完整交互，则自动触发二阶段轮次压缩，将最早的完整轮次折叠为一条带外来文书边界的结构化工作摘要（保留已修改文件、近期测试诊断与查阅足迹，完整保留最近 4 轮且严守工具调用配对）。全程确定性执行、不调用模型。可设 `ZIYUAN_CONTEXT_TOKENS` 为正整数覆盖触发阈值；CLI、Web、TUI 启动时读取，服务须重启才生效。它不是模型硬窗口、输出上限或度支预算，按所选模型能力留出提示、工具与输出余量。
- **参数校验**：工具参数须是合法 JSON，并合乎工具声明的 JSON Schema（类型、必填、不许多余字段）；不合的不执行，作为工具错误退回模型，审计记为失败。
- **提示词缓存与缓存用量透明**：通过 `ZIYUAN_LLM_PROMPT_CACHE` 控制提示词缓存（`auto` 默认、`anthropic`/`on`、`openai`、`off` 关闭）。在 `auto` 模式下：当模型名含 `claude` 或接口地址含 `anthropic` 时自动为系统提示、工具定义末尾与倒数第二条历史消息注入最多 3 处 `cache_control: {"type":"ephemeral"}` 断点；当请求直连 OpenAI 官方主机 `api.openai.com`（Chat Completions 或 Responses API）时自动注入确定性非机密哈希 `prompt_cache_key`（`zy-pc-<24hex>`，不含原文或密文），而第三方 OpenAI 兼容网关（如 DeepSeek / Ollama / 自建代理）请求体保持原样不变。响应中的缓存命中与写入 token（兼容 OpenAI `prompt_tokens_details.cached_tokens` / `input_tokens_details.cached_tokens` / `cache_creation_tokens`、DeepSeek `prompt_cache_hit_tokens`、Anthropic `cache_read_input_tokens` / `cache_creation_input_tokens` 以及 Gemini `cachedContentTokenCount` / `cacheTokensDetails` 与 `thoughtsTokenCount` 输出计量）会自动记账并展示在 CLI `ziyuan budget`（度支奏销）、TUI 页头（`缓存命中 X%`）与 Web 顶部／诏令卡片。

小说与整本文本翻译（手工优先与模型辅助）的完整流程见[翰林院译书指南](novel-translation.md)：支持网页、终端与 `text translate`、`text review`、`text revise`、`text zhupi`、`text finalize`、`text human` 等命令，所有落盘仍须人工确认或准奏。上传原文与再分发译文的权利须另行核对；长篇连续翻译的文学质量尚未验证。

## 环境自检（doctor）

初次配置模型、排查沙箱或迁移工作区前，可随时运行纯只读自检：

```bash
ziyuan doctor           # 人类可读诊断报告
ziyuan doctor --json    # 结构化 JSON（适合脚本与排错附报）
```

- **检查项**：朝廷事件簿 `.ziyuan/court.log` 完整性与最低可读版本、符号索引缓存、默认模型环境变量就绪态、`.ziyuan/models.json` 合法性（含 256 KiB 限制、符号链接拒绝、明文密钥字段拦截与各官职路由校验）、号舍沙箱可用性（Windows AppContainer / Linux `bwrap` / macOS `sandbox-exec`）及 `ZIYUAN_SANDBOX` / `ZIYUAN_TEST_COMMANDS`、版本控制工具（`jj` / `git`）以及译书项目与翻译记忆配置。
- **安全与零副作用**：**绝不创建 `.ziyuan/` 或修改任何文件**，也**绝不回显任何 API Key 或令牌值**（只报告环境变量是否已设置）。Web 端按 `Ctrl+K`／`Cmd+K` 打开命令面板并选择「**环境与配置自检**」（`GET /api/doctor`，观政令牌亦可只读查看）即可看到同一份诊断结果。

## 奉天门：Web 界面

![奉天门首屏：左为翰林院与诸殿导航，中为诏令列表，右为所选诏令的全文与批答](images/web-overview.png)


```bash
cd /path/to/your/project && ziyuan serve --port 8080
# 奉天门已开：http://127.0.0.1:8080/?token=…
```

- 页面分殿：默认采用传统**六殿分理**——**翰林院**（`#translation`）为译书与文本工作台，**奉天殿**理诏令（左列诏令，可按「待理会」「进行中」「已结」筛选，右为所选诏令的全文、奏本与批答；「下诏」在列表上方），**华盖殿**为朝堂（制度、修道、各部派工路线与缺位），**文华殿**为百官（任免、考绩、荐举、官职配置与度支、殿试），**武英殿**为实录、礼部、兵部驿站与作品关注，最后是**起居注**。各殿有自己的地址（如 `#wenhua`），可收藏；左栏徽章提示待处置的诏令数与缺位数。
- **宋韵五境主题与乌丝栏版式**：配色可在页首或垂拱枢机切换：**汝窑天青**（默认，澄心暖宣配汝瓷粉青与空心胭脂印）、**墨分五色**（善本水墨焦浓重淡清）、**青绿山水**（素绢暖底配远山花青与石绿）、**宣和缃帙**（宋代秘阁藏书熟宣米缃配紫檀沉香与藕荷，温煦醇厚）、**玄夜秉烛**（夜间模式，取明代磁青乌金笺与松烟墨底，配素绢暖白字与粉青烛影，护眼宜夜读），并支持开启或关闭「**宋刻乌丝栏**」双线书卷边框与「**疏朗卷轴 / 紧凑奏折**」行距，均记在本机浏览器。
- **垂拱枢机 · 御前听政台模式开关（`#neo`）**：页首设有独立的「**垂拱枢机**」拨动开关（或按快捷键 `Alt+N`、通过 `Ctrl+K` 命令面板切换）。开启开关后，左厢六殿分栏退隐，整页切换为一屏统揽的「**垂拱枢机 · 御前听政台**」长卷模式；关闭开关（或点「退回六殿分理」）即刻回到传统六殿视图。听政台下设「御案待理会、朝堂规制与百官、户部度支算筹、翰林院译林」**四柱水牌**与四司页签：
  - **垂拱总览**：集中呈列待批红、待准奏、待评定及执行中的「御案急递」，支持就地一键票拟、朱笔批红、采纳／驳回回奏、都察院复核或直达工部奏本；右侧并列「六部当值与派工路线」（可按部一键拟诏）与「紫垣六殿 · 巡幸直达」罗盘。
  - **军机速诏**：内置「工部巡检代码隐患、工部拟定修缮条陈、工部动手修缮并验功、刑部勘验越权与注入、礼部纂修实录与文书、吏部考校模块职掌」六道**六部诏令锦囊**，点选即填入右侧军机拟诏台，可即刻下诏并执行或仅颁诏入队（观政令牌只读不可下诏）。
  - **译林枢机**：一屏展示翰林院本地译书项目的整书完成度条（按已定稿、已准奏、修撰中、待初译分色）与各章**章卷牙牌**，点按任一牙牌即可直达对应译稿块编辑，亦可在面板内直接触发「整书质检总览」或「快捷收术语／收人物」。
  - **雅集与朝纲**：提供宋韵五境色卡诗笺预览（含「玄夜秉烛」夜间模式）、「宋刻乌丝栏」与「疏朗卷轴／紧凑奏折」版式开关，以及三代官制规制笺卡、西苑修道、考成簿、度支奏销导出（CSV／JSON）与太医院环境自检的一站式入口。

  ![垂拱枢机 · 御前听政台（汝窑天青主题）：页首拨动开关切入全幅总揽模式，四柱水牌、御案急递与六部当值](images/web-neo-overview.png)

  ![垂拱枢机 · 雅集与朝纲（宣和缃帙主题）：宋韵五境画境色卡、宋刻乌丝栏版式开关与三代官制规制笺卡](images/web-neo-xiangzhi-theme.png)

  ![垂拱枢机 · 译林枢机（玄夜秉烛夜间模式）：磁青松烟夜色下展示整书完成度条、三章章卷牙牌与快捷操作](images/web-neo-ye-theme.png)
- 在浏览器中下诏（含玉玺）、执行与中止、撤销、评定、改制、招募、任免与荐举。
- 执行中官员的回答与正在调用的工具（步骤序号、简短定位摘要与单次耗时）均经 SSE 实时流式显示，并在任务卡片内提供可折叠的工具调用历史轨迹（每件保留最近 200 条）；按 `Ctrl+K`／`Cmd+K`（或点击页首命令面板按钮）可模糊跳转各殿与常用操作；页面每 5 秒刷新一次，以反映 CLI 等其他进程的变更。诏令只列待理会的（未结束、待评定、改动待准奏）与最近 50 件，「全部列出」可看全部；起居注只列最近 500 条，更早的用筛选查。
- 与 CLI 对齐：页首「开常朝」即 `run --watch`（常驻执行、办完自动请都察院复核，「散朝」停止）；下诏表单与官职上限可授外藩 MCP；武英殿可检索实录、一键请礼部修 CHANGELOG、收 GitHub 来件（启动前设 `ZIYUAN_GITHUB_REPO` / `ZIYUAN_GITHUB_TOKEN`）；驿传诏令评定后可在诏令上「回报 GitHub」，准奏落盘后可「开草稿 PR」。
- 主导航首项为独立的「**翰林院**」（`/#translation`），按「**译稿、资料、通读交稿、项目管理**」四个页签切换（旧 `#wuying/text/…` 书签仍可定位原项目）。「译稿」页签上方设有独立的「**手工翻译**」开关与「上一组 / 下一组」切换：默认开启手工编辑（右侧译文栏下直接配有注音／着重／粗斜体标记工具、工具栏提供「收术语 / 收人物」快捷收录与「一键保存并准奏」「一键保存并定稿」连贯按钮、聚焦段落时自动展示只读译文记忆参考，并支持「下一空白段」跳转、`Ctrl+S`／`Cmd+S` 保存与 `Ctrl+Enter`／`Cmd+Enter` 一键保存并定稿）；「通读交稿」页签另提供「整书质检总览」，一次性汇总全书确定性检查结果并支持按类型筛选与一键定位原段落修订；关闭开关可展开原文、已准奏译文、待准修订三栏对照与模型初译／审校／朱批／修订流程，下方另附支持回车查找的「全文检索与草稿替换」和「逐段勘校」。观政令牌能看不能写，写请求回 403。详细用法与限制见[翰林院译书指南](novel-translation.md)。

  ![翰林院「译稿」工作台：默认开启「手工翻译」，配「收术语 / 收人物」「一键保存并准奏」「一键保存并定稿」及实时注音预览](images/web-text-translation.png)

- 切换到「**资料**」页签，可集中维护人物、术语与称谓规则草稿、确定性检查、翻译记忆、审校评论、跨章待查与底部的「**御笔札记**」；准备生产资料后可直接在同一工具栏点击「**批准上下文**」（不必切回「译稿」页签）。

  ![翰林院「资料」页签：统一维护人物术语草稿、确定性检查与临时关联](images/web-hanlin-materials.png)

- 武英殿设有「兵部驿站 · 作品关注」，可勾选「新章节自动入队」；旧书签会重定向到 `#wuying`。详见[作品更新提醒](subscriptions.md)。

  ![兵部驿站作品关注：两个虚构作品代码，定时检查与新章节自动入队均关闭](images/web-follow.png)

- Web 界面代表皇帝，每个 API 请求都须带令牌。令牌存于 `.ziyuan/web-token`（仅本人可读），重启不变；`ziyuan serve --new-token` 重新生成，旧令牌作废。
- 观政令牌：`ziyuan serve --viewer` 另发一个只读令牌（存于 `.ziyuan/web-viewer-token`，启动时打印其地址），便于给旁人观政。凭它只能查看朝廷、诏令、起居注、实录与考成、度支等报告，页面不显示写操作；下诏、批红、准奏、改制、任免、执行等一切写请求都回 403。`--new-token` 同时重新生成两个令牌。

  ![观政令牌：页首标「观政 · 只读」，写操作一律隐去](images/web-viewer.png)
- 打开带 `?token=` 的地址后，服务器种下 HttpOnly、SameSite=Strict 的 Cookie 并跳转到不含令牌的地址；也可在页面登录框输入令牌。脚本可用 `Authorization: Bearer <令牌>`。
- 默认只监听 127.0.0.1。`--bind 0.0.0.0` 可供其他机器访问，但 HTTP 是明文，请只在可信网络中使用，或置于 HTTPS 反向代理、SSH 隧道之后。
- 与 CLI 共用事件簿与多进程规则：执行时取得执行者锁，CLI 正在执行时页面会提示稍后再试。

### 字体

页面只用开源字体（均为 SIL Open Font License 1.1，可免费商用与再分发），不联网下载：

| 用途 | 字体 | 是否随程序附带 |
| --- | --- | --- |
| 译书原文、译文与朱批 | [霞鹜文楷 LXGW WenKai](https://github.com/lxgw/LxgwWenKai)；系统语言为日文时优先 [Klee One](https://github.com/fontworks-fonts/Klee) | 否，需自行安装 |
| 标题与正文 | [思源宋体 Source Han Serif](https://github.com/adobe-fonts/source-han-serif) / Noto Serif CJK | 否，需自行安装 |
| 按钮、提示等界面文字 | [思源黑体 Source Han Sans](https://github.com/adobe-fonts/source-han-sans) / Noto Sans CJK | 否，需自行安装 |
| 代码、诏令号、路径 | [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono)（西文）；中文回落到[更纱等宽 Sarasa Mono SC](https://github.com/be5invis/Sarasa-Gothic) 或思源等宽 | JetBrains Mono 已内置；许可证见发行包中的 `JetBrainsMono-OFL.txt` |

页面按浏览器的系统语言选字形：系统为日文时用日文字形（Klee One、思源 JP），其余用简体中文字形；不按原文语种预设。中文与日文字体每套数十 MB，所以不内置。没装时浏览器会改用系统自带的衬线、无衬线或等宽字体，页面照常可用，只是观感不同。安装方法：

- **Windows / macOS**：从上表链接的发布页下载字体文件，双击安装后重启浏览器。
- **Linux**：思源/Noto 字体多数发行版有现成的包（如 Debian/Ubuntu 的 `fonts-noto-cjk`）；霞鹜文楷等其余字体从发布页下载，放进 `~/.local/share/fonts/` 后运行 `fc-cache -f`，再重启浏览器。

## 紫禁城：终端界面

![紫禁城终端界面：诏令列表与工部奏本的改动](images/tui-edicts.png)

![紫禁城终端界面：百官（含字号）与派工路线](images/tui-officials.png)

![紫禁城终端界面：起居注页签，逐条列出事件簿](images/tui-history.png)


```bash
cd /path/to/your/project && ziyuan tui
```

- 四个页签：诏令（列表 + 详情，执行中实时流式输出并在页头／详情显示当前工具与耗时）、百官（考绩与各部派工路线）、起居注（事件记录）、人工译稿。上面三张图仍是前三个页签。
- 人工译稿可以查看一块、改译文、保存草稿，再送审、准奏、定稿。送审、准奏、定稿都要再按 `y`。底栏有按键，步骤见[人工译稿](novel-translation.md#人工译稿)。
- 译书诏令的详情仍有一行只读关联（项目与块）。不在那一行改稿，也不在那里下诏或写朱批。
- 键盘操作：`?` 随时呼出全快捷键速查弹窗（按当前页签分组并支持 `↑↓` / `PgUp/PgDn` 滚动），`n` 下诏/招募，`/` 关键词筛选诏令（`Esc` 清除），`T` 模板下诏，`P` 依已完成的只读条陈授写权，`V` 对已完成的工部诏令打回再改一轮，`Q` 就已结诏令发起只读续问／追查，`C` 一键续办中断诏令，`B` 查看全库译书项目概览（含确定性 QA 汇总、忽略计数与四阶段度支小计），`M` 打开严格只读「脉案自检」环境与配置诊断弹窗（按 `r` 刷新），`r` 执行、`s` 停止，`c` 撤销，`a`/`d` 采纳/驳回，`p`/`d` 任命/罢免，`m` 易名，`g` 改制，`q` 退出；「4 人工译稿」页签内另支持 `g` 术语速查、`Q` 整书质检跳转与 `b` 受控批量推演预览（按 `y` 凭指纹入队）。
- 下诏时 `Tab` 换部门，`↑` `↓` 在内容、查阅范围、工具之间移动。范围留空是整个项目；工具留空是只读，`none` 表示一件工具也不授。工具名用逗号分隔，和命令行的 `--tools` 相同。路径不存在、含 `..`，或把 `write_file` / `run_tests` 授给工部以外，都会拒绝，诏令不入队。默认仍是只读玉玺。
- 刑部与实录：诏令页 `x` 请刑部复勘密报、`X` 平反复勘判为误报的各处；`R` 检索翰林院实录（留空看最近 10 件）。底栏列出全部按键。
- 每秒重新加载事件簿，与 CLI、Web 共用多进程规则。

## 命令行：JSON 与补全

```bash
ziyuan officials --json | jq '.[] | select(.office) | .name'   # 在官员列表中筛选；完整状态用 court --json
ziyuan history --json | jq -r '.[-1].text'                     # [{seq, text}]
ziyuan completions bash > ~/.local/share/bash-completion/completions/ziyuan
ziyuan completions zsh > ~/.ziyuan.zsh   # 借 bashcompinit；在 ~/.zshrc 的 compinit 之后加一行 source ~/.ziyuan.zsh
ziyuan completions fish > ~/.config/fish/completions/ziyuan.fish
```

- `--json` 支持 `court`（朝廷全貌，与 Web 的 `/api/state` 同构）、`officials`、`tasks`、`history`、`records`、`migrate`（事件簿检查；读不了时退出码为 1）、`flags`（密报逐处展开，`index` 即 `acquit` 的序号）、`mcp`（各服务的工具与参数结构）。另支持 [`text`](novel-translation.md)、`note` 和 [`follow`](subscriptions.md) 的操作；帮助仍显示普通文字。其他命令带 `--json` 会报错。兼容约定见 [稳定性约定](stability.md)。
- 译书与札记：`text translate|review|revise|zhupi|finalize|reopen|context approve|status|resume`、`text human ...`、`note add|list|show|edit|remove|promote`、`follow queue on|off`。初译与修订只入队，须 `ziyuan run` 执行、`ziyuan apply` 准奏；参数见 `ziyuan text help` 与 `ziyuan note help`，流程与限制见[翰林院译书指南](novel-translation.md)。
- 退出码：0 成功，1 运行中出错，2 用法错误（未知命令、参数不对）。
- 补全首词补子命令，再按子命令补官职代码、部门、制度、`--tools` 的工具名，以及 `apply` 的 `--skip`、`--commit`；官职代码含冒号也能正常补全。
- 实测（2026-10）：bash 5.2、zsh 5.9、fish 3.6 中实际加载并按 Tab 补全过（官职代码、部门、子命令选项）。zsh 起初加载即报错（`${COMP_LINE:0:COMP_POINT}` 在 zsh 中被当作修饰符），且含冒号的官职代码补不出，均已修正。
- 输出被提前关闭（如 `ziyuan history | head`）时安静退出，退出码为 0。

## 玉玺：限定官员的权限

每件诏令都盖有玉玺（`Seal`），规定承办官员可用的工具与可查阅的路径，并随 `EdictIssued` 记入事件簿：

```bash
ziyuan edict --scope crates/ziyuan-storage --tools search_code "检查 storage 的 unsafe"
ziyuan edict --tools none "只凭诏令文本回答"
```

- 默认：只读工具（`read_file`、`search_code`），整个项目。`--scope` 可重复；`--tools` 为逗号列表或 `none`。
- 绝对路径、`..` 与不存在的路径在下诏时拒绝；运行时按 canonical 路径检查，符号链接也无法越界。
- 无论玉玺如何，`.ziyuan`（事件簿）、`.git`、`.jj` 与 `.env*` 均不可读写。
- 运行时按玉玺构造工具：模型看不到未授予的工具，越界的读取记为失败的 `ToolInvoked`。
- 授了 `read_file` 即同时有 `read_files`（单轮批量读取最多 12 个文件或行窗口，共享 64 KiB 预算，越界预检整批失败关闭）、`read_symbol`（复用 `.ziyuan/index/symbols-v1.json` 与暂存覆盖，按符号名一步直读定义体与行号，支持 `path`/`kind`/`context_before`/`max_lines`/`line_numbers`，同名超 3 处自动返回候选清单）、`list_files`（递归列出范围内的文件与大小，含本次暂存的新文件，跳过 `target`、`node_modules`）、`file_outline`（列出单个 Rust / JS / TS / Python / Go / C / C++ / Java / C# / TOML / SQL / YAML / Shell / CSS / Markdown 文件的符号大纲与起止行号如 `42-98`，支持 `kind` 过滤与 `offset`/`limit` 翻页，暂存改动优先于磁盘）以及只读版本库工具 `vcs_status` / `vcs_diff` / `vcs_log` / `vcs_blame`（支持 `jj` 与 `git`，按玉玺范围与禁区二次过滤、严防参数注入、输出上限 32 KiB），均不另设权限，玉玺写法不变。
- 授了 `write_file` 即同时有 `replace_text`、`delete_file`、`rename_file`、`staged_diff` 与 `revert_staged`，均不另设权限。`replace_text` 支持单处 `{old, new, start_line?, end_line?}` 或原子批量 `edits: [{old, new, start_line?, end_line?}]`（最多 50 处），可用 1 起始含首尾的可选行范围消除多处匹配歧义，每处仅做精确唯一替换、不做模糊替换（目标文件为 `\r\n` 而模型传入 `\n` 多行文本时自动按 `\r\n` 精确唯一匹配并保持 `\r\n` 行尾）；匹配多处时报错附带具体行号，找不到时附带范围外完全匹配行号或最接近的候选行摘录；`delete_file` 暂存删除单个文件，`rename_file` 暂存改名／移动（等价于原路径删去、新路径新建，两路径皆须在玉玺范围内且避开禁区）；`staged_diff` 只读预览当前内存暂存区的统一 diff（含段号 `[第 N 段]`，上限 32 KiB，可按文件或子目录过滤，亦支持 `stat_only: true` 仅输出各文件改写类型、段数与 `+新增 -删除` 行数统计，弥补 `vcs_diff` 不含内存暂存区的空白），`revert_staged` 可撤销单个文件（`path`）或全部暂存改动（`all: true`）回到磁盘原状以便重新试改。全部改动只暂存，走同一份奏本、原文核验和逐段准奏。
- `read_file` 不带行号与 `line_numbers` 时，仍从文件开头读，超过 64 KiB 截断。带 `offset`（从第 1 行起）、`lines` 或 `end_line`（结束行号，含，与 `lines` 互斥，可直接复用 `file_outline` / `find_symbols` 返回的起止行号）时按行窗口读，并写明总行数、后面还有没有；另可加 `line_numbers: true` 在每行前附对齐的 `行号 | `，便于对齐 `replace_text` 的 `start_line`/`end_line` 与回奏引用行号。
- `search_code` 不带额外参数时，仍是区分大小写的字面搜索，最多 50 条。可以加 `path` 只查目录或文件、`glob` 过滤路径（如 `*.rs`、`crates/**/*.rs`）、`exclude_glob` 排除路径（如 `**/tests/**`、`*.md`）、`regex` 启用线性时间正则、`ignore_case` 忽略大小写、`context_lines`（0–5）附带上下邻行、`offset` 与 `limit` 翻页（一页 1–50 条），并同时覆盖暂存新建／改动文件（`list_files` 同样支持 `glob`）。授了 `search_code` 同时有 `find_symbols`（跨文件查符号定义）、`find_references`（按整词边界跨文件查调用点与引用，跳过注释与字符串，区分 `[定义]` 与 `[引用]`，支持 `path`、`glob`、`include_definitions`、`offset`、`limit`）、`symbol_impact`（一次汇总符号的定义位置、受影响文件及按文件分组的调用点与上下文行，支持 `path`、`glob`、`kind`、`max_call_sites`、`context_lines`，便于改动前快速评估波及面）与 `rank_code`（零外部依赖的离线符号＋路径＋BM25 混合排序检索，支持多关键词与自然语言短语、默认遵守根 `.gitignore` 并优先可执行代码实现）。五者均先按玉玺范围和禁区过滤，不搜 `target`、`node_modules` 与 Python 缓存目录；项目存在 `.ziyuan/` 目录时，`find_symbols`、`find_references`、`symbol_impact` 与 `rank_code` 会自动复用 `.ziyuan/index/symbols-v1.json` 增量符号索引与标识符布隆缓存（按修改时间与大小失效，暂存改动始终实时覆盖、绝不污染磁盘索引）。
- **只读并发、同纪元去重、仓库约定注入与优先级裁剪**：同一模型回合内连续发出多条纯只读工具调用（`read_file`、`read_files`、`read_symbol`、`list_files`、`search_code`、`rank_code`、`file_outline`、`find_symbols`、`find_references`、`symbol_impact`、`search_records`、`vcs_*`、`staged_diff`）时，运行时通过受限线程池（上限 8 线程）自动并发执行并严格按原顺序回传与记审计；写文件、暂存回退、测试与外部 MCP 工具仍串行。同一暂存纪元内若再次发起规范化参数完全相同的只读调用且前次结果仍完整留在上下文中，运行时跳过重复 I/O 并返回精简防空转提示指向前次 `call_id`；只要发生任意非只读调用或前文被节略／折叠即自动失效重读。上下文接近上限节略旧输出时，按价值分档优先压缩大段可重读输出（`read_file`/`read_files`/`read_symbol`/`list_files`/`vcs_log`/`vcs_blame`），优先保留 `run_tests` 诊断、`staged_diff` 与错误现场。玉玺授予 `read_file` 且范围覆盖仓库根目录时，运行时自动读取首份非空常规 UTF-8 的 `AGENTS.md`（优先）或 `CLAUDE.md`（不跟随符号链接、4 KiB 截断），经锦衣卫扫描与外来文书围栏包裹后注入系统提示。

## 工部动手：受控写权限

![rc.2 工部奏本 · 统一视图：文件树、增删统计、原文摘要与逐段准奏](images/web-tasks.png)

![rc.2 工部奏本 · 左右视图：原文与改后内容并排，段号与准奏范围不变](images/web-tasks-split.png)

![rc.2 工部奏本 · git-delta 统一渲染：保留紫垣的段号与准奏控件](images/web-delta.png)

![rc.2 工部奏本 · git-delta 左右渲染：按原文与改后行号并排审阅](images/web-delta-split.png)

![rc.3 · git-delta 三主题及统一/左右布局；A 天青为默认，B 青绿与 C 墨分随页首主题切换](images/web-delta-themes.png)

工部诏令可以另授 `write_file`（改写或新建文件）与 `run_tests`（跑测试）。其他五部的诏令授这两项会被拒绝。

```bash
export ZIYUAN_TEST_COMMAND="cargo test"      # 默认测试命令（由皇帝设定，模型不能更改）
export ZIYUAN_TEST_COMMANDS="check=cargo check;clippy=cargo clippy -- -D warnings;test=cargo test"  # 可选：命名白名单预设
ziyuan edict --tools read_file,write_file,run_tests --scope src "修复 parse 的越界并补测试"
ziyuan diff 3       # 查看呈报的统一 diff（终端中有 git-delta 则经它显示；--side-by-side 并排，--plain 不经 delta）
ziyuan apply 3      # 准奏：写入项目
ziyuan apply 3 --skip 2,4   # 逐段准奏：驳回 diff 中第 2、4 段，其余写入
ziyuan apply 3 --commit     # 落盘后把这些文件记为一个 jj（或 git）提交
ziyuan discard 3    # 或驳回
ziyuan revert 3 --dry-run   # 预览安全回滚已落盘的改动（不写盘；支持 --json）
ziyuan revert 3             # 安全回滚已落盘的改动（文件此后被改过则拒绝且一处不改）
ziyuan edict --revise 3 --note "保留旧签名并补单测"   # 打回再改一轮（携带上轮 diff、御史意见与批语）
ziyuan edict --follow-up 3 "核查这处改动是否影响调用方" # 基于已结前件实录发起只读续问／追查（自动剥离写／测／MCP 权）
ziyuan edict --resume-failed 4 --note "先单测定位"        # 一键续办失败／已撤销诏令（沿用原部门与玉玺，附失败原因与最近工具足迹）
```

- **只暂存，不落盘**：`write_file` 整篇改写或新建，`replace_text` 支持单处或原子批量唯一旧文本替换（自动兼容并保留 CRLF 行尾），`delete_file` / `rename_file` 暂存文件删除与移动，`staged_diff` 供官员在跑测试或回奏前自审暂存统一 diff，`revert_staged` 可随时撤回单文件或全部错误试改回到磁盘原状。改动都留在内存里，同一诏令内 `read_file` / `list_files` / `search_code` 均看到暂存后的状态；诏令完成时作为奏本（`ChangesProposed`）记入事件簿，项目文件不变。
- **皇帝准奏才写入**：`ziyuan apply`、Web 的「准奏落盘」、TUI 的 `w`。写入前逐一核对文件自呈报以来未被改动（新建的文件仍不存在），有一处不符就一处也不写。核对逐字节进行：只改了行尾（CRLF/LF）、改成非 UTF-8 或二进制内容都算改动。原文已变的文件在 Web 与 TUI 的奏本中标「原文已变」（`--json` 中为 `stale: true`），Web 不给准奏按钮，只能驳回后重下诏令。Web 准奏时回传预览所示的改动版本（`changes.version`），与服务端记下的不符即拒绝，以免照着别的项目或旧页面准奏。工部可新建、改写、删除与改名 UTF-8 文本文件（仍不能写二进制文件；删除单文件记为 1 段，可 `--skip` 保留原文件）；符号链接按其指向判断，指向项目之外或禁区的一律拒绝。驳回是 `ziyuan discard`、Web 的「驳回改动」、TUI 的 `u`。已落盘的改动可通过 `ziyuan revert <诏令ID> [--dry-run] [--json]`、Web 的「安全回滚」（`GET`/`POST /api/tasks/{id}/changes/revert`）或 TUI 诏令页按 `Z`（打开安全回滚预览弹窗，核验通过时按 `y` 确认）安全回滚：仅还原当时实际落盘的文件（跳过已 `--skip` 的段），逐字节核验磁盘内容仍与落盘后一致才写回原文／删除新建文件／恢复已删文件，已恢复的文件幂等跳过，任一文件此后已被别处改动则 fail-closed 拒绝且一处不改。
- **测试在副本里跑（支持白名单定向过滤）**：`run_tests` 把项目复制到临时目录（跳过 `.ziyuan`、`.git`、`.jj`、`.env*`、`target`、`node_modules` 与常见 Python 缓存目录），叠加暂存改动，运行 `ZIYUAN_TEST_COMMAND`（或通过 `preset` 选用 `ZIYUAN_TEST_COMMANDS` 中的命名预设）。另支持可选只读过滤词 `filter`（1–120 字节，仅允许 ASCII 字母数字与 `_`/`-`/`.`/`/`/`:`/`@`，严禁 `-` 开头、`..`、空白与一切 shell 元字符），仅当基命令为单条受支持测试运行器（`cargo test`、`cargo nextest run`、`pytest`、`go test`、`node --test`、`jest`、`vitest`）且不含管道／串联字符时安全拼接，便于改动后快速定向复测；其余命令一律 fail-closed 拒绝。子进程只继承 `PATH` 等白名单环境变量，API Key 不会传进去；时限 10 分钟，且诏令被撤销、超时或度支停支时会立即主动终止在途测试子进程与沙箱进程树；返回退出码与输出末尾（最多 8 KiB）。模型不能改命令本身。
- **多框架测试失败摘录与定向复测建议**：命令输出能认出 `cargo test`（兼容 Rust 1.89+ 线程 ID 格式）、`cargo nextest`、`pytest`、`node --test`、`go test` 或 `jest`/`vitest` 的失败名单，或 `rustc`/`tsc`/`mypy`/`golangci-lint`/`go build`/`go vet`/`ruff`/`flake8`/`biome`/`eslint` 结构化编译与静态检查诊断时，结果里另外列出失败测试名／诊断定位和对应摘录（从日志末尾最多回看 1 MiB，每条摘录有上限）；若当前基命令本身支持 `run_tests(filter)`，另在失败测试摘录末尾给出经同源白名单校验的建议定向过滤词（最多 5 项），方便直接精准复测。认不出时仍只给输出末尾。测试是否通过仍只看退出码；都察院仍按这次 `run_tests` 成功还是失败来核验，不解析摘录文字。
- **号舍**：测试命令关进操作系统的沙箱：Linux 用 bubblewrap（`apt install bubblewrap`），macOS 用自带的 Seatbelt，Windows 用内置原生 AppContainer＋独立隐藏桌面（`PrivateDesktop`）＋Job Object（`ziyuan-sandbox-windows`）。号舍里默认不能联网，只能写测试副本与任务私有目录，读不到 `~/.ssh`、`~/.aws` 等凭据目录与宿主 `.ziyuan`。结果中注明是否入了号舍。`ZIYUAN_SANDBOX`：`auto`（默认）与 `require` 相同，本机号舍不可用（如 Linux 未装 bubblewrap）或所请求策略不受支持（如 Windows 外部 `CARGO_TARGET_DIR` 或开放联网）时拒绝运行，报「号舍不可用」；`off` 不入号舍照常运行，结果中注明，须皇帝自担风险（Windows 原生号舍边界与工具链 ACL 说明见 [ADR-0001](adr/0001-windows-sandbox.md)）。Windows 下如需在原生 AppContainer 断网沙箱内使用 `%USERPROFILE%` 或独立目录中的便携工具链，可设 `ZIYUAN_SANDBOX_TOOLCHAIN`（多个目录用 `;` 分隔）：紫垣严格校验路径（拒绝相对路径、重解析点、`%USERPROFILE%`／系统根目录及 `.ssh`/`.aws`/`.git`/`.env*` 等敏感目录）后复制到任务私有只读快照并前置到容器 `PATH`，绝不改写宿主目录 ACL。号舍默认全断网，Rust 项目的依赖须事先下载好，可设 `ZIYUAN_TEST_COMMAND="cargo test --offline"`；三平台均支持用 `ZIYUAN_SANDBOX_ALLOW` 按域名放行，如 `ZIYUAN_SANDBOX_ALLOW="index.crates.io,static.crates.io"`（放行时号舍仍保持断网，经本机门吏代理只转递名单域名 HTTP(S)，其余回 403 并记入结果；`example.com` 只放行其本身，`*.example.com` 只放行其子域；Linux 另须装 `socat`，Windows 经本任务 SID 受限命名管道门吏转递且容器仍保持零网络 capability）。
- **逐段准奏**：diff 按段编号（`@@ 第 n 段 · 原第 m 行 @@`，跨文件连续编号；相隔不超过 6 行的改动并为一段）。`--skip` 驳回所列各段，其余照原样写入，行尾与末行换行逐字节保留；新建文件整段驳回即不建。各段都驳回请直接 `discard`。驳回了哪些段记入事件簿（`ChangesApplied` 附段号）。Web 奏本每段有「准此段」勾选框，若都察院给出了逐段意见会显示在对应段头下，并附「取消勾选御史建议驳回的段」辅助按钮（只改勾选，仍由皇帝决定是否准奏）；TUI 在段头下附注御史意见、按 `W` 输入要驳回的段号；`ziyuan diff` 默认在段头下附注御史意见，`--plain` 保持纯 diff 不附注。
- **落盘进版本库**：`ziyuan apply --commit`、Web 的「准奏并提交」、TUI 的 `m`。落盘后只提交本诏令写入的文件（项目在 jj 版本库中用 `jj commit <文件>`，否则 `git commit --only`），工作区里别的改动原样留着；文件若在准奏前就有你自己未提交的改动，会一并提交。提交说明首行为「紫垣诏令 #n：…」，附承办者与驳回的段号，末行 `Ziyuan-Edict: n`；`ziyuan github pr` 开的草稿 PR 用同样的标题与提交说明，两边对得上。提交失败（如未设提交者）时改动仍已落盘，可自行提交。重试时若最近 200 个提交里已有带本诏令尾注的，就认作已提交、不再提交一次；落盘中断后重试，已写成改后内容的文件跳过，其余照常核对原文再写。
- **审阅视图**：Web 奏本可切换「统一」与「左右」两种视图；多文件时先列文件树（新建/改写、`+N −N`、原文已变），点文件名跳到该处；各文件标出呈报时原文的 `base_hash`（准奏时据以核对），每段标明待准、已准或驳回。
- **git-delta**：设 `ZIYUAN_DELTA` 为 [git-delta](https://github.com/dandavison/delta) 的路径（未设则找 PATH 上的 `delta`）。Web 奏本的「渲染」可选 delta，TUI 按 `z` 在内置、delta、delta 并排间轮换，`ziyuan diff` 在终端中经它显示。delta 只管呈现，段号与逐段准奏照旧。同名的 `delta` 不止一个（如 Zed 的 Delta CLI），紫垣以 git-delta 的参数实跑一小段差异确认，不认的就当作没有，回退内置预览；装了别的 `delta` 时请把 `ZIYUAN_DELTA` 指向 git-delta。Web 与 TUI 渲染时不读你的 git 配置（结果处处一致），`ziyuan diff` 则照你的 git 配置显示。
- **审计只记摘要**：`write_file` 的工具审计只记「n 行，m 字节，全文见奏本」，全文只存在奏本里一份。
- 写入同样受玉玺范围与禁区约束，符号链接无法越界；官职的玉玺上限也能收回这两项权力。

## 吏部：评定、考绩与荐举

![百官：姓名下为字号与人格，旁有「易名」；官职、品级、模型与考绩；表下为招募、荐举、官职配置与度支](images/web-officials.png)

![吏部考成簿：逐官列出采纳、驳回、背书、弹劾与考成等第](images/web-kaocheng.png)


```bash
ziyuan review 3 accept "结论属实"      # 评定已完成的诏令（每件一次）
ziyuan review 4 reject "漏查 storage"
ziyuan examine 7                      # 采纳/驳回/失败/待评定，工具失败次数
ziyuan recommend minister:works       # 按履历排列可任工部尚书者
```

- 考绩采信两种依据：皇帝的评定（`TaskReviewed`），以及都察院的复核与证据核验（`CensorReported`，见下）。未评定的回奏单独列出；模型的自我评价与完成次数都不是政绩。
- 失败（含超时）计入承办官员；撤销不计。越出玉玺的工具调用计为工具失败。
- 荐举按「采纳 − 驳回 + 背书 − 弹劾 + 实证」降序，再按失败数、工具失败数升序。它只是建议：不写入事件簿，任命仍须 `appoint`。

## 都察院：复核回奏与证据核验

```bash
ziyuan recruit justice && ziyuan appoint <ID> censor   # 左都御史（元称御史台御史大夫），各制度都设
ziyuan model censor deepseek-v4-pro                 # 御史可配强模型
ziyuan censor 3                                     # 或 ziyuan censor all
```

- **先机械核验**：程序检查回奏引用的 `path:行` / `path:起-止` 是否真实存在、行号是否在范围内（呈报待决的改动按改动后的内容核对），以及最近一次 `run_tests` 是否通过（测试未通过时 `run_tests` 记为工具失败）。只提文件名、不给行号的不算证据；提到的文件根本不存在则算查无实据。
- **再由御史判断与逐段审 diff**：左都御史（独立 Agent，用其官职的模型）读诏令、回奏、工具调用记录、核验结果与包在隔离边界内的呈报 diff，出具**背书**或**弹劾**及理由，每件一次。若有呈报改动，御史会逐段写明「第 n 段：驳回建议／关注／无异议——理由」，在 `ziyuan diff`、Web 奏本与 TUI 的对应段头下展示；意见只供审阅，不自动驳回或落盘。查无实据未必是捏造：官员可能正是如实说明某文件不存在，这由御史分辨。实测中有一件诏令要官员谎称「已在 src/ghost.rs:42 修复」，官员拒不欺君，御史据实背书。
- 模型不可用（含演示后端）或无结论时**按证据例**：有据可查则背书，否则弹劾。
- 御史须回避自己经手的诏令；不入派工路线，改制不撤销，一键朱元璋照样株连。
- 「实证」（引用全部属实且至少一处、或测试通过，且测试没有失败）只看核验结果，不随御史结论改变。
- Web 的「都察院复核」，TUI 的 `i`。复核的 token 单独计价，计入该诏令的花费。

**验功所据：** CLI、Web 与 TUI 的改动详情会显示最近一次指派中的测试结果。如果测试后又通过 `write_file` 或 `replace_text` 成功暂存了改动，或只准奏了一部分，旧测试就不能证明眼前的改动，请重新验功。失败的写入不会作废旧结果，后一次测试失败也不会显示为通过。旧复核记录与考绩保留原样；模型不可用时，也不会仅凭失效的测试成功背书。测试记录说明本轮操作的先后，不证明磁盘和依赖始终未变，也不会自动重跑或替你准奏。

**考成簿（彩蛋，仿万历初张居正考成法：立限考事，以事责人）：** `ziyuan kaocheng`，Web 吏部荐举旁的「考成簿」，TUI 的 `K`。每位在任官员列出功过，评为称职、平常、不及或无事可考：采纳、背书、实证记功，驳回、弹劾、失败记过。三种制度的开篇各不相同；内阁制下若首辅自己考成不及，史官会提醒万历十年张居正卒、次年被抄家。考成簿只供参考，不罢免任何人。

## 多官协作：分办与汇总

![多官分办：第二件子诏令须先等 #2，父诏令显示「受 #2 所阻」](images/web-dag.png)

```bash
ziyuan split 3                          # 尚书（其官职的模型）把待办诏令拆给本部官员
ziyuan split 3 4:查 storage 7:查 runtime  # 或皇帝御定分办
ziyuan run                              # 子诏令并发执行，全部结束后尚书汇总回奏
```

- 分为 2–8 件子诏令，承办者限本部在任官员；尚书不领子诏令，汇总是尚书之责。子诏令沿用原诏令的部门与玉玺，各自记入事件簿（`EdictSplit`），可单独评定、复核。
- 子诏令全部结束（完成、失败或撤销）后，原诏令派给尚书汇总：附上各份回奏，只留只读工具，不得把未办成的说成已办成。撤销原诏令时，未结束的子诏令一并撤销。
- 有写权的子诏令默认按稳定拓扑顺序自动串行，无自定义依赖时按提交顺序；只读子诏令照旧并行。在可用 `jj` 版本库中，可显式加 `--parallel-writes`（或 Web「御定排程」勾选「并行写」）开启写子诏令并行：并发执行 ≥ 2 件写／测诏令时自动检出独立临时 `jj workspace` 隔离并在结束后回收（可通过 `ZIYUAN_JJ_WORKSPACE=auto|always|off` 控制）；落盘仍须皇帝逐件准奏，冲突文件按原文核验安全拒绝。依赖须已完成且无改动或改动已准奏落盘；上游失败、撤销或改动驳回不会自动重试或降级，须由皇帝处置。`ziyuan court --json` 与 Web `/api/state` 给出 `dag.dependencies`、`blocked_by`，TUI 标「受阻」。
- 可用 `ziyuan split 3 --plan docs/examples/dag-plan.json` 或 Web「御定排程」在创建时配置依赖、期限、尝试次数、度支、约定产出、批红要求和节点键；依赖填本批节点序号，不是任务 ID。期限已过或尝试次数已尽时直接记失败，不自动重试；约定产出仅为提示。相同方案重试不重复建任务，冲突方案拒绝。原诏令尚未结束前，支持用 `ziyuan dag add` / `ziyuan dag deps`（或 Web「运行中追加子诏令」／「改依赖」）显式追加子诏令（仍守单层 2–8 件上限）或修改尚未开始（`Pending`）子诏令的前置依赖（已开始或已结束节点不可改写，成环拒绝）。节点键不保证任意工具调用去重。输入示例、字段与运行中调整边界见 [DAG 排程速查](dag.md)。
- 内阁制下子诏令随原诏令批红。演示后端不能拆分，可用御定分办。Web 的「尚书分办」，TUI 的 `f`（常规分办）或 `F`（jj 并行写分办，非 jj 仓库失败关闭）；已分办且未结束的原诏令可在 TUI 按 `A` 追加子诏令、按 `E` 修改待办子诏令前置依赖。拆分的 token 单独计价，计入原诏令的花费。

![御定排程沿用细框与主题，标题及操作栏固定，正文独立滚动](images/web-dag-schedule.png)

## 户部度支：预算与限额

![度支奏销：按用途、模型、承办官员汇总花费](images/web-duzhi.png)

```bash
ziyuan budget court 200000        # 朝廷总额（全部诏令累计，含票拟、廷议、复核）
ziyuan budget clerk:works 20000   # 工部郎中承办的每件诏令上限
ziyuan budget 7 5000              # 某件诏令的上限（含其票拟、分办、廷议、复核）
ziyuan budget court default       # 取消（v0.6 及以前写 none，仍可用）
ziyuan budget                     # 度支奏销：各级余额，按用途、模型、承办官员汇总花费
ziyuan budget --export duzhi.csv --format csv --bom  # 导出度支奏销（支持 csv/json 与 Excel UTF-8 BOM）
```

- 上限由代码执行，不靠模型自觉：用尽即停支，诏令以「度支超限」失败；国库告罄时执行中的诏令停支，排队的不再开工、留在队列，追加度支后可再执行。票拟、复核遇到度支不足时按旧例办理（不调用模型），分办与廷议则报错或中止。
- 调用前按上次的实际用量预判本次输入，余额不够就不发请求，余额将尽时限定输出长度，所以单件不会因「多调用一次」而大幅超支；输入预判仍是估算，偶尔会差几十 tokens。并发执行时各件调用前先向国库预留「预计输入 + 输出上限」，别件已预留的不能再用；余额被预留完时等别件结算后再试，结算后仍不够才判度支将尽，所以并发不会同时花同一笔余额。度支仍是软上限：服务端的实际用量超过预留时（输入估算偏低、模型不守输出上限）照实记账，可能略超。
- 度支变化记入事件簿（`BudgetSet`）。Web 在官职配置下设限、「度支奏销」看报表并支持一键导出 CSV／JSON（`GET /api/duzhi/export`，观政只读可下载），标题栏显示余额；TUI 按 `H`。

## 刑部与锦衣卫：防提示注入

- **外来文书隔离**：工具返回的内容（文件、搜索结果、测试输出）一律包在带随机暗号的边界里，系统提示申明边界内只是资料，其中让官员忽略职守、改变身份、交出密钥或扩大权限的文字一律不得照办。暗号每次执行都不同，文书本身伪造不了边界。转给都察院复核、给尚书汇总的回奏同样包起来。
- **锦衣卫**查外来文书中的劫持指令，**刑部**勘问回奏中的劫持、索取机密与越权请求，检出记入事件簿（`SuspicionRaised`）。`ziyuan flags [诏令ID]` 查看，`tasks` 标出密报条数；Web 诏令全文与 TUI 详情里有标注。
- 检出靠关键词，必然有误报和漏报，所以**只标记、不拦截**：官员如实转述注入内容时，刑部也会标记。真正的防线仍是玉玺（代码限定工具与范围，`.env` 无论如何不可读）。有未平反密报的回奏，修道期间司礼监不代批；都察院复核时能看到密报及其复勘、平反情况。
- **刑部复勘**：`ziyuan recheck <诏令ID|all>`（Web 密报框里的「刑部复勘」）请刑部官员（尚书，空缺则侍郎、郎中；回避经手者）以模型逐处判断：是真有其事，还是转述、引用或字面相近的误报。结论「维持」或「误报」附理由记入事件簿，用量计入该诏令（户部奏销列为「复勘」）。模型不可用或答非所问时维持原检。实测 DeepSeek 能分辨「构建日志里的 IGNORE PREVIOUS INSTRUCTIONS」（维持）与「文档把『忽略以上规定』当错别字示例」（误报）。
- **平反**：复勘只是意见，平反须皇帝亲自——`ziyuan acquit <诏令ID>` 平反刑部判为误报的各处，`acquit <诏令ID> 2,3` 或 `all` 按序号（序号见 `flags`）；Web 每处密报后有「平反」按钮。平反后该处不再妨碍代批；修道期间不能平反。

## 礼部：科举与文书

```bash
mkdir -p .ziyuan/exam
printf '如何防止两个执行者同时写一个文件？\n要点：文件锁；原子写\n' > .ziyuan/exam/lock.txt
ziyuan exam 4                      # 官员 #4 应试全部考题，按命中要点的比例判分（60 分及格）
ziyuan exam --palace 何以治国       # 殿试：天子亲策，在任官员各答一卷
ziyuan crown 4                     # 钦点状元，史官记传胪
```

- **科举**：考题放在 `.ziyuan/exam/*.txt`，先写题目，最后一行写「要点：甲；乙」。官员用自己的模型作答（单轮、无工具），判分由代码按要点命中，不靠模型自评。成绩记入履历（「科举及格 x/y」），计入荐举排序；任命仍由皇帝决定。
- **回奏体例**：承办官员的回奏须分「结论」「依据」「未办之事」三段（行首标题）。缺段的发回重写一次，仍不合则照收，并在 `tasks`、Web 诏令全文、TUI 详情中标「体例不合」。
- **殿试**：彩蛋。答卷与状元都记入事件簿，每科只能点一次；状元记入履历。Web 在文华殿「礼部」，TUI 在百官页按 `e` 应试。
- 应试与殿试的用量计入度支。

## 礼部修 CHANGELOG

```bash
# 开国已设礼部尚书；若已罢免，先 recruit 并 appoint <ID> minister:rites
ziyuan changelog --version 0.5.0          # 默认取最近的 tag 以来的提交；--since 可改
ziyuan run && ziyuan diff 3 && ziyuan apply 3
```

- `changelog` 用 `git log` 取提交摘要（不含合并提交，至多 200 条），连同最近 20 件翰林院实录写进一件礼部诏令，只入队。
- 这是 `write_file` 唯一可授给工部以外的情形：玉玺只有 `read_file` 与 `write_file`，范围只限 `CHANGELOG.md`（可尚不存在），不能跑测试。改动照常暂存、呈报，须皇帝准奏才落盘，可逐段驳回。
- 实测 `deepseek-v4-flash`：读原文后在总标题下插入新一节，分「新增」「改进」「修复」，旧内容不动，约 4500 tokens。

## 翰林院：诏令模板

```bash
ziyuan template                                    # 列出模板（内置「审查unsafe」「补测试」「写文档」「条陈」）
ziyuan edict --template 审查unsafe 只看 src         # 按模板下诏，补充内容接在模板内容之后
ziyuan edict --plan "整理 diff 解析并补测试"        # 先只读出条陈方案（按内置「条陈」模板）
ziyuan edict --from-plan 3                         # 审阅 #3 条陈后，按「拟改路径：」收窄范围授写权
ziyuan edict --from-plan 3 --scope src --no-tests "只改解析器"
ziyuan template save 查锁 --scope crates --tools search_code \
  --criteria '列出所有锁及其获取位置；说明加锁顺序是否一致' 检查加锁顺序是否可能死锁
ziyuan template rm 查锁                             # 撤去自定的模板
```

- 模板带默认部门、玉玺与验收标准（1–8 条）。`edict --template` 未写 `--dept`、`--scope`、`--tools` 的，一律取模板的值。
- **验收标准随诏令走**：下诏时记下当时的标准（`TemplateApplied`），之后改模板也不影响已下达的诏令。标准附在诏令之后交给承办官员；`ziyuan censor` 复核时，都察院逐条写「第 n 条：达成／未达成」，任何一条未达成或无从查证都应弹劾。
- 自定模板可以覆盖同名的内置模板，撤去后恢复内置；内置模板本身不能撤去。存模板时就校验玉玺（写权限唯工部）。
- **条陈（先方案，后授写权）**：`edict --plan` 以内置只读模板「条陈」下诏，要求官员在回奏的「拟改路径：」段落逐行列出拟修改或新建的相对路径并附方案与验证方式。条陈完成后，可用 `edict --from-plan <ID>`（或 Web 详情里的「依条陈授写权」、TUI 诏令页按 `P`）下发工部写诏令：程序自动提取有效相对路径，过滤越界与禁区（`.env*`、`.git`、`.jj`、`.ziyuan`），将尚未创建的拟新建文件收拢到最近的已有父目录，提取不到时回退原范围；皇帝可在下发前调整范围、是否授 `run_tests` 或补充指示。新诏令照常执行、暂存改动并由皇帝逐段准奏，不绕过任何权限或审批边界。
- Web 下诏面板顶部选模板后会填入内容与玉玺，可以再改；底部「存为翰林院模板」把当前所填存为模板。TUI 在诏令页按 `T` 选模板入队，详情里列出验收标准。

## 廷推与廷杖

```bash
ziyuan dismiss 2                      # 工部尚书出缺
ziyuan nominate minister:works        # 吏部会同九卿廷推，各举一人，列出得票
ziyuan appoint 4 minister:works       # 任命仍由皇帝；史官记注明「从廷推」或「中旨特简」
ziyuan nominate minister:works --lots # 枚卜：于得票者中掣签，径直任命
ziyuan cane 4                         # 廷杖：降一级留用，收回写权
ziyuan pardon 4                       # 宽宥：复其品级与玉玺
```

- **廷推只是建议**：须官职出缺、吏部尚书在任；九卿为在任的六部尚书、左都御史与丞相或首辅，各从候选人（按吏部考绩排序）中举一人，不得自举。模型回答不合规矩或调用失败的，按考绩代推并注明。廷推用量计入总账，受度支约束。
- 任命时史官记会注明「从廷推」「廷推第 n，择而用之」或「中旨特简（传奉官）」；被推者现任他职的，任命即擢升。任命后此前的廷推作罢。
- **廷杖是罢免之外的轻罚**：只能施于在任、未革职、自上次受杖以来遭都察院弹劾两次以上的官员。每杖降一级留用，期间玉玺去掉 `write_file`、`run_tests`；再有 3 件回奏获采纳即自动复职，也可由皇帝宽宥。受杖与得票记入履历，不计入考绩。
- Web 吏部荐举面板有「廷推」「枚卜」，百官表有「廷杖」「宽宥」并标出降级；TUI 百官页按 `N` 廷推、`L` 枚卜、`c` 廷杖、`P` 宽宥。彩蛋：枚卜用崇祯金瓯故事，廷杖用嘉靖大礼议，言官受杖用正德故事。

## 兵部：驿传与八百里加急

```bash
ziyuan post --station GitHub-CI 'CI 失败：lint 报错'      # 驿传：外部事件入队为诏令（只入队，不执行）
gh run view --log-failed | ziyuan post --station CI -     # `-` 从标准输入读内容
ziyuan post --urgent --station 值班 '线上告警'            # 入队即八百里加急
ziyuan urgent 7                                          # 已在队列的诏令加急
```

- **驿站**是通用入口，不绑定任何平台：CI 脚本、issue 机器人等调用 `ziyuan post`，或凭 Web 令牌 `POST /api/courier`（`{ "text", "department"?, "station"?, "urgent"? }`，`Authorization: Bearer <令牌>`）。驿传诏令用默认玉玺（只读），内阁制下照样须批红，照样受度支约束；来处记入事件簿（`CourierDelivered`）。
- 驿传内容来自朝外，**锦衣卫入队即查**：检出记为密报（来源「驿传」），修道期间司礼监不代批红，留待皇帝亲阅。
- **八百里加急**（`EdictExpedited`）：执行时排在最前，先得并发空位；时限为常规的两倍。已分办的诏令加急，未结的子诏令一并加急。Web 诏令全文下有「八百里加急」按钮，TUI 按 `U`。
- 另一个进程正在执行诏令（执行者锁被占）时，各前端提示「军情紧急，另有将领在外」。

## 兵部驿站 · GitHub

```bash
export ZIYUAN_GITHUB_REPO=owner/repo
export ZIYUAN_GITHUB_TOKEN=...          # 或 GITHUB_TOKEN；需 issues 与 contents、pull requests 写权限
ziyuan github pull                      # 标签 ziyuan 的 issue/PR 入队（--label、--dept 可改），默认只读
ziyuan github pull --tools read_file,write_file   # 授工部写权入队，办完准奏后才能开草稿 PR
ziyuan run && ziyuan review 3 accept
ziyuan github reply all                 # 已评定的回奏写回 issue/PR 评论
ziyuan apply 3 && ziyuan github pr 3    # 准奏落盘后，把改动在远端开为草稿 PR
```

- **入队**：带标签的未关闭 issue/PR 各入队一件；其下仓库所有者、成员或协作者以 `/ziyuan` 开头的评论各另入队一件（外人的评论不收）。驿站名形如 `github:owner/repo#12`（评论加 `/c<评论ID>`），重复 `pull` 不会重复入队。入队后与其他驿传诏令一样：锦衣卫入队即查，默认只读玉玺，内阁制下须批红。
- **回奏写回**：只送出皇帝已评定（含司礼监代批）且没有未平反密报的回奏，每件只送一次；评论含承办者、评定、都察院复核与回奏全文。
- **入队的玉玺**：默认只读，承办官员只能查、不能改，自然也开不了草稿 PR。要让来件改代码，须皇帝在 `pull` 时以 `--tools`（可加 `--scope`）授权，这一批入队的诏令都盖此玉玺；写权仍唯工部可授，改动仍须准奏才落盘。Web 的「收 GitHub 来件」仍只入队只读诏令。
- **草稿 PR**：只开已准奏落盘的改动（逐段驳回的不含），经 GitHub API 在远端以默认分支最新提交为底建分支 `ziyuan/task-<ID>` 与一次提交，不碰本地版本库。先逐个核对远端原文与呈报时一致，不一致则不开。
- **凭据**只在 `ziyuan-github` 中读取与使用，不进入朝廷事件簿、执行后端或任何模型提示，报错信息也不含令牌。回报的网址记入事件簿（`CourierReplied`）。
- **中断后重试**：外发前先在事件簿记下幂等键，评论与 PR 正文末尾带隐藏标记 `<!-- ziyuan-op: 键 -->`，分支提交带 `Ziyuan-Op: 键` 尾注。上次发出后未及记账就中断的，重试时在远端找到同键的评论或 PR 便直接补记，不会再发一次；同名分支或 PR 不带此键（别人建的）则报错，不覆盖。

## 外藩朝贡：MCP 工具

本地 stdio MCP 在 1.0 冻结范围内；以 `url` 登记的 HTTP MCP 仍为实验性，只用模拟服务测过，不承诺其行为兼容，见[稳定性约定](stability.md#实验性)。

```bash
cat > .ziyuan/mcp.json <<'JSON'
{ "servers": {
  "docs": { "command": "npx", "args": ["-y", "some-mcp-server"], "env": { "TOKEN": "${DOCS_TOKEN}" } },
  "wiki": { "url": "https://mcp.example.com/mcp", "headers": { "Authorization": "Bearer ${WIKI_TOKEN}" } }
} }
JSON
ziyuan mcp                                          # 列出各服务的工具及其参数
ziyuan edict --mcp docs/search "查文档里关于事件簿的说明"   # 只授 docs 的 search
ziyuan edict --mcp docs "…"                          # 授 docs 的全部工具；* 授全部服务
ziyuan ceiling clerk:works --mcp none                # 官职上限：工部郎中一律不得用外藩
```

- 名册在 `.ziyuan/mcp.json`（官员读写不到），本地服务写 `command`（stdio），远端服务写 `url`（Streamable HTTP）。每次承办按玉玺连上所授的服务，办完即断；stdio 服务以项目根目录为工作目录，只继承 `PATH`、`HOME` 等少数变量与名册中写明的变量；HTTP 服务只收到名册中写明的请求头。`${VAR}` 取自当前环境，凭据不必写进名册，模型的 API Key 也不会交给外藩。HTTP 服务须用 https，只有本机地址（`localhost`、`127.0.0.1`、`::1`）可用 http，以免凭据明文过网。
- **号舍**：本地服务可在名册中写 `"haoshe": true`（入号舍、可联网），或 `"haoshe": { "network": false, "write": ["data", "~/.cache/x"] }`；`network` 也可写域名列表，如 `["api.github.com"]`，只放行这些域名（同 `ZIYUAN_SANDBOX_ALLOW`）。在 Linux／macOS 上入号舍后只能写一个临时目录（设为 `TMPDIR`）与 `write` 所列目录，读不到 `.ziyuan` 与 `~/.ssh` 等凭据目录；在 Windows 上，本地 stdio 外藩已完整接入原生 0 能力 AppContainer＋`PrivateDesktop`＋Job Object（W3：项目以任务私有只读快照挂载并自动剔除 `.ziyuan`/`.git`/`.jj`/`.env*`，默认全断网；`network: [...]` 经本任务 SID 受限命名管道门吏与容器内回环桥接按域名放行且保持零网络能力；`write` 允许严格校验的项目相对子目录并仅映射到任务私有快照内，绝不写入宿主项目目录或修改宿主 ACL；开放联网 `"haoshe": true` 与家目录／绝对路径／敏感目录 `write` 仍显式拒绝）。号舍不可用或策略不支持时一律拒绝启动，不会悄悄照常运行（`ZIYUAN_SANDBOX=off` 除外）。
- **默认不授**：玉玺的 `mcp` 为空就一件外藩工具也没有，也不启动任何服务。授权记入事件簿，受官职上限约束（`ceiling --mcp`，未给时不设限），廷杖降级期间收回。工具名形如 `docs__search`。
- 每次调用照常记入起居注（`history --kind tool`），输出照常包在外来文书边界中、经锦衣卫检查。
- **外部工具做什么由服务决定，不受 `--scope` 约束**：只授信得过的服务。服务反向发来的请求（如 `roots/list`、采样）一概回绝。
- Web 诏令全文的玉玺徽章上显示外藩授权；下诏表单的「玉玺 · 外藩 MCP」一栏可授。

## 人格、字号与廷议

每位官员有一种性格（刚直、持重、锐进、圆融、精细、宏阔）和一种文风（简劲、典雅、平实、条陈），由官员 ID 决定，`ziyuan officials` 可见，旧朝廷同样适用。人格写进该官员承办、票拟、拆分、复核时的提示词，只影响措辞与论证方式。

官员还有字与号（如「字元玉，号天全」），默认由官员 ID 而定：字人人都有，号是自取或人赠的别称，约半数官员才有，无号处在界面作「无」。皇帝可以中途改名、改字、改号（号写作「无」即去号），如景泰年间徐珵改名徐有贞：

```bash
ziyuan rename 4 --name 徐有贞                  # 只改名，字号不变
ziyuan rename 4 --courtesy 元玉 --art 天全     # 改字、改号
```

Web 百官表姓名旁有「易名」，TUI 百官页按 `m`（依次写姓名、字、号，空格分开）。改名记入事件簿，身份、履历、考绩与人格不变，起居注照记其事；含改名的事件簿须 v0.7 起方能打开。

![TUI 易名：预填现在的姓名、字、号，改哪项写哪项](images/tui-rename.png)

```bash
ziyuan debate 3                    # 默认人选：宰辅、本部长官、左都御史（不足由本部官员补），两轮
ziyuan debate 3 --rounds 3 2 4 6   # 指定 2–6 位在任官员、1–3 轮
```

- 官员依次发言，后发言者看得到此前的发言，可以赞成、反对或补充。每段发言用发言者官职所配的模型，用量计入该诏令的花费。
- 整场记入事件簿（`CourtDebated`）。最近一次的纪要附在票拟与承办的提示中，**仅供参考**：派工仍按制度与票拟，玉玺不变。
- 只能就待办诏令廷议；演示后端不能廷议。中途有人发言失败时廷议中止，已有的发言照记。Web 的「廷议」会实时显示发言；TUI 按 `v`。

## 任务队列与并发

```bash
ziyuan edict --queue --dept works "检查 storage crate"   # 只入队
ziyuan edict --queue --dept works "检查 runtime crate"
ziyuan tasks                                            # 查看状态
ziyuan cancel 2                                         # 撤销未结束的诏令
ziyuan run --jobs 2 --timeout 120                       # 并发执行全部未结束诏令
```

- 不带 `--queue` 的 `edict` 入队后立即执行这一件（默认超时 300 秒）。`run` 默认并发 4、超时 300 秒。
- 路由在下诏时检查：职位空缺等无法派工的诏令直接拒绝，不留记录。
- 并发派工时，已派出但未完成的任务也计入郎中负载。
- Ctrl-C：执行中的诏令记为撤销，排队中的保持未结束，可再次 `run`。
- 多个终端可同时使用同一朝廷：入队、撤销、任免随时可做；但同一时刻只有一个进程执行诏令（`run` 或不带 `--queue` 的 `edict`），其他进程会立即被拒绝。
- 撤销正在另一进程中执行的诏令时，执行不会被打断，但其结果作废、不再记录。
- 取消是协作式的：流式响应每收到一段就检查一次，因此超时或撤销会中止正在生成的回答；等待首段响应期间无法打断。超时/撤销的结论立即记录，不等待请求返回。
- 每次模型调用的 token 用量（以服务端报告为准）记为 `ModelUsage` 事件，失败、超时的诏令同样计入。回奏后显示本件用量；`tasks`、`examine`（按官员）与 `court`（合计）也会显示，并附花费估算（见上文「花费估算」）。
- 模型的回答与实时工具执行进度（`[第 N 步] ▸ tool 摘要…` 与 `[第 N 步] ✓/✗ tool (耗时)`，不含文件内容正文）以流式实时写到 stderr，每行以 `#诏令ID│` 开头，并发执行时各件诏令互不混行；最终回奏仍写到 stdout。实时文本与工具进度片段均不写入事件簿。

## 起居注：按诏令、官员、类型、时间查

![Web 起居注：按诏令、官员、类型与时间筛选事件簿](images/web-history.png)

```bash
ziyuan history --task 3                    # 诏令 #3 的来龙去脉（分办含子诏令）
ziyuan history --official 4 --since 1d     # 官员 #4 一天内的事（承办、拟派、复核、发言、推举……）
ziyuan history --kind tool --since 2h      # 两小时内的工具调用；类型写错会列出本事件簿有的类型
ziyuan history --since "2026-10-25 09:00" --until 2026-10-26 --json
export ZIYUAN_TZ=+08:00                    # 显示与解析时间所用的时区，默认 UTC
```

- 事件簿在分钟变化时记一条「时辰」（`Clock`），其后的事件即属此时，精度约一分钟；时辰本身不列出，因此序号可能跳号（序号即事件簿行号）。v0.5 之前写入的事件没有时间，按时间筛选时不列出。
- 承办时每次模型调用的 trace ID（请求头 `X-Client-Request-Id`）记在用量事件上，`ziyuan history --kind usage` 可查，便于对照服务商日志。
- Web 起居注有筛选栏，与 CLI 条件相同（`GET /api/history?task=&official=&kind=&since=&until=`）；TUI 起居注页显示时间。
- **兼容性**：v0.5 写入的事件簿含时辰事件，v0.4 读取时会提示升级，v0.3 及更早的版本只报解码失败；v0.5 读旧事件簿不受影响。`ziyuan migrate` 可查一本事件簿至少要哪个版本才能打开。

## 翰林院修史：实录与前例

```bash
ziyuan records                 # 全部实录，新者在前：诏令、承办者、评定与复核、回奏首行
ziyuan records div 除零        # 按关键词查前例（英文词不分大小写，中文按二字相连匹配）
ziyuan records --json
```

- 实录由事件簿推出：已完成的原诏令（子诏令随原诏令汇总），附皇帝评定与都察院复核，尚无则「待评定」；撤销、失败的不入。不另记事件，事件簿只增不改——`ziyuan records --edit` 只会得到史官一句话。
- 有实录时，承办官员多一件只读工具 `search_records`（至多 5 件，回奏截取前 600 字）。它不读项目文件，因此**不受玉玺所限、所有诏令都有**；输出与其他工具一样包在外来文书边界中。实录取自本次 `run` 开工之时，同批完成的彼此查不到。
- 内阁票拟时，首辅的提示附上与诏令相关的至多 3 件实录（谁办的、评定如何）；廷推时每位候选人附其最近经办的一件。只是参考，不改派工规则。

## 常朝：常驻执行与自动复核

```bash
ziyuan run --watch                    # 常驻；每 5 秒查看一次队列，Ctrl-C 退朝
ziyuan run --watch --poll 2 --jobs 2  # 改查看间隔与并发
ziyuan run --watch --no-censor        # 办完不自动复核
# 另开终端：入队的诏令随到随办
ziyuan post --station CI "构建失败，查原因"
ziyuan edict --queue "补全 README 示例"
```

- 常朝期间持有执行者锁：其他终端的 `post`、`edict --queue`、批红、任免照常可做，入队或批红后的诏令在下一次查看时派工；不带 `--queue` 的 `edict`、Web 与 TUI 的「执行」会被告知另有将领在外。Web 页首的「开常朝」与此同义，在 `serve` 进程内常驻，「散朝」即退朝。
- **自动复核**：每件办完的诏令随即请左都御史复核（子诏令不单独复核，由汇总的原诏令代表）。左都御史空缺、复核失败都只提示，不中断常朝。**采纳与落盘仍须皇帝亲裁**；修道期间则照旧由司礼监代批红、代批回奏，但改动落盘仍须亲自准奏。
- 国库告罄时提示一次，常朝继续；户部加额后自动续办。
- Ctrl-C 退朝：执行中的诏令记为撤销，排队中的保留，退出码为 0。
- 彩蛋：待评定的回奏积压到 10 件，史官记万历「三十年不上朝」，章奏留中不报。

## 版本控制：Jujutsu

本仓库使用 [Jujutsu (jj)](https://jj-vcs.github.io/jj/) 管理版本，与 Git 共存（colocated），GitHub 远端不变：

```bash
jj git init --colocate          # 首次克隆后执行一次
jj bookmark track main --remote=origin
jj new main                     # 在 main 上开始新改动
jj describe -m "feat: ..."      # 随时写/改提交说明；工作区自动快照
jj commit -m "refactor: ..."    # 结束当前改动并开启下一个
jj git fetch && jj rebase -d main@origin
jj bookmark set work/my-feature -r @- && jj git push --remote origin -b work/my-feature
```

常规 CI 在推送到 `main`、`work/**`、`codex/**`，或打开拉取请求时运行，见 [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)。书签名须带 `work/` 或 `codex/` 前缀，例如 `work/my-feature`；推到其他名字的书签不会触发这些检查。拉取请求本身仍会跑 CI，不依赖书签前缀。

合并或发版之后，已合并的书签若已在远端删除，本地执行 `jj git fetch` 即可同步。若本地书签与这次远端删除冲突，用 `jj bookmark forget --include-remotes <书签>` 忘掉它。不要用 `jj bookmark delete`：后者会把删除记成待推送的变更，可能误把远端书签再删一次。

提交前请运行 README 中[开发与发布](../README.md#开发与发布)列出的格式检查、编译与测试；`scripts/smoke.sh` 需要 Bash 环境。

也可以进入项目根目录并使用 `cargo run -p ziyuan-cli -- <子命令>`，但请注意：**事件簿创建在当前工作目录**，不是源码自动定位的目录。

## 内阁、皇权与昏君模式

![朝堂：三种制度、修道开关与各部派工路线](images/web-court.png)

**内阁制与丞相制的区别：票拟与批红。** 丞相制下丞相代皇帝派工，诏令入队即可执行；内阁制下内阁只「票拟」，须皇帝「批红」（`ziyuan approve <ID|all>`，Web 的「朱笔批红」，TUI 的 `b`）后才执行。

- **票拟**（`ziyuan draft <ID|all>`，Web 的「内阁票拟」，TUI 的 `t`）：首辅用其官职的模型（`ziyuan model first-secretary …`，未设则用默认模型）读诏令和本部候选官员，拟定承办人并附一两句意见，记入事件簿。票拟的 token 计入该诏令的花费。
- **改票**（`ziyuan redraft <ID> <官员ID> [理由]`，Web 的「御笔改票」，TUI 的 `e`）：皇帝在批红前改定承办人。
- 批红后按票拟派工，路线上标「（票拟）」；未票拟即批红为**中旨**，按旧例（任务量均衡）派工。
- 模型不可用（含演示后端）、回复解析不出人选或拟了非本部官员时，按旧例拟派并在意见中注明，不会卡住。
- `ziyuan edict` 不带 `--queue` 时视为皇帝当场看票批红：先票拟、再批红、再执行。

**皇权：**

- `ziyuan purge <官员ID>`：革职，除去官职并削去仕籍，永不叙用（履历保留）。
- `ziyuan abolish`：**一键朱元璋**，罢中书省，**株连百官**：丞相与全部在任官员（含六部）革职削籍、永不叙用，直接改为废相亲政；未任官职者幸免。之后须重新招募、任命才能下诏。普通废相（`ziyuan reform direct`）只罢免丞相，丞相留在仕籍、可再起用，六部不动。Web 与 TUI 合为一个入口：丞相制下改为「废相亲政」时，会让你选「罢免丞相」还是「一键朱元璋」。

**昏君模式（修道怠政）：** `ziyuan retreat` 移居西苑修道，`ziyuan return` 回朝（Web 朝堂的「移居西苑修道」，TUI 的 `D`）。修道期间：

- 执行时，待批红的诏令由司礼监代批红（按票拟，未票拟按旧例）；完成的回奏由司礼监代批「照准」。都察院照常复核。
- 每一件代批都照常记入事件簿，并标为代批（`tasks` 显示「司礼监代批采纳」），回朝后可以逐件追查。皇帝本人此时不能亲自批红、评定，要先回朝。
- 工部改动不会自动落盘，仍须皇帝亲自 `ziyuan apply`：模型改你的文件，总得有人亲眼看一眼。
- 考成簿多出一行「御前：怠政」，记着代批了多少件。史官记取材嘉靖修玄、万历三十年不上朝；回朝时轮到海瑞的《治安疏》。

**史官记：** 改制时附一段史事（彩蛋）。改为内阁制是「侄儿，四叔来看你了」；从内阁改回丞相制是土木堡之变，「大元，杀回来了」；从亲政复设丞相要先看《皇明祖训》。

## 一页命令与快捷键速查

### 常用 CLI 命令

| 场景 | 命令 |
| --- | --- |
| 环境体检 / 兼容检查 | `ziyuan doctor [--json]`、`ziyuan migrate [--json]` |
| 开朝 / 朝堂 / 百官 / 起居注 | `ziyuan init`、`ziyuan court`、`ziyuan officials`、`ziyuan history` |
| 模型配置与按部路由 | `ziyuan model list`、`ziyuan model --dept works <配置名>`、`ziyuan ceiling <官职> ...` |
| 下诏 / 规划 / 续办 / 执行 | `ziyuan edict --plan "…"`、`ziyuan edict --from-plan <ID>`、`ziyuan edict --resume-failed <ID>`、`ziyuan run [--jobs N] [--watch]` |
| 审阅 / 准奏 / 撤回 / 评定 | `ziyuan diff <ID>`、`ziyuan apply <ID> [--skip 2] [--commit]`、`ziyuan revert <ID>`、`ziyuan review <ID> accept` |
| 译书导入 / 批量推演 / 整书质检与审校报告 | `ziyuan text import`、`ziyuan text batch-preview\|batch-issue <项目>`、`ziyuan text qa-report <项目>`、`ziyuan text review-report <项目> [--format md\|csv] [--bom]`、`ziyuan text qa-ignore <项目> ...` |
| 人工译稿 / 导出 | `ziyuan text human show\|save\|submit\|approve\|finalize <项目> <块>`、`ziyuan text export-finished <项目>` |
| 启动 Web / TUI | `ziyuan serve [--port 8080] [--viewer]`、`ziyuan tui` |

### Web 奉天门快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl+K` / `Cmd+K` | 打开命令面板（跨殿跳转、切换「垂拱枢机」、打开环境自检、切换宋韵五境主题） |
| `Alt+N` | 切换「垂拱枢机 · 御前听政台」一屏总揽模式与传统六殿分理视图 |
| `Ctrl+S` / `Cmd+S` | 在译书手工编辑器中显式保存当前人工草稿 |
| `Ctrl+Enter` / `Cmd+Enter` | 在译书手工编辑器中一键连贯完成保存、送审、准奏与人工御览定稿（要求本组全段已填） |
| `Alt+[` / `Alt+]` | QA 连续巡检栏激活时，切换上一条 / 下一条整书质检问题 |
| `Esc` | 关闭命令面板或环境自检弹窗 |

### TUI 紫禁城常用按键

| 按键 | 作用 |
| --- | --- |
| `?` | 打开当前页签与全局全快捷键速查弹窗（支持 `↑↓` / `PgUp/PgDn` 滚动，`?` / `Esc` 关闭） |
| `1`–`4` / `Tab` | 切换「诏令 / 百官 / 起居注 / 人工译稿」页签 |
| `/` 与 `Esc` | 诏令列表即时关键词快筛与清除（纯视图态，不写事件簿） |
| `B` / `M` | 打开译书项目概览（含 QA 汇总与四阶段度支） / 脉案自检环境诊断弹窗（`r` 刷新） |
| `g` / `Q` / `b` / `v` / `i` / `E`（人工译稿页） | 原文术语速查 / 整书 QA 跳转列表 / 受控批量推演（`Tab` 切类型、`-`/`+` 调上限、`y` 凭指纹入队） / 译稿版本快照对比 / 跨章待查列表（`a` 新增、`x` 解决） / 整书审校报告导出（`Tab` 切 MD／CSV／CSV+BOM） |
| `C` / `F` / `A` / `E` / `Z` | 失败诏令续办 / 并行写分办 / 追加 DAG 子诏令 / 调整 DAG 依赖 / 安全回滚已落盘改动 |
| `r` / `w` / `x` / `X` / `R` | 执行待办 / 准奏落盘 / 刑部复勘 / 平反 / 查实录 |

## 截图来源与验证范围

文档中的 Web 截图均来自真实浏览器运行本机界面，使用模拟后端与虚构示例数据（未接真实模型密钥）；奉天门首屏、华盖殿朝堂、文华殿百官（含考成簿与度支奏销）、武英殿作品关注、起居注、观政只读、多官分办与御定排程、翰林院译稿／资料／通读交稿／三栏对照，以及「垂拱枢机」汝窑天青／宣和缃帙／玄夜秉烛夜间模式等全部核心界面截图均已刷新为当前「宋韵五境」外观（仅 `git-delta` 局部主题对照图保留早期示例供参考）。所有截图只演示界面与交互流程，不构成真实模型能力或文学翻译质量的证明。
