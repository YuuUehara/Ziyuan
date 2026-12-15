# 稳定性约定（1.0.0 已生效）

1.0 起，下列对外接口只增不改：可以加新的子命令、参数、字段与事件，但已有的不改名、不改义、不删除。确需破坏兼容时只在下一个主版本（2.0）进行，并在 CHANGELOG 的「兼容性」一节写明。实验性功能及内部实现的例外见下文。

## 冻结的接口

| 接口 | 约定 |
| --- | --- |
| 事件簿 `.ziyuan/court.log` | 格式 v1。新版总能读旧版写下的事件簿（有逐版样本的测试为证）；新增事件或行尾追加的可选字段不升格式版本。旧版读到新版写入的内容时提示升级，`ziyuan migrate` 指出至少要哪一版。 |
| 外藩名册 `.ziyuan/mcp.json` | `servers` 下每个服务写 `command`（可带 `args`、`env`、`haoshe`；`haoshe.network` 为布尔或域名列表）或 `url`（可带 `headers`），二者择一；值中的 `${VAR}` 取自环境。 |
| 令牌 `.ziyuan/web-token`、`.ziyuan/web-viewer-token` | 32 位十六进制，可带换行；内容不合格时重新生成。 |
| 考题 `.ziyuan/exam/*.txt` | 题目（可带「题：」前缀、可多行），其后一行「要点：甲；乙；丙」。 |
| CLI 子命令与参数 | 见 `ziyuan help`。「恢复默认」统一写 `default`，「一件不授」统一写 `none`；`all` 只用于票拟、批红、复核、复勘、回报等可逐件重做的批量操作，落盘、评定、撤销必须逐件进行。 |
| `--json` 输出 | `court`、`officials`、`tasks`、`history`、`records`、`migrate`、`flags`、`mcp`。字段只增不删、不改义；键的顺序不作保证。`court` 与 Web 的 `/api/state` 同构。 |
| 退出码 | 0 成功；1 运行中出错（如诏令不存在、事件簿读不了、模型调用失败）；2 用法错误（未知命令、参数不对）。管道提前关闭与 Ctrl-C 退朝视为成功。 |
| 环境变量 | `ZIYUAN_LLM_MODEL`、`ZIYUAN_LLM_BASE_URL`、`ZIYUAN_LLM_API_KEY`、`ZIYUAN_LLM_PROVIDER`、`ZIYUAN_LLM_PRICE`、`ZIYUAN_LLM_RETRIES`、`ZIYUAN_LLM_PROMPT_CACHE`、`ZIYUAN_MAX_STEPS`、`ZIYUAN_CONTEXT_TOKENS`、`ZIYUAN_TEST_COMMAND`、`ZIYUAN_TEST_COMMANDS`、`ZIYUAN_SANDBOX`、`ZIYUAN_SANDBOX_ALLOW`、`ZIYUAN_SANDBOX_TOOLCHAIN`、`ZIYUAN_JJ_WORKSPACE`、`ZIYUAN_DELTA`、`ZIYUAN_TZ`、`ZIYUAN_GITHUB_REPO`、`ZIYUAN_GITHUB_TOKEN`、`ZIYUAN_CONFIG_DIR`。 |
| Web 驿站 `POST /api/courier` | 凭令牌（`Authorization: Bearer`）投递 `{ text, department?, station?, urgent? }`，只入队。 |

`ZIYUAN_CONTEXT_TOKENS` 为旧工具输出的节略触发阈值（正整数，默认 48000），不是模型硬窗口或度支预算；最近四份输出仍受保护。`ZIYUAN_DELTA` 指定可选 git-delta 可执行文件；未设置时查 PATH，不可用时回退内置预览，不改变逐段审批语义。

## 1.1.0 新增的文件

`text` 项目与 `follow` 关注列表独立存于 `.ziyuan/text-projects/` 和 `.ziyuan/subscriptions/`，各自的 JSON 文件带格式版本。它们不改变 `court.log` 的 v1 格式；含 DAG 的事件簿最低读取版本仍为 `1.0.0-rc.2`。

新工具遇到损坏或更新版本的文件会报错，不会重置为空。请勿手动编辑内部清单或改写原件副本。1.0 忽略这些文件不代表它能使用新功能；新命令及其输出见[翰林院译书指南](novel-translation.md)和[关注教程](subscriptions.md)。`text` 与 `follow` 的命令、参数和退出码按上表约定只增不改；它们 `--json` 输出的字段和内部 JSON 文件格式暂不冻结，变化会写进 CHANGELOG。

## 1.2.0 新增

- **事件簿**：仍为格式 v1，新增三种事件 `TranslationLinked`、`TranslationFinalized`、`TranslationReopened`，`readable_since` 为 1.2.0（独立发布序号 17）。1.1.0 及更早的二进制打开含这些事件的事件簿时**拒绝打开并提示升级**，与此前新增事件的规则相同；`ziyuan migrate` 会指出最先要求 1.2.0 的行。旧事件簿照常可读，本版不要求迁移。
- **CLI**：新增 `ziyuan note` 子命令（札记），以及 `text translate`、`text review`、`text revise`、`text zhupi`、`text finalize`、`text reopen`、`text context approve`、`text status`、`text resume` 与 `follow queue`。全部是新增，没有改名、改义或删去已有子命令与参数。`--json` 的冻结清单在原有子命令上不变，另支持 `note`（以及已有的 `text`、`follow`）。
- **`--json` 字段**：冻结清单仍是上表列出的那些命令；`text`、`note`（以及 1.1.0 的 `follow`）的 `--json` 字段不冻结，变化会写进 CHANGELOG。`court`、`tasks` 等既有命令的字段只增不改，译书关联只表现为任务上新增的 `translation` 字段。
- **文件**：`translations/<项目>/` 是给用户阅读、备份的材料（上下文草稿、导出的原文与上下文、译稿），不属于内部格式承诺；`.ziyuan/notes.json` 与 `.ziyuan/text-projects/`（上下文快照、朱批、项目清单）是内部状态，格式暂不冻结，新版遇到更新版本写入的文件会报错而不会重置为空。
- **旧版不能使用这些功能**：旧版本不认识 `note` / `text` 新子命令，也读不了 `translations/` 的译稿状态与朱批。不要把“旧版不会动这些文件”说成兼容；它只是用不了这些功能。升级后用 `ziyuan migrate` 检查事件簿即可。

## 1.2.1 新增

- **事件簿**：仍为格式 v1，**没有新增事件类型**，`readable_since` 不变（最高仍为 1.2.0）。旧事件簿照常可读，无需迁移；1.2.0 及更早的二进制也不会因为本版新增的内容而拒绝读取事件簿。
- **CLI**：新增 `ziyuan text recovery status|finish|abandon`。全部是新增，没有改名、改义或删去已有子命令与参数。`status` 在仍有未收尾的受管写入时以退出码 1 结束（状态本身读取成功），便于脚本判断是否还能写入。
- **新增内部文件**：`.ziyuan/write.lock`（写锁）、`.ziyuan/write.generation`（世代号，十进制加换行，偶数为空闲）、`.ziyuan/write-protocol`（写入协议版本，当前为 `1`）、`.ziyuan/recovery.json`（恢复记录，带格式版本与 SHA-256 校验）。四个都**不在冻结范围内**，格式暂不冻结，变化写进 CHANGELOG。损坏或由更新版本写入时会报错，不会重置为空。
- **旧版不能安全使用这些工作目录**：1.2.0 及更早的版本不认识这些文件，也不会据恢复记录阻断写入。**不要用旧版本写入由 1.2.1 管理过的工作目录**，否则恢复记录可能与实际状态对不上；确有需要时先把该目录的 `.ziyuan/recovery.json` 核对清楚。

## 1.2.2 新增

- **事件簿**：仍为格式 v1，**没有新增事件类型**，`readable_since` 不变（最高仍为 1.2.0）。旧事件簿照常可读，无需迁移；1.2.0 及更早的二进制也不会因为本版新增的内容而拒绝读取事件簿。
- **CLI**：新增 `ziyuan text recovery temps [--json] [--yes]`，默认只预览。全部是新增，没有改名、改义或删去已有子命令与参数；既有命令的 `--json` 字段一个也不变。
- **新增控制文件**：`.ziyuan-lease-<id>`，建在目标文件所在目录（不在 `.ziyuan/` 内），`<id>` 为 32 位小写十六进制，内容一行 `ziyuan-lease v1 temp=<临时文件名> id=<id>`，由写入者随用随建、改名完成后删除。它可以随时重建，不是用户数据，**不在冻结范围内**；留下或丢失只影响清理判断，不影响译稿、恢复记录与事件簿。
- **准奏顺带清理**：`apply` 在每个目标所在目录内先清可证明陈旧的临时文件，再落盘。行为与输出字段的其余部分不变，清理诊断走 stderr（命令行）；TUI 占着备用屏，写 stderr 只会被下一次重绘抹掉，改为在状态栏那一行追加条数「（N 项临时文件未能清理）」，路径与原因只在 `text recovery temps` 的完整报告里给。
- **只删能证明陈旧的项**：租约被活着的写入者持有、符号链接与 junction、目录、命名不符者与恢复记录引用项一律保留；`--yes` 只授权删除通过全部核对的项，不是强制删除，也不按文件年龄或 PID 猜测。
- **退出码**：沿用冻结约定——跑完为 0（包括预览里列出可清理项），扫描／删除的 I/O 失败与读不了的目录为 1，用法错误为 2。这里有意与 `text recovery status` 不同：`status` 的 1 表示「状态读到了，但还有未收尾的写入」，清理的 1 只表示「这一轮没跑完」。

清理的已知限制如下，按实际情况写明，不声称已覆盖：

1. 极窄窗口：`create_new` 之后、整行内容写完之前被强杀，会留下内容不可解析、未加锁、也不指向任何临时文件的租约残片。清理器无法证明归属，按 `LeaseUnparsable` 永久保留并报告，须手工删除。这里有意选择泄漏而非误删：残片只有几十字节，误删会让活跃写入失去归属证据。
2. 同一目录里只要有一份读不懂或版本未知的租约，该目录本轮的临时文件候选就都不会删除（`LeaseUnknownVersion`／`LeaseUnparsable`／`LeaseIdMismatch`）。宁可不动也不误删的代价是：一份坏租约会让该目录暂时不能自动清理，直到手工处理掉它。
3. 1.2.1 及更早留下的临时文件没有租约，一律报 `TempWithoutLease`，永不自动清理；早期版本写下的残留只能手工确认后删除。
4. 临时文件名回收再用：租约只记录文件名，不记录文件对象身份，「删除临时文件后同名重建」的竞争未验证，本版不处理。
5. 同一进程内的活跃写入不在本协议覆盖范围内：租约只解决跨进程归属判断。
6. Windows 上持有锁并不阻止别的进程改名或删除（std 默认共享模式允许），协议是协作式的，不承诺抵御不受信任进程的并发替换。
7. 符号链接与 junction 形态的候选／租约只用「不是普通文件」这一条覆盖，本机只验证了目录形态；非符号链接的目录重解析点（如云占位符）仍能通过 `is_dir()`，类型判断依赖 `symlink_metadata`。
8. 硬链接数异常既没有定义为保留原因，也没有检查，本版不声称覆盖。
9. **文件系统不支持文件锁时，这个工作目录里写不进去。** 租约靠 `File::try_lock` 加锁；锁不可用（`try_lock` 报错而非“被别人占着”）时 `Lease::hold` 直接失败，于是**每一次受管写入都会失败**，包括与清理无关的准奏落盘——租约在写入路径上，不只是清理路径。部分网络文件系统属于这种情况。这是有意的取舍：没有锁就没有归属证据，宁可拒绝写入，也不留下谁也证明不了陈旧的临时文件。

本项目自身的两处残留，一并写明：

- 恢复记录读不出来时，**自动**清理在这一轮整轮跳过（失败关闭），报告为路径 `.` 的一条 `Problem`——它绝不在猜的状态下删除任何东西；手工命令此时直接以退出码 1 结束，并在错误里说明「一份都没删」。
- 恢复记录里因为「目标内容已等于新内容」而被略过的目标，不在该轮的受保护集合内。这类目标没有待写入的字节，但理论上仍少了一层保护。

## 1.3.0 新增

- **事件簿**：翻译记忆不新增事件类型，不改变格式 v1，也不提高最低读取版本；原文、译稿与批准记录仍是依据，查询缓存不是新的批准记录。
- **CLI**：新增 `ziyuan text memory status|build|search`，均支持 `--json`。建库与搜索可用重复的 `--project` 逐个允许其他项目，默认只有当前项目；搜索须给 `--query`，`--limit` 默认 5、范围 1–50。没有修改已有命令、参数或输出字段。用法见[翻译记忆](memory.md)。
- **退出码**：沿用 0／1／2；状态查询发现尚未建库为 0，没有可用提供方时建库或搜索为 1，缺查询文字或条数不合法为 2。不可用不等于没有命中。
- **配置**：1.3.0 新增 `ZIYUAN_MEMORY_PROVIDER`。未设置、空值或 `none` 不启用计算；`local` 使用本机的 `char-hash-v1`。它不继承聊天模型配置。1.3.0 当时没有远程嵌入；1.15.0 的远程嵌入见本页末节。
- **范围与有效性**：只提供当前有效定稿的段落，读取时重查资格；退回与版本失效的旧缓存不能继续充当有效译法。先按工作目录、明确允许的项目、语种对与内容种类过滤，再为候选计算相似程度；计算方法不符时须重建，不能混用。
- **不冻结的部分**：`.ziyuan/memory/` 是可丢弃、可重建的缓存，格式不冻结；`text memory` 的 JSON 字段与其他 `text` 命令一样暂不冻结。`ziyuan-memory` 的 Rust API 是内部实现，不按独立语义版本承诺兼容。格式或字段变化写入 CHANGELOG，不影响既有冻结接口的约定。
- **不是质量保证**：本地字符方法不是语义模型，分数只是排序依据，没有确定文学适用门槛。参考不会自动采纳，也不获得额外写入权限。后续方法与质量、费用预算须先登记，再经双语人工评测，不能把工程测试当作文学收益证明。

## 1.4.0：原文预览与确认导入

本页按 1.4.0 更新。版本提交的六项跨平台 CI 已通过；发行包与注册表结果分别见[版本验收](acceptance/1.4.0.md)。以下描述兼容边界，实际操作见[翰林院译书指南](novel-translation.md)。

- **CLI 增量**：新增 `text preview`，以及 `text import` 的 `--ruby`、`--heading-level 1|2`、可重复 `--chapter-title` 和 `--confirm <预览指纹>`。不带新选项的纯 TXT 导入仍走旧路径，不改变既有含义；新解析须先人工检查预览再确认。原文、顺序、选项、标题或来源改变，须重新预览，不能沿用旧指纹。每项目仍只导入一次，不追加、不覆盖。
- **项目清单外壳**：新写入 `.ziyuan/text-projects/<项目>/project.json` 使用 **schema 2**。新应用可读取 schema 1 的旧 TXT 项目，不重新解析原件、不改变章段 ID 或既有提示字节；旧 1.3 无法读取新写入的 schema 2，**必须升级**。这是内部文件格式变化，不是朝廷事件簿迁移；`ziyuan migrate` 的事件检查不代表旧程序能读该项目。清单与 `text` JSON 字段仍不冻结，遇到损坏或更新格式报错而非重置。
- **原文块与译稿**：清单外壳版本不同于块／候选译稿的 `schema_version: 1`。原文段落新增可选 `inlines`，注音携带配对的 `base`／`reading` 与原件字节偏移；空字段不序列化，保留旧块编码。目标段落只写 `id`／`text`，不复制注音或偏移，不自动套用到中文；不保证模型质量。原件字节（包括 BOM）保留，派生正文跳过开头 BOM，不猜编码。
- **资源边界**：新导入原件合计最多 8 MiB、清单最多 32 MiB，完整编码的开销可能使清单更早触限；默认 48 KiB 提示块计入 JSON 包装、转义与注音字段。Web 上传完整 JSON 请求上限 24 MiB（匹配 8 MiB 原文上限与结构转义开销）；Web 页面及内部 API 仍不冻结。
- **事件与范围**：导入本身不新增朝廷事件，不改变 `court.log` v1 或最低读取版本。支持保守的 TXT／Markdown 预览、可选注音与空项目确认导入，不承诺完整青空／站点方言兼容。成稿导出及参考绑定分别见下文，不要把导入的事件边界推广到整版。

## 1.4.0：成稿导出

导出本身不新增朝廷事件、不改变事件簿最低读取版本；不修改原文、译稿、审批状态或译文记忆资格。schema 2 边界仍有效，不能据“只读导出”宣称旧 1.3 可读新项目。

- **新增 CLI**：`text export-originals <项目ID> [--chapter <章ID>]... [--output <new.tar>] [--json]` 与 `text export-finished <项目ID> [--chapter <章ID>]... [--format txt|md] [--layout chapters|book] [--output <new.tar>] [--json]`，后者默认 txt／chapters。无输出参数为只读文件／警告／清单预览，指定输出时重新检查。旧的模型材料导出含义不变；`text` JSON 字段与导出清单仍暂不冻结。
- **资格与一致性**：只导出当前有效 Finalized，重查原文、译稿、已批准上下文、朱批、结构与定稿来源；成稿收集前后重新回放并比较双快照，原件也双读核对。不指定章节选全部，子集依项目顺序；未知／重复 ID 拒绝，所选范围缺块、待审、退回或失效整批拒绝。不保证导出后的快照始终代表当前状态。
- **内容边界**：原件按归档路径去重，字节不变；选单章可能取回包含其他章的整个源文件。成稿 TAR 含 TXT／MD 与 `manifest.json`；MD 模板保留块级代码和分隔线原位置，安全转义译文，不套源注音或图片／链接目的地址。原段含行内代码时因逐段译稿没有位置锚点而拒绝 MD，不悄悄丢代码；TXT 仅正文并警告代码／排版损失。仅批准译文本身的结构化 ruby 与正文一致且可安全表示时支持输出。
- **单一原子发布不是沙箱**：CLI 父目录须已有，拒绝覆盖、`..`、符号链接目录链／目标及工作区 `.ziyuan`、`translations`、`.git`、`.jj` 下的目标；允许控制目录之外的绝对路径。完整 TAR 在同目录临时文件写完并刷盘后以硬链接不覆盖发布，防止可见的半本书；不支持硬链接则失败，不退化为复制／覆盖。正常退出清理临时文件，不承诺强杀无残留、断电持久性或抵御恶意目录并发替换；依赖可信父目录与文件系统。
- **Web**：共用应用层资格与快照，先预览文件及警告、确认后重新检查下载，viewer 可只读使用，不授写权。`GET /api/text/{id}/export` 接受 `kind=original|finished`、`format=txt|markdown`、`layout=chapters|book`、逗号分隔 `chapters`、`preview=true`，非预览为 TAR 附件；Web 不接受服务器目标路径。页面与内部接口仍不冻结，详见[导出指南](novel-translation.md#原件与成稿导出)。

导出不证明文学质量提高。操作见[导出指南](novel-translation.md#原件与成稿导出)，最终工程及发行结果见[版本验收](acceptance/1.4.0.md)。

## 1.4.0：显式选用参考

显式参考已纳入 1.4.0，操作见[选择与确认](memory.md#显式选用参考)，最终状态见[版本验收](acceptance/1.4.0.md)。工程检查不等于文学质量评测。

- **增量事件**：事件簿仍为 v1，新增 `TranslationReferencesBound`（编码 `TRANSREFS`），该事件最低读取版本为 **1.4.0**；旧事件的编码字节不变，不要求重写旧事件簿。含新事件的事件簿不能交给旧版当作可继续处理的朝廷；不认识事件须拒绝打开并提示升级，不能跳过。1.3.0 二进制不能读取这些事件。
- **会典缓存隔离**：本批会典 tag 增加 `-references-v1` 后缀，与原 1.3 缓存分离；读不兼容缓存须回放事件重建，旧 1.3 不能借本批生成的缓存绕过未知事件的失败关闭。`.ziyuan/huidian` 仍只是可丢弃缓存，不是兼容性承诺或来源事实。
- **任务内部状态**：`Task.references` 为带 `serde(default)` 的可选内部字段，旧任务缺字段时为 `None`；不把内部 Rust 结构或 Web／`text` JSON 变成冻结 API。新事件保留提交 ID、请求摘要及精确参考快照；快照含作品原译文并留在 `court.log`，即使缓存被删或来源失效也能查，须按敏感资料保护。
- **CLI 增量**：新增 `text references preview <项目ID> <块ID> --kind translate|revise --selection <选择.json> [--json]` 与 `text references show <任务ID> [--json]`；`text translate`／`text revise` 另可同时给出 `--references <选择.json> --confirm <指纹> --submission <ID>`。旧无参考路径、已有输出含义不变；搜索 JSON 只新增 `hits[].selection`（`identity`／`digests`／`origin`），原字段保留。新参考参数未知、重复、缺失为用法错 2；读文件、选择与指纹失效等运行错为 1。全局既有 `--json` 解析未在本批修改。
- **授权与预算**：默认不选；专用接口仅接受 1–8 条，空选择走旧流程；完整**额外参考提示**最多 8192 UTF-8 字节，包含包装且不截断，不是全部模型对话上限。`ReferencePreview.prompt` 是与常规任务一起发送的精确额外材料。选择请求只含身份／摘要／来源及显式 `authorized_projects`，不是任意正文；空授权只当前项目，跨项目清单须含当前与来源项目，不授予工具路径或写入权限。
- **确认与重试**：确认绑定目标、用途、选择和预览指纹；提交 ID 为 1–128 位 ASCII 字母数字、`-`、`_`。同 ID 同内容的持久重试返回原任务，跨会话、任务已执行或来源后来变化也不重复入队；同 ID 不同内容拒绝。预览不发送、下诏只入队，参考仍非指令或批准凭证。
- **执行失败关闭**：除确认／提交时核验外，在取得 scheduler worker permit **之后**、调用后端之前再读任务与来源／目标资料，失效或无法核验拒绝调用后端。快照查询区分当时内容和当前有效性，失效不隐藏快照。不是与外部编辑器并发修改的原子隔离；发送后来源变化没有新增依赖式准奏／定稿门控或级联撤销。`resume`、审校不自动选取参考。
- **Web**：同一应用契约，但仅当前项目，拒绝非空跨项目授权清单。viewer 可执行专用只读预览 POST、查询与查看快照，不能 issue 或重建缓存；普通令牌确认只入队。内部 `POST /api/text/{project}/blocks/{block}/references/preview|issue` 与 `GET /api/text/references/{task}`、页面和快照字段均不冻结；预览／确认／重试边界同 CLI，不增加模型工具权限。

## 1.4.0：词证与逐段勘校

词证是词义核对的出处和说明。用法及严格 JSON 示例见[词证与逐段勘校](novel-translation.md#词证与逐段勘校)，工程及界面证据见[3B 记录](acceptance/1.4-third-batch-3b.md)，最终状态见[版本验收](acceptance/1.4.0.md)。没有新增付费文学质量评测。

“逐段勘校”六项文案为言行归属、事理正反、数目分寸、前后次第、称谓名分、谐趣留白；直白说明、短例与未变的 JSON 键对照见[指南六事表](novel-translation.md#逐段勘校六事意见处理与问题状态分开记录)。“人工复核”仍是状态名，不随功能标题改名。六事逐项勘校，记录所据与存疑。此为人工核对记录，不代准奏，亦非御览定稿。

- **增量 CLI**：`text evidence add <项目> <块> --file <evidence.json>`、`text verification show <项目> <块>`、`text verification record <项目> <块> --file <checks.json>`，均支持 `--json`，沿用 0／1／2。请求为严格对象、未知字段拒绝，CLI 文件上限 16 MiB；复核须显式给出 `paragraph`、当前 `fingerprint`（材料确认指纹）与 1–6 个不重复类别的 `checks`，意见处理与问题状态分开记录。既有 `text check` 结构语义、已有定稿资格不变；不新增定稿门槛。
- **内部持久化不是缓存**：`.ziyuan/text-projects/<项目>/verification.json` 使用 `JsonFile` 外壳 schema 1、16 MiB 上限，词证与复核合计最多 10000 条，不自动清理历史。记录只追加、不改原记录，共享递增序号；更正须新增。损坏／更新格式报错而不静默重置；应随作品资料保护和备份，不能当记忆缓存随意丢弃。内部格式及 `text` JSON 字段仍不冻结。旧版不认识此文件，也不能提供复核功能，不应据此宣称旧版能保护这些记录。
- **材料变化与同时保存**：记录保留原译文、朱批、摘要快照、来源／审校任务及前次记录 ID；查看分别报告材料是否仍适用、失效原因和前后记录译文。保存要求已有结构有效译稿，缺稿／结构失败拒绝；确认指纹绑定原文、译稿、已批准上下文、朱批、来源／已完成审校及项目记录序号。材料变化或他人追加记录后，请重新 `show`、人工核对并填入新指纹再保存，不静默覆盖意见。锁内重查不保证外部编辑器不会同时改文件（不构成原子隔离）。
- **事件簿**：本批没有新增朝廷事件，不再提高最低读取版本；第三批 A 的 `TRANSREFS` 最低 1.4.0 边界仍有效，不因本批离线记录而取消。
- **权限与发送给模型的边界**：只保存来源文字，不自动抓取链接、发送词证／清单给模型或提交模型任务。人工选择进入现有上下文草稿后仍须显式 `text context approve`；不自动修改批准快照，新版本沿用既有失效规则。词表 `scope` 为自由文本，只作字面命中及人工适用性提示，没有新增禁译清单或自动语义判决。
- **Web 内部接口**：`GET /api/text/{project}/blocks/{block}/verification` 查看，`POST` 同路径保存 `VerificationInput`，`POST /api/text/{project}/blocks/{block}/evidence` 保存 `EvidenceInput`，请求对象与 CLI 文件相同。viewer（只读角色）只能查看，写入拒绝；页面、内部 API 与 Rust API 不冻结，不把 CLI 文件大小上限当作 Web 请求大小保证。表单不从模型意见自动生成已检查状态，错误／自动刷新／段落切换保留本次页面会话的输入，过期须主动重新核对；未保存输入不跨浏览器整页重载或关闭保留，已保存历史不受影响。
- **结论分离与人工批次**：结构通过、关联意见已处理、人工复核、有效御览定稿是独立事实。复核不是专家终审或语义正确保证，旧快照与零未解决数不代表当前复核；有效定稿仍以 `text status` 为准。本块核对后再显式启动下一块，有争议可停下，不自动推进无人值守批量翻译。

## 1.4.0：逐阶段用量账本与请求材料精简

字段口径与命令示例见[用量指南](novel-translation.md#逐阶段用量账本与请求材料精简)，本地对照见[3C 记录](acceptance/1.4-third-batch-3c.md)，最终状态见[版本验收](acceptance/1.4.0.md)。未新增付费调用，不宣称实际小说复验、文学质量或节费收益。

- **增量 CLI**：`ziyuan text usage <项目ID> [--json]` 只读汇总四阶段所有关联任务（含失败、撤销、旧稿、重试），需要现有项目及朝廷，不自动初始化或调用模型。沿用退出码 0／1／2；命令参数按既有约定，`text` JSON 字段与 Rust 内部 API 仍不冻结。首批不新增 Web 表单或内部用量接口。
- **只读与兼容**：基于原始事件簿归账，不新增事件类型、事件格式、必填字段或持久化账本文件，也不再提高最低读取版本。3A 的新事件最低 1.4.0 边界仍有效；不改变已有定稿、预算、停止规则或受管写入协议。
- **记录不是完整计量**：执行 `ModelUsage` 按当时最近的 `TaskAssigned` 模型，治理开销按原始事件／发言的模型归属；`recorded_usage` 是已报告小计，`null` 是未知不是零，即使有记录或对账一致也不证明覆盖全部调用。`budget=null` 表示未设本件限额，不等于免费或取消朝廷、官员限额。缺模型／费率用量单列、各币种分别估价；价目为本次读取而非历史锁价，内置 DeepSeek 2026-10 未实时核价，缓存折扣和实际账单未知，订阅不视作 token 账单。用量记录、指派尝试、工具调用数都不是 HTTP 请求数，历史完整 HTTP 数及精确耗时未知。
- **发送的材料副本不改历史**：在旧 `abridge`（历史节略）之后，仅把本次运行中较早的、参数及完整返回字节均相同的成功 `read_file`（读取文件）输出替换成更短提示，保留最新完整副本及工具调用／输出配对；不同参数、变化重读、错误和其他工具保持原样，不把替换写回原始历史。不改变既有节略策略，本地固定 HTTP 场景的字节测量不外推真实 token、费率或小说收益。
- **人工控制不变**：不减少词义核对、朱批、审校、手工分批，不增加定稿门槛或自动下一块；账本与请求体字节证据不能代替人工复核、文学质量或人工用时记录。

## 人工译稿流程

人工译稿的命令行、网页和终端都已接上。新增事件 `HumanTranslationApproved`（编码 `HUMANAPPROVED`），最低读取版本为预留的 `1.5.0-dev.2`（`RELEASES` 序号 25），会典标签随之为 `human-approvals-v1`。含该事件的事件簿由当前版本读取；1.4.1 等旧二进制会拒绝并提示升级，`ziyuan migrate` 会指出首个要求新读本的事件。

应用层来源解析与状态页已能识别人工准奏；人工定稿事件已入簿并回放到签押，应用层持锁定稿 API 也已接通；Markdown 已能无损写出 ruby／粗体／斜体；着重点与同范围叠加仍拒绝。人工定稿可显示只读状态并进入本地记忆（来源标为人工，索引格式升第二版）；1.4.1 旧二进制对新事件与第二版恢复记录实测拒绝并提示升级。CLI 六个命令（`text human show`／`save`／`submit`／`approve`／`finalize`／`apply`）已开：`approve` 即准奏并落盘，自带第二版恢复记录，`apply` 只作只读核对。网页除显示 `human_approved`／`human_finalized`／`human_stale` 三种人工状态外，已开人工入口：`/api/text/{项目}/blocks/{块}/human`（查看）与 `…/human/draft｜submit｜approve｜finalize`（写），以及 `/api/text/{项目}/human/progress`；接口形状与静态模块 `/assets/editor-core.mjs`、`/assets/human-editor.mjs` 属内部 Web 接口，按页面与 `/api/*` 不冻结处理。观政只读（四个写接口 403）是已冻结的安全约束。两份模块即界面与 `node --test` 共用的源码，改动须同时跑 Node 单测。终端「人工译稿」可查看、保存、送审、准奏和定稿，确认方式与命令行相同。在终端改字会去掉该段注音、着重、粗体和斜体，标记仍在网页里改。准奏确认只是提醒不要让旧版同时写入，软件不检查进程是否已停。

同批固定了译稿第二版（`zh-json/2`）的只读表示：含注音／着重等标记的译稿不再按纯文本读取，纯文本第一版字节不变；带标记稿已可按 `--format md` 无损导出，着重点与同范围叠加仍整批拒绝。

恢复记录也新增了第二版的只读解码：显式区分模型／人工来源，校验准奏事件与唯一目标；第一版仍是默认写入格式。`text recovery status` 可只读显示第二版来源与目标；`finish` 在批次已在固定位置且目标已新时收尾，目标已写、批次未追加时按记录补记固定批次（补记前在锁内复核来源与材料），其他现场（半批／分歧／目标不明）仍拒绝；动盘前先核代次，只接受记录前代次加一或已是后代次且记录为终态；`abandon` 支持目标全旧、批次未追加及已放弃记录的清理；已完成记录可凭固定批次清理。半批与目标外部改动仍拒绝；第二版 model 记录共用同一现场与收尾路径。调试构建在准奏的发布后／写稿后／追加后以及收尾的补事件前后、推进世代后都有真实中断点，发布构建无钩子；`Prepared` 需 `--confirm-prepared` 才能继续或放弃，该参数用在其他记录上是用法错误（退出码 2）；正文写入中的中断仍未覆盖。

## 1.13.x：版本快照、格式回填与本地协作工具

1.13.0 已发布；1.13.1 补 Web 新建项目入口并收紧界面文案，不改下列文件格式、事件与冻结边界。新增 CLI 子命令按“只增不改”纳入命令面；快照、原件副本、翻译记忆、评论与 SRT 侧车仍是内部文件，格式可调整，Web 接口与页面字段不冻结。

- **不新增朝廷事件，不提高最低读取版本**：版本快照、清理、格式回填、本地记忆、评论与 SRT 都不写 `court.log`，不改变已准奏、已定稿或恢复记录的含义。快照不是批准凭据，也不能代替 `zh.json`。
- **快照位置与格式**：`.ziyuan/text-projects/<项目>/versions/<块>/` 下的 JSON，含 `format`、`state`（`draft`／`approved`／`finalized`／`manual`）、逐段译文与标记。旧版不认识此目录，删掉不影响译稿、上下文与事件簿；本版把快照当辅助材料，损坏的单份快照在列表里跳过，不阻止其余快照或译稿可读。同状态同内容不重复写；自动快照写入失败不回滚已完成的保存、准奏或定稿。
- **清理会永久删除**：自动清理只保留每种自动状态最新 3 份；`version prune` 与 Web 清理默认只预览，加 `--yes`／再次确认才删除，手工快照默认保留。删除不进入回收站、不写事件；未知文件、符号链接与快照目录外路径不动。被删快照无法从事件簿重建正文，需要时先用 `compare` 或手工保存。
- **原件与回填**：`import-docx`／`import-epub` 在导入成功后把原件字节复制到 `.ziyuan/text-projects/<项目>/source-docs/`；原件不改，删除该副本只影响回填，不影响项目正文。`export-docx`／`export-epub` 先按 `export-finished` 同一套资格检查全部块有效定稿，再按原段落顺序写回；段落数、段号或空译不符、输出已存在、父目录不存在时整批拒绝。粗体、斜体、表格、图片与 EPUB spine 顺序保留，但按文字节点长度比例分配译文只是近似，不保证复杂版式、脚注、浮动对象或出版排版；DOCX 嵌套段落与 EPUB `script`／`style` 文字明确不处理。
- **术语表字段**：CSV／TBX 新增类别、范围、可用起点、读音、证据、关联术语、声线及称谓规则；旧八列 CSV 仍可读，任一行无法解析即整批拒绝，不静默丢字段。导入只合并本地资料草稿，仍需既有 `text context prepare` 与 `text context approve`，不因此获得外发或批准资格。
- **本地记忆与评论**：`tm.json`、`comments.json` 只服务当前项目；命中不自动替换译文，评论不改译稿、不批准、不外发。删除这些文件只丢本地记忆或评论，不影响原文、译稿与事件簿。
- **SRT**：导入写入项目正文并在 `srt.json` 保存时间轴；导出要求现行译稿段数与字幕数一致，不解析样式或时间码编辑。导出文件不覆盖已有路径。
- **Web**：`GET /api/text/{project}/blocks/{block}/versions`、`POST` 同路径、`GET …/versions/{id}?against=current|draft`、`POST …/versions/prune` 均为页面接口；观政可列表与对比，不能保存或清理（写接口 403）。页面与字段不冻结。

## 1.14.0：连续翻译与本地交付

1.14.1 不新增朝廷事件，不提高最低读取版本，也不改冻结命令的参数含义。网页「章节导出」补上本版已实现的 HTML 成稿选项；`text help` 补上已有的 `search`、`draft-replace` 与 `tmx`。这些是入口和说明对齐，不是新的导出规则。

- **本地整理不授予审批资格**：待查处置、记忆采纳、TMX 合并、草稿替换与通读都不等于准奏或定稿。预检复用成稿导出规则，实际导出再次检查。
- **备份与恢复**：备份覆盖全部译书项目和共用审批历史，排除凭据配置、缓存与锁。恢复校验路径、清单、哈希和项目结构，只写入不存在的新目录，不覆盖现有工作区；共用历史可能包含代码任务正文，分享前须核对。
- **原文更新**：1.14.0 的 UTF-8 TXT 只支持追加，或保持段数和分块归属的单章修订。材料指纹过时、结构化证据冲突或受影响任务未完成时拒绝；旧原件与旧译保留，受影响稿件须重新核对。1.15.0 起同一入口还接受 Markdown、DOCX 与 EPUB，约束见下文。
- **新增辅助文件**：原文历史、跨章待查、TMX 及检索结果不替代原译文、批准材料和事件簿。辅助文件仍是内部格式；旧版是否能打开原有项目不代表能安全处理新版本更新后的材料，更新前应备份并停止旧程序。
- **格式边界**：HTML 成稿保留译文注音、着重、粗斜体与同范围叠加样式；DOCX／EPUB／SRT 无法保留译文标记时拒绝导出。TMX 只交换纯文本记忆，不保证复杂排版或行内标记往返。具体限制见[翰林院译书指南](novel-translation.md#四勘校检索版本与交付)。

## 1.15.0：多格式原文更新、终端人工译稿、须授权的远程嵌入

1.15.0 不新增朝廷事件，不提高最低读取版本，也不改已有命令的含义。

- **原文更新**：`text source-update` 与网页「追加与修订原文」接受 UTF-8 TXT、Markdown、DOCX、EPUB。TXT 和 Markdown 不超过 8 MiB；DOCX 和 EPUB 不超过 16 MiB，抽出来的正文超过 8 MiB 也会拒绝。压缩包里最多 4096 个文件，每个解开后不超过 32 MiB。修订时段落数和所属的块必须不变，拆段、合段或重排会拒绝。按 TXT 或 Markdown 导入的项目，不能再用 DOCX 或 EPUB 更新。命令行 `text import` 的纯 TXT 没有归档原件，修订时不会新建。已经有 DOCX 原件的，单章修订只接受 DOCX；已经有 EPUB 原件的，只接受 EPUB。覆盖前按内容摘要把旧原件放进原文历史。追加新章，或者项目不止一章时，已有原件保留，这次只改正文。旧译和批准不会被改掉。
- **终端人工译稿**：可查看、改段、保存草稿、送审、准奏、核对和定稿。送审、准奏、定稿都要再按 `y`。保存不改正式译稿。改字会去掉该段注音、着重、粗体和斜体。
- **译文记忆**：默认仍不启用、不联网。`local` 仍是 `char-hash-v1`。`deterministic` 是另一套只在本机计算的固定算法，结果可以重复，同样不理解意思。`remote` 要先 `text memory authorize`，确认地址、模型、修订、维度和项目。建库时发送已授权项目里已定稿段落的原文，每次查询只发送这一次的查询文字。没授权、地址或模型变了、项目不在名单里，都会拒绝，并且不联网。不读取 `ZIYUAN_LLM_*`。查到的结果只供参考，不写入本地记忆，不自动插入，也不自动批准。索引从这一版起保存向量，旧索引要重新 `text memory build`。换了算法或维度之后也要重建。

## 1.16.0：代码任务工具

不新增朝廷事件，不提高旧事件簿的最低读取版本，也不改已有命令、参数和事件字段的含义。`read_file` 与 `search_code` 只增加可选参数；不带这些参数时，读取和搜索的结果与以前相同。行窗口返回的正文同样不超过 64 KiB。`replace_text` 随已有的 `write_file` 授予，不是新的玉玺代码；「恰好一次」按不重叠的字面次数计，路径先于空文本或新旧相同的判断。`run_tests` 仍只跑皇帝设定的命令，成败仍只看退出码；认得出 `cargo test` 失败时多附一段摘录，其他命令的输出末尾不变。终端下诏可以填写范围和工具，默认仍是只读玉玺，校验与命令行相同。

## 1.17.0 – 1.21.0 及后续增量

- **1.17.0 – 1.20.0（零新增事件）**：均不新增朝廷事件类型、不提高旧事件簿读取门槛、不改既有冻结命令含义。
  - `1.17.0`：都察院逐段审 diff 与内置只读「条陈」模板（`edict --plan` / `edict --from-plan`），仍不自动驳回或落盘。
  - `1.18.0`：`file_outline` 随 `read_file` 授予、`find_symbols` 随 `search_code` 授予，不新增玉玺代码；`run_tests` 失败摘录扩展至 `pytest`、`node --test`、`go test`、`jest`/`vitest`，测试成败仍只看退出码。
  - `1.19.0`：`ziyuan-sandbox-windows` 完成 W1b–W1d 原生隔离探针与 W2 安全库接口，仍保持 `publish = false` 且不接入生产 `ziyuan-runtime`；Windows 受保护执行继续失败关闭。
  - `1.20.0`：新增 `ziyuan split --parallel-writes`、Web `parallel_writes` 与环境变量 `ZIYUAN_JJ_WORKSPACE`（`auto|always|off`，默认 `auto`）；非 `jj` 仓库下请求写并行分办失败关闭；落盘继续逐段准奏与原文核验。
- **1.21.0（运行中调整 DAG）**：事件簿仍为格式 v1，新增 `DagSubtaskAdded`（编码 `DAGADD`）与 `DagDependenciesUpdated`（编码 `DAGDEPS`），最低读取版本登记为序号 55（`1.21.0`）；未使用运行中调整的旧事件簿不抬高读取门槛。CLI 新增 `ziyuan dag add` 与 `ziyuan dag deps`；仅允许在父诏令未结束前追加子诏令（仍守单层 2–8 件上限）或修改 `Pending` 子诏令前置依赖，已开始／已结束节点不可改写。
- **1.22.0（导入文件日文 JIS 编码支持）**：TXT／Markdown 预览与导入、原文更新、SRT 字幕、CSV／TBX 术语表及 TMX 导入在 UTF-8 之外新增日文 JIS（`Shift_JIS`／`ISO-2022-JP`／`EUC-JP`）严格解码（绝不作有损替换）；带 UTF-8 BOM 或有效 UTF-8 输入保持原样字节零拷贝归档，非 UTF-8 JIS 输入在导入边界转换为规范 UTF-8 归档（解码后同样受 8 MiB 上限约束），不改变 `project.json` schema 2 与朝廷事件簿格式。
- **1.59.0（TUI 整书审校报告导出对齐与全套早期 Web 文档附图刷新，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。TUI「4 人工译稿」新增 `E` 键弹窗复用既有 `Translations::{project_review_report, render_review_report_markdown, render_review_report_csv}` 契约，导出前强制校验路径位于工作区内非控制目录（拒绝绝对路径、`..`、`.ziyuan`/`.git`/`.jj`/`translations`/`.env*`、符号链接／重解析点与已有文件覆盖，以 `create_new(true)` 原子新建）；10 张 Web 指南附图刷新不涉及代码或接口变更。
- **1.58.1（全仓生产与测试模块收尾整理，零新增事件）**：纯内部工程模块化重构，不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改变任何对外公共 API、冻结 CLI／Web／TUI 契约或 `unsafe_code = "forbid"` 约定。将 `ziyuan-tui` 的 `input/modals.rs`、`human.rs` 拆分为职责清晰的子模块，将 Web `text-controller.mjs` 抽离内部静态模块 `/assets/text-actions.mjs`（观政只读 403 边界不变），并将最后 6 份 1,500+ 行测试文件拆为按主题划分的同目标子模块（保留 `human_drafts` 的 `--exact draft_process_worker` 路径与 `startup` 的 `#![cfg(windows)]`）。
- **1.58.0（翰林院整书审校报告导出、TUI 版本对比／跨章待查对齐与 Web 译稿交互增强，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。CLI 新增只读子命令 `ziyuan text review-report <项目ID> [--format md|csv] [--bom] [--output <文件>] [--json]`（`--output` 走常规非控制目录写校验），Web 新增只读接口 `GET /api/text/{project}/review-report?format=md|csv[&bom=1]`（观政令牌 200 可读且零落盘，未知格式返回 400，CSV 对前导 `=`/`+`/`-`/`@`/`\t`/`\r` 细胞中和防表格公式注入）；TUI `v`/`i` 弹窗复用既有 `version` 与 `issue` 应用层契约；Web 章节大纲快筛、译/原字数比例软提示与未保存切换确认均为纯前端展示与防误操作增强，不改变保存或定稿规则。
- **1.57.0（工部闭环稳健性与离线多轮回归评测，零新增事件）**：不新增朝廷事件类型、工具名与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。`run_tests` 失败摘录附带的建议过滤词逐项经 `build_filtered_test_command` 同源白名单校验（不支持 `filter` 的命令或非法名称绝不输出）；`compact_turns` 工作现场账本与 `write_file` 大文件覆写提示均为内部对话上下文与提示优化，测试成败与准奏落盘语义不变；`examples/agent_eval.rs` 为离线回归评测示例。
- **1.56.0（主文档总账校准、TUI `?` 全快捷键速查弹窗与 Web 前端模块收尾，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。TUI 新增纯只读 `?` 快捷键速查弹窗（不改写事件簿或草稿）；Web 新增内部鉴权静态子模块 `/assets/text-modules.mjs` 与 `/assets/materials-editor-fields.mjs`（纯 DOM 无构建步骤，对外接口与观政只读边界不变）；同步校准 `README.md`、`docs/guide.md` 与 `docs/novel-translation.md` 与当前实机实现一致。
- **1.55.0（全工作区剩余超千行后端业务文件与六大巨型单测模块无损拆分，零新增事件）**：纯内部工程模块化重构，不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改变任何对外公共 API、冻结 CLI／Web／TUI 契约、权限边界或 `unsafe_code = "forbid"` 约定。全工作区 12 个 crate 剩余 7 个超千行生产 `.rs` 文件全部拆至 620 行以内（全仓无超千行生产源码文件），并将 6 个 2,200–4,006 行单测大文件按主题拆分为高内聚子模块。
- **1.54.0（工部定向复测、符号直读、只读去重防空转与多厂商缓存对齐，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。`run_tests` 新增可选只读 `filter`（省略时与既有行为逐字节一致；禁止 `-` 开头、`..`、空白与任何 shell 元字符，且仅允许单条受支持的测试运行器命令，其余命令 fail-closed）；`read_symbol` 随 `Capability::ReadFile` 授予（只读、遵守玉玺范围与禁区、暂存优先）；`agent_loop` 同纪元只读缓存命中仅对 `is_read_only()` 工具生效且在任何非只读调用或前文节略后自动失效；`ZIYUAN_LLM_PROMPT_CACHE` 扩展接受 `openai`（`auto` 仅对 `api.openai.com` 附加非机密哈希 `prompt_cache_key`，第三方兼容端点请求体不变），`USAGE` v1 编码格式不变。
- **1.53.0（翰林院词级版本 Diff、跨块专名与空格 QA、TUI 批量推演对齐与 Web 前端瘦身，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。确定性 QA 新增 `cjk_spacing_anomaly` 与跨块只读提示 `unregistered_term_variant`（均纳入 `KNOWN_QA_CODES` 与 `qa-ignore` 白名单，不新增定稿门控、绝不自动改稿）；TUI「4 人工译稿」新增 `b` 键受控批量推演预览与指纹确认入队（与 CLI／Web 共享 `preview_translation_batch` / `issue_translation_batch`，仅入队常规译书诏令）；Web 版本对比词级 Diff 与 `/assets/{court-shell,text-controller,neo-submodes,materials-assoc}.mjs` 拆分均为内部前端重构与展示增强，保持经典 `<script>` 登录韧性与观政只读边界不变。
- **1.52.0（翰林院受控批量推演、中文标点 QA 规则、TUI 译稿对齐与后端七大模块拆分，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。CLI 新增 `ziyuan text batch-preview` 与 `ziyuan text batch-issue --confirm <指纹>`，Web 新增 `POST /api/text/{project}/batch/preview`（列入 `VIEWER_POSTS`，观政只读可读且零落盘）与 `POST /api/text/{project}/batch/issue`（观政返回 403，确认指纹须与最新预览一致，仅调用既有 `issue_translation` / `issue_review` 入队，不自动调用模型或落盘）；确定性 QA 新增 `ellipsis_dash_style` 与 `quote_nesting`（同样受 `qa-ignore` 白名单控制，不新增定稿门控）；TUI「4 人工译稿」新增只读 `g` 术语速查与 `Q` 整书 QA 跳转；`ziyuan-storage`、`ziyuan-sandbox-windows`、`ziyuan-app`、`ziyuan-cli` 与 `ziyuan-runtime` 的七个大单文件拆分均为纯内部工程重构。
- **1.51.0（Web「奉天门」深度模块化瘦身与实机宋韵五境巡检修缮，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结 CLI／API 契约。仅将原内嵌于 `index.html` 的主题 CSS 抽离为公开路由 `GET /theme.css`（`text/css; charset=utf-8`）并将前端渲染与交互按职责拆入鉴权 `/assets/*.mjs` 纯 DOM 模块（无构建步骤、保留经典入口脚本以防模块异常阻断登录）。
- **1.50.0（工部混合代码检索、批量只读、逐行归属、四语种符号大纲与优先级上下文裁剪，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。`rank_code` 随 `Capability::SearchCode` 授予（纯离线零外网、默认尊重根 `.gitignore` 并严格遵循玉玺范围、禁区与暂存覆盖，不改变 `search_code` 作为首个搜索工具的 R0 行为）；`read_files` 与 `vcs_blame` 随 `Capability::ReadFile` 授予（均严格只读，`read_files` 先整批预检玉玺与禁区、`vcs_blame` 限单文件与 200 行并校验 `rev`）；SQL／YAML／Shell／CSS 符号大纲全部复用既有类别，`.ziyuan/index/symbols-v1.json` 格式不变；`agent_loop::abridge` 优先级裁剪仅优化对话上下文压缩顺序。
- **1.49.0 – 1.49.1（工部编程 Agent 升级、TUI 三端对齐、剩余超大文件拆分与 Windows 号舍清理稳健性修复，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。`staged_diff` 新增可选布尔参数 `stat_only`（省略或 `false` 时输出与此前逐字节一致）；`search_code` 新增可选参数 `exclude_glob`（省略时输出与分页行为不变）；`file_outline`／`find_symbols`／`find_references`／`symbol_impact` 扩展支持 `.java`、`.cs`、`.toml`，仍复用 `.ziyuan/index/symbols-v1.json` 缓存格式；`run_tests` 诊断摘录扩展支持 `cargo nextest`、`biome` 与 `golangci-lint`（测试成败仍只看退出码）；`revise` 与 `resume_failed` 仅依据事件簿 `ToolInvoked` 成败附加隔离围栏验功提醒，绝不回显原始命令参数或密文；TUI 新增全局只读 `M` 脉案自检弹窗与 `B` 译书四阶段度支／QA 忽略汇总；Web `/assets/court-edicts.mjs` 以及 `ziyuan-tui`／`ziyuan-cli`／`ziyuan-app`／`ziyuan-runtime` 子模块拆分为纯内部工程重构；`1.49.1` 仅在 `ziyuan-sandbox-windows` 清理 AppContainer 配置与号舍临时目录时对瞬态 Windows 共享／访问／目录非空错误补充有界退避重试，对外接口与隔离边界不变。
- **1.48.0（跨卷结构化资料包交换、原文专名点标速查、通读就地记待查与前端模块抽离，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令含义。CLI 新增 `ziyuan text termbase export-bundle <项目ID> <文件.json>` 与 `import-bundle <项目ID> <文件.json> [--confirm <指纹>]`；Web 新增 `GET /api/text/{project}/materials/bundle`、`POST /api/text/{project}/materials/bundle/preview`（均允许观政只读访问且零落盘）与 `POST /api/text/{project}/materials/bundle/import`（观政返回 403，确认指纹须与目标草稿匹配，仅合并写入本地资料草稿 `material-draft.json`，绝不自动批准上下文或改写译稿）。手工译稿左栏原文专名点标（`/assets/glossary-inline.mjs`）仅作前端只读速查与人工点击插词，观政模式不提供插词写按钮；`/assets/subscriptions-panel.mjs`、`/assets/notes-panel.mjs` 与 `/assets/text-import-export.mjs` 均为 Web 前端模块化拆分，对外接口与安全边界不变。
- **1.47.0 – 1.47.1（工部编程 Agent 暂存自审／回退、CRLF 精确替换、带行号读取与模块拆分，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令含义。`staged_diff`（只读预览内存暂存统一 diff，不影响都察院先前测试验功有效性）与 `revert_staged`（撤销单文件或全部暂存改动回到磁盘原状，若发生于 `run_tests` 之后则使先前测试验功失效须重验）随既有 `Capability::WriteFile` 授予，严格遵循玉玺范围与禁区且绝不直接触盘；`read_file` 新增可选布尔参数 `line_numbers`（省略或 `false` 时返回字节与此前完全一致）；`replace_text` 在字面 `\n` 匹配 0 处且文件含 `\r\n` 时按 `\r\n` 精确唯一匹配并保持 `\r\n` 行尾，多处匹配仍照常拒绝，不做模糊替换；`ziyuan-runtime` 的 `agent_loop`、`temp_cleanup`、`symbols`、`staged` 与 Web `/assets/court-overlays.mjs` 均为内部模块化拆分，公共契约保持不变。
- **1.46.0（译文记忆增量建库复用、翰林院四阶段度支账本、候选术语交互审定与前后端模块拆分，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改变任何既有冻结 CLI 命令语义。`ziyuan text memory build [--json]` 在原有输出字段基础上仅增量追加 `reused` 与 `embedded` 计数，生成的 `.ziyuan/memory/index.json` 格式版本不变且在确定性提供方下与全量新建逐字节一致（未配置或未授权远程提供方在全量命中缓存时仍照常拒绝且不联网）；Web 新增只读 `GET /api/text/{project}/usage` 与 `GET /api/text/{project}/blocks/{block}/term-proposals`（观政均返回 200 且零落盘，候选词收入草稿仍经既有写接口 `POST .../materials/quick-add` 对观政返回 403）。
- **1.45.1（六殿居中、译稿框对齐、俄／西／意语与青空文库注音边界，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令与 API 契约。原文语种新增俄语 `ru`、西班牙语 `es`、意大利语 `it`（俄语仅 UTF-8，西／意语旧编码为 Windows-1252）；青空文库注音解析补入 `ヶ / ヵ / 〆 / 〇`、按深度跳过嵌套 `［＃…］`，并避免普通竖线跨句或带前导空白误吞后方注音，既有 v1 清单的警告区间保持可读。六殿水平居中与双语译稿框对齐只改 Web 版式。
- **1.45.0（奉天门宋韵五境 UI、玄夜秉烛夜间模式、「垂拱枢机」总揽台与人工译稿一键准奏／定稿，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不新增后端写语义、不改既有冻结命令与 API 契约。Web 新增宋韵第四、五套配色「宣和缃帙」（`data-theme="xiangzhi"`）与夜间模式「玄夜秉烛」（`data-theme="ye"`，`color-scheme: dark`）、「宋刻乌丝栏」与疏密版式本地偏好，以及鉴权静态模块 `/assets/neo-panel.mjs`（「垂拱枢机 · 御前听政台」全局模式开关与四司总揽）；`human-editor.mjs` 新增「一键保存并准奏」「一键保存并定稿」（`Ctrl+Enter` / `Cmd+Enter`）仅在前端顺次复用既有 `/human/{draft,submit,approve,finalize}` 接口，仍强制全段非空与服务端校验、遇错即停，观政令牌只读 403 边界不变。
- **1.44.0（`ziyuan doctor` 环境自检、QA 误报白名单／连续巡检、译稿一键收术语与 `ziyuan-llm` 拆分，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改既有冻结命令含义。新增纯只读命令 `ziyuan doctor [--json]` 与 Web 只读接口 `GET /api/doctor`（观政可读，绝不创建 `.ziyuan/`，绝不回显任何 API Key 或令牌值）；新增 `ziyuan text qa-ignore <项目ID> [<块ID> <段号|-> <问题码> [--note <说明>] [--remove]] [--json]` 及 Web `GET/POST /api/text/{project}/qa-ignores`、`POST /api/text/{project}/materials/quick-add`（观政对所有新写接口一律 403）。误报白名单存于 `.ziyuan/text-projects/<项目>/qa-ignores.json`（内部辅助文件，不冻结，不写入事件簿、不改变定稿门控）；一键收术语／收人物仅写入本地资料草稿，绝不自动批准上下文或改写译稿。`ziyuan-llm/src/lib.rs` 按职责拆分为 `lib.rs`、`openai.rs` 与 `tests.rs`（外部 Rust API 与运行时行为不变）。
- **1.43.0（整书 QA 引擎 O(N) 化、`tools.rs` 模块化拆分、Web 质检模块抽出与 TUI 交互补齐，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛，不改变任何公共 API、CLI 输出字段或确定性 QA 检查口径。`Translations::qa` 与 `Translations::project_qa_report` 复用单次加载的 `Project`、已批准上下文与已解析译稿，避免整书扫描重复读取磁盘；`ziyuan-runtime/src/tools.rs` 拆分为 `read`、`code_nav`、`edit`、`exec` 与 `tests` 子模块（全 workspace 维持 `unsafe_code = "forbid"`）；Web 整书质检面板逻辑抽出为独立内置模块 `/assets/project-qa.mjs` 并补齐 Node 单测；TUI 诏令页新增纯视图态 `/` 关键词筛选（`Esc` 清除）且 `B` 译书概览新增只读确定性 QA 汇总。
- **1.42.0（翰林院整书级批量 QA 仪表盘与段旁实时译文记忆推荐，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛。新增纯只读命令 `ziyuan text qa-report <项目ID> [--json]` 与 Web 只读接口 `GET /api/text/{project}/qa-report`、`GET /api/text/{project}/blocks/{block}/tm-suggest?paragraph=<段号>&limit=<1..=10>`（两者均允许观政令牌只读访问且零落盘；`tm-suggest` 严格拒绝额外查询参数以防跨项目扩权，未建向量记忆时平滑降级为仅返回本地 `tm.json` 推荐）；Web 手工编辑器段旁推荐区严格只读，绝不自动覆盖译稿或触发保存。
- **1.41.0（符号影响面聚合、Go／Python／JS 静态诊断与中断诏令一键续办，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛。`symbol_impact` 随 `Capability::SearchCode` 授予（只读、遵循玉玺范围与禁区、复写暂存覆盖与增量符号索引缓存）；`run_tests` 结构化诊断摘录扩展至 `go build`/`go vet`、`ruff`/`flake8` 与 `eslint`（测试成败仍只看退出码）；`ziyuan edict --resume-failed <ID>`、Web `POST /api/tasks/{id}/resume-failed`（观政只读 403）与 TUI `C` 仅对失败或已撤销的非译书诏令沿用原部门与玉玺下发常规 `EdictIssued`（绝不扩权，中断现场围栏仅附工具名与成败、绝不带参数或密文）。
- **1.40.0（异构多模型原生接入与按部／按官职路由，零新增事件）**：不新增朝廷事件类型与玉玺代码，不提高旧事件簿读取门槛。新增 `.ziyuan/models.json` 异构多模型路由表（严格禁止明文密钥字段，仅存 `api_key_env` 环境变量名；256 KiB／64 项上限，拒绝符号链接），新增 `ziyuan model list [--json]`、`ziyuan model --dept <部门> <模型|配置名|default>` 与 Web `POST /api/offices/model` 的 `{ department, model }` 批量分派（观政只读 403，前端只展示非机密配置摘要）；户部度支汇总与导出在混用不同币种模型（如 USD 与元）时按币种分别累计，绝不跨币种相加。原生 Anthropic Messages API 与原生 Google Gemini API 适配仅经本地模拟服务验证，列为下方实验性功能。
- **1.38.0（Windows 原生号舍 W3 门吏代理与快照内 `haoshe.write`，零新增事件）**：不新增朝廷事件与玉玺代码，不提高旧事件簿读取门槛。Windows 上 `ZIYUAN_SANDBOX_ALLOW` 与 MCP `haoshe.network: [...]` 经宿主机保护 SDDL 命名管道（`\\.\pipe\ziyuan-door-…`）＋同 SID 0 能力 AppContainer 桥接按域名白名单出站，容器保持零网络 capability、零 loopback 豁免与零宿主防火墙／注册表／ACL 改动；MCP `haoshe.write` 仅映射到任务私有只读快照内对应子目录（拒绝绝对路径、越界路径、控制目录与重解析点），宿主项目目录零写入。开放联网（`Network::Open`／MCP `haoshe: true`）、外部 `CARGO_TARGET_DIR` 与越界 `haoshe.write` 继续返回 `SandboxUnavailable` 失败关闭。
- **1.37.0（只读续问闭环、增量符号索引缓存与度支导出，零新增事件）**：不新增朝廷事件与玉玺代码，不提高旧事件簿读取门槛。`ziyuan edict --follow-up <ID>`、Web `POST /api/tasks/{id}/follow-up`（观政只读 403）与 TUI `Q` 仅基于已结诏令派生常规只读 `EdictIssued`（代码级剥离写／测／MCP 工具），前件实录包裹于隔离围栏内；`ziyuan budget --export <文件> [--format csv|json] [--bom]` 与 Web `GET /api/duzhi/export` 仅新增只读导出；`.ziyuan/index/symbols-v1.json` 为可丢弃重建的增量符号索引缓存，不在冻结范围内。
- **1.36.0（多语种确定性 QA、双语成稿导出、候选术语提案与追更扩展，零新增事件）**：不新增朝廷事件与玉玺代码。确定性检查新增 `source_script_leak` 与 `punctuation_mismatch`（沿用既有定稿规则）；`text export-finished --bilingual`（HTML／Markdown）不改变单语导出字节且拒绝 `--format txt --bilingual`；`termbase export --bom` 与 `termbase propose`（仅写入 `proposals/term-candidates.json`，不触碰上下文与译稿）沿用既有安全边界；`follow add` 新增 Kakuyomu 与 `feed:https://…`（仅取元数据、丢弃正文、拒绝私网 SSRF）。
- **1.35.0（实时工具进度、Windows 显式只读工具链快照与多语种／旧编码扩展，零新增事件）**：不新增朝廷事件与玉玺代码。工具执行起止进度为瞬时通知，不写入 `court.log`；`ZIYUAN_SANDBOX_TOOLCHAIN` 在 Windows 号舍中仅将校验通过的工具链有界复制到任务私有只读快照并前置到容器 `PATH`，绝不修改宿主目录 ACL；翰林院译书新增韩语（`ko`）、法语（`fr`）、德语（`de`）及 `EUC-KR`/`CP949`、`Windows-1252`/`ISO-8859-1` 严格解码（零有损替换，跨项目隔离仍要求同语种）。
- **1.34.0（Windows W3 断网 stdio 外藩、Prompt Caching 与 TUI 安全回滚）**：不新增朝廷事件类型与玉玺代码。事件簿 `USAGE` 行保持格式 v1：零缓存时沿用原 5/6 列编码（不提高旧事件簿读取门槛），仅含非零 `cache_read` 或 `cache_write` 的 `USAGE` 行在行尾追加两列并登记 `readable_since` 为 `1.34.0`（序号 70）；环境变量 `ZIYUAN_LLM_PROMPT_CACHE`（默认 `auto`，支持 `anthropic`/`on`/`off`）在非 Claude／Anthropic 目标下不改请求体；Windows 断网只读快照模式接通长连接 stdio 外藩，TUI `Z` 复用既有逐字节核验安全回滚。
- **1.33.0（符号起止行号、`read_file` `end_line` 与已落盘安全回滚，零新增事件）**：不新增朝廷事件与玉玺代码。`file_outline`／`find_symbols` 返回 1 起始含首尾行号范围，`read_file` 新增可选 `end_line`（与 `lines` 互斥）；`ziyuan revert <ID> [--dry-run] [--json]` 与 Web `GET`/`POST /api/tasks/{id}/changes/revert`（观政仅预览）在工作区写锁下逐字节核验落盘状态，任一文件被外部改动则整批拒绝不改一字节。
- **1.32.0（`run_tests` 主动取消、`replace_text` 行范围锚定与长对话二阶段压缩，零新增事件）**：不新增朝廷事件与玉玺代码。取消信号透传至运行中测试子进程及 Windows Job 进程树；`replace_text` 单处与批量模式均新增可选 `start_line`/`end_line` 范围锚定与失配／歧义诊断（仍守精确唯一替换）；长对话 `compact_turns` 在不调用模型的前提下确定性折叠较早轮次并完整保留最近 4 轮，不改写事件簿。
- **1.31.2（Windows 8.3 短路径规范化与 CI 修复，零事件与接口变更）**：`ziyuan-sandbox-windows` 将 `program`、`cwd` 与 AppContainer profile 规范化为无 `\\?\` 前缀的 Win32 长路径，修复长用户名短路径下 `.NET`／PowerShell 启动失败。
- **1.31.1（文档同步与冗余历史截图清理，零行为与事件变更）**：修订 `docs/guide.md`、`docs/architecture.md`、`docs/stability.md` 与 CLI 帮助中关于 Windows 原生号舍、`ZIYUAN_TEST_COMMANDS`、只读工具并发与 `AGENTS.md` 注入的过时／遗漏表述；移除 6 张仅由早期历史验收记录引用且已被现行指南截图取代的 PNG（约 1.1 MiB）。
- **1.31.0（Windows 原生号舍 W2 正式接入生产，零新增事件）**：不新增朝廷事件与玉玺代码，不提高旧事件簿读取门槛。Windows 上 `run_tests` 在 `ZIYUAN_SANDBOX=auto|require` 且未设 `ZIYUAN_SANDBOX_ALLOW` 与外部 `CARGO_TARGET_DIR` 时，经 `ziyuan-sandbox-windows` 正式运行于 0 能力 AppContainer＋`PrivateDesktop`＋Job Object；按域名放行、开放联网、外部 `CARGO_TARGET_DIR` 与配置了 `haoshe` 的长连接 stdio 外藩继续显式返回 `SandboxUnavailable`（fail closed）。
- **1.29.0 – 1.30.0（Windows 原生号舍 W2 工程就绪，零新增事件）**：不新增朝廷事件与玉玺代码。`ziyuan-runtime::haoshe` 落地统一所有权接口 `run_shell`（含可选 `cancel`）并明示 Windows 长连接 stdio 外藩留待 W3；`ziyuan-sandbox-windows` 完成模块拆分、`PrivateDesktop`、有界尾部采集及 Windows 11 真实工具链 12/12 实测，但仍保持 `publish = false` 且未切入生产，Windows 受保护执行继续按 ADR-0001 失败关闭直至完成独立 unsafe 审计与 crates.io 首发。
- **1.28.0（只读工具并发执行、仓库约定受控注入与 TUI 对齐）**：不新增朝廷事件与玉玺代码。纯只读工具同轮并发执行严格保序且写／测试／MCP 仍串行；`AGENTS.md`/`CLAUDE.md` 受控注入要求已授 `ReadFile` 且范围覆盖仓库根目录、不跟随符号链接并经锦衣卫与外来文书围栏；TUI `F`/`A`/`E`/`V` 均遵循既有失败关闭与逐段落盘规则。
- **1.27.0（搜索与导航深度）**：不新增朝廷事件与玉玺代码。`list_files` 的 `glob`、`search_code` 的 `regex`/`glob`/`context_lines` 均为向后兼容的可选参数（省略时输出格式不变）；`find_references` 随 `Capability::SearchCode` 授予，严格遵循既有的玉玺范围与禁区规则。
- **1.26.0（命名检查白名单与编译诊断摘录）**：不新增朝廷事件与玉玺代码。`ZIYUAN_TEST_COMMANDS` 定义的命名预设由皇帝控制，`run_tests` 的可选 `preset` 仅限白名单内名称，不传 `preset` 时完全保持 `ZIYUAN_TEST_COMMAND` 原语义；编译诊断摘录仅作辅助呈现，测试成败仍只看退出码。
- **1.25.0（只读版本库上下文工具）**：`vcs_status`、`vcs_diff`、`vcs_log` 随 `Capability::ReadFile` 授予，不新增玉玺代码、不新增朝廷事件、不提高旧事件簿读取门槛；仅以固定只读子命令调用 `jj`／`git`（无任意 shell），严格拒绝以 `-` 开头或含 `:` 的 `rev`，并按玉玺范围与 `.ziyuan`/`.git`/`.jj`/`.env*` 禁区二次过滤输出。
- **1.24.0（「打回再改一轮」一键修订闭环）**：不新增朝廷事件类型、不提高旧事件簿读取门槛。`ziyuan edict --revise <诏令ID>`、Web `POST /api/tasks/{id}/revise`（观政令牌 403）与 TUI `V` 仅允许对已完成的工部代码诏令下发常规 `EdictIssued`，不自动驳回旧暂存改动、不自动落盘。
- **1.23.0（工部批量补丁替换、删除与改名暂存）**：`replace_text` 新增可选数组参数 `edits: [{old, new}]`（单次最多 50 处、原子成败、审计隐去正文字段），不带 `edits` 时单处 `{old, new}` 行为不变；`delete_file` 与 `rename_file` 随既有的 `write_file` 授予，不新增玉玺代码。删除操作在 `CHANGES` 行中编码为 `{路径十六进制}:{原文十六进制}:-`（最低读取版本登记为序号 57 = `1.23.0`）；不含删除项的 `CHANGES` 仍保持最低读取版本 `0.3`，不抬高旧事件簿读取门槛。删除同样走暂存、逐段准奏（可 `--skip` 保留原文件）、原文逐字节核验与恢复校验；译书任务严禁产出或准奏删除改动。

## 实验性

下列功能可用，但只用模拟服务测过，1.0 起不承诺兼容：行为、参数与凭据格式都可能调整，变化写进 CHANGELOG。用真实服务实测通过后转为冻结。

- **Anthropic 原生接口**：`ZIYUAN_LLM_PROVIDER=anthropic` 及 `.ziyuan/models.json` 中 `provider: "anthropic"`（仅经本地模拟 HTTP 服务测过流式文本、思维链、`tool_use`/`tool_result`、`cache_control` 断点与缓存用量统计，尚未以真实 Anthropic 账号实测）。
- **Gemini 原生接口**：`ZIYUAN_LLM_PROVIDER=gemini` 及 `.ziyuan/models.json` 中 `provider: "gemini"`（仅经本地模拟 HTTP 服务测过 `x-goog-api-key` 鉴权、`streamGenerateContent?alt=sse`、`functionCall`/`functionResponse`、`thought` 与 `cachedContentTokenCount`，尚未以真实 Gemini 账号实测）。
- **ChatGPT 订阅**：`ZIYUAN_LLM_PROVIDER=chatgpt`、`ziyuan login` / `logout` 及其凭据（变量名本身冻结，`chatgpt` 这一取值的行为不冻结）。
- **HTTP 外藩**：`.ziyuan/mcp.json` 中以 `url` 登记的 Streamable HTTP 服务（以 `command` 登记的本地服务已冻结）。

## 不在冻结范围内

- **库 crate 的 Rust API**：`ziyuan-core`、`ziyuan-app`、`ziyuan-memory` 等 crate 是 `ziyuan` 命令行的内部实现，版本号随整体走，但不按 semver 承诺 API。
- **给人看的文字输出**：措辞、排版、史官记随时可改；脚本请用 `--json`。
- **缓存与内部文件**：《大明会典》`.ziyuan/huidian`（对不上即重修，可随时删去）、增量符号索引 `.ziyuan/index/symbols-v1.json`（可丢弃重建）、翻译记忆 `.ziyuan/memory/`（可丢弃重建，不是原始资料）、执行者锁 `.ziyuan/executor.lock`、用户配置目录中的 ChatGPT 凭据与锁。
- **Web 页面与其余 `/api/*`**：供内嵌页面使用，可随页面改动。
- **测试用的环境变量**：如 `ZIYUAN_CHATGPT_ISSUER`。
