//! 翰林院译书命令；下诏只入队，执行与准奏沿用 run/apply。
mod batch;
mod materials;

use crate::note_commands::print_json;
use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use ziyuan_app::Session;
use ziyuan_app::translation::{
    BatchRequest, BlockState, BlockStatus, ReferencePreview, ReferenceRequest, ReferenceSubmission,
    ResumeOptions, Translations,
};
use ziyuan_core::{TaskId, TranslationKind};
use ziyuan_storage::EventLog;

pub(crate) const TRANSLATION_HELP: &str = r#"译书（均支持 --json）：
  ziyuan text translate <项目ID> <块ID> [--dept works]    导出材料并下工部初译诏令
  ziyuan text review <项目ID> <块ID>                    下两件礼部只读审校诏令（忠实度、文风）
  ziyuan text revise <项目ID> <块ID>                    按朱批优先下工部统稿诏令
  ziyuan text references preview <项目ID> <块ID> --kind translate|revise --selection <选择.json>
                                                    只读预览完整提示、字节数与确认指纹
  ziyuan text references show <诏令ID>                  查看下诏时的精确快照及当前/失效状态
  ziyuan text translate|revise <项目ID> <块ID> --references <选择.json>
                       --confirm <预览指纹> --submission <提交ID>
                                                    三项须同时给出；提交ID为 1..128 位 ASCII 字母数字、-、_
    选择文件是 ReferenceRequest JSON（selections 身份/摘要/来源，不接受任意参考正文）；
    authorized_projects 默认空仅当前项目，跨项目须在文件中逐个显式授权。
    警告：完整提示含原文与所选参考，执行时将发送给外部模型；预览不发送，下诏仅入队。
  ziyuan text zhupi <项目ID> <块ID> <段号> <意见>         写逐段朱批
  ziyuan text zhupi <项目ID> <块ID> <段号> --clear|--show 清除或查看该段朱批
  ziyuan text zhupi <项目ID> <块ID> [--show]             查看全块朱批
  ziyuan text finalize <项目ID> <块ID>                  御览定稿
  ziyuan text reopen <项目ID> <块ID> --reason <理由>     退回重修
  ziyuan text context prepare <项目ID>                 把本地资料草稿准备为生产 glossary.json（尚未批准）
  ziyuan text context diff <项目ID>                    只读对比本地草稿与已批准资料
  ziyuan text qa <项目ID> <块ID>                       确定性检查（空译、数字、段号、源语残留、标点、术语）
  ziyuan text qa-report <项目ID> [--json]              整书级批量确定性 QA 汇总（纯只读，汇总各块与问题分布）
  ziyuan text review-report <项目ID> [--format md|csv] [--bom] [--output <文件>] [--json]
                                                    导出整书审校报告（进度、QA、跨章待查与字数比异常，纯只读）
  ziyuan text qa-ignore <项目ID> [--json]              列出已忽略的 QA 误报白名单
  ziyuan text qa-ignore <项目ID> <块ID> <段号|-> <问题码> [--note <说明>] [--remove] [--json]
                                                    标记忽略或取消忽略指定 QA 误报（仅写本地 qa-ignores.json）
  ziyuan text termbase export <项目ID> <术语表.csv> [--bom]
                                                    导出本地草稿术语/人物 CSV（--bom 加 UTF-8 BOM 适配 Excel）
  ziyuan text termbase propose <项目ID> <块ID> [--write]
                                                    确定性提取候选术语（不入库；--write 仅写入 proposals/）
  ziyuan text termbase import <项目ID> <术语表.csv>    合并 CSV 到本地资料草稿（未批准）
  ziyuan text concordance <项目ID> <原文片段>         模糊检索本项目已有译文（双语对照）
  ziyuan text tm list <项目ID>                       列出本地翻译记忆
  ziyuan text tm add <项目ID> <原文> <译文>          新增一条记忆
  ziyuan text tm update <项目ID> <ID> <原文> <译文>  修改一条记忆
  ziyuan text tm delete <项目ID> <ID>                删除一条记忆
  ziyuan text tm adopt <项目ID> <ID>                 记录一次人工采纳
  ziyuan text tm build <项目ID>                      从现有译稿生成记忆（去重）
  ziyuan text tm suggest <项目ID> --query <原文> [--limit N]
                                                    从译文记忆查参考。不写入本地记忆，也不自动采纳。
                                                    远程嵌入时，建库发送已定稿原文，查询只发送这一次的查询文字
  ziyuan text termbase export-tbx <项目ID> <文件.tbx>
  ziyuan text termbase import-tbx <项目ID> <文件.tbx>
  ziyuan text termbase export-bundle <项目ID> <文件.json>
                                                    导出本地结构化资料包（人物、术语、称谓规则草稿，不含译稿与事件簿）
  ziyuan text termbase import-bundle <项目ID> <文件.json> [--confirm <指纹>]
                                                    跨卷资料包导入；省略 --confirm 仅只读预览与生成指纹，加 --confirm 合并入草稿
  ziyuan text comment list <项目ID> [块ID]
  ziyuan text comment add <项目ID> <块ID> <段ID|-> <内容>
  ziyuan text comment resolve|reopen <项目ID> <评论ID>
  ziyuan text comment reply <项目ID> <评论ID> <内容>
  ziyuan text comment assign <项目ID> <评论ID> <负责人>
  ziyuan text compare <项目ID> <块ID> <旧译稿.json>   逐段对比当前译稿与旧 PromptBlock
  ziyuan text version save <项目ID> <块ID> [标签]    保存当前译稿快照（手工）
  ziyuan text version list <项目ID> <块ID>           列出草稿/准奏/定稿/手工快照
  ziyuan text version compare <项目ID> <块ID> <快照> 对比现行译稿与快照
  ziyuan text version compare-draft <项目ID> <块ID> <快照>  对比人工草稿与快照
  ziyuan text version prune <项目ID> <块ID> [--keep N] [--include-manual] [--yes]
                                                     清理旧快照；默认只预览，--yes 才删除
  ziyuan text context approve <项目ID>                 校验并批准 context/ 草稿为不可变快照
  ziyuan text status <项目ID>                          列出各块状态、失效原因与对账提示
  ziyuan text resume <项目ID> [--yes]                   为未开始的块下初译；--yes 同意重试失败/撤销
  ziyuan text batch-preview <项目ID> [--kind translate|review] [--chapter <章ID>] [--state <状态码>]... [--limit <N>]
                                                    只读预览批量入队清单、原文字数、粗略 token 估算与确认指纹
  ziyuan text batch-issue <项目ID> --confirm <预览指纹> [--kind translate|review] [--chapter <章ID>] [--state <状态码>]... [--limit <N>]
                                                    核对预览指纹后批量下发常规译书／审校诏令（只入队，须批红执行与人工准奏）
    朱批与上下文批准不需要朝廷；其他译书命令需要 ziyuan init。
    下诏仅入队，不调用模型；用 ziyuan run 执行，ziyuan apply 准奏。
    草稿在 translations/<项目ID>/context/；proposals/ 不自动生效。
    续做跳过执行中、待准奏、有效已完成块；版本失效或不确定须先对账，不覆盖人修译稿。"#;

pub(crate) enum TranslationAction {
    Translate(String, String),
    ReferencesPreview(String, String, TranslationKind, PathBuf),
    ReferencesShow(TaskId),
    WithReferences {
        project: String,
        block: String,
        kind: TranslationKind,
        selection: PathBuf,
        fingerprint: String,
        submission: String,
    },
    Review(String, String),
    Revise(String, String),
    Finalize(String, String),
    Reopen(String, String, String),
    ContextApprove(String),
    ContextPrepare(String),
    ContextDiff(String),
    Qa(String, String),
    QaReport(String),
    ReviewReport {
        project: String,
        format: String,
        bom: bool,
        output: Option<PathBuf>,
    },
    QaIgnoreList(String),
    QaIgnoreEdit {
        project: String,
        block: String,
        paragraph: String,
        code: String,
        note: String,
        remove: bool,
    },
    TermbaseExport(String, PathBuf, bool),
    TermbasePropose(String, String, bool),
    TermbaseImport(String, PathBuf),
    Concordance(String, String),
    TmList(String),
    TmAdd(String, String, String),
    TmUpdate(String, String, String, String),
    TmDelete(String, String),
    TmAdopt(String, String),
    TmBuild(String),
    TmSuggest(String, String, usize),
    TbxExport(String, PathBuf),
    TbxImport(String, PathBuf),
    BundleExport(String, PathBuf),
    BundleImport(String, PathBuf, Option<String>),
    CommentList(String, Option<String>),
    CommentAdd(String, String, String, String),
    CommentResolve(String, String, bool),
    CommentReply(String, String, String),
    CommentAssign(String, String, String),
    Compare(String, String, PathBuf),
    VersionSave(String, String, String),
    VersionList(String, String),
    VersionCompare(String, String, String),
    VersionCompareDraft(String, String, String),
    VersionPrune {
        project: String,
        block: String,
        keep: usize,
        include_manual: bool,
        apply: bool,
    },
    Status(String),
    Resume(String, bool),
    BatchPreview(String, BatchRequest),
    BatchIssue(String, BatchRequest, String),
    Zhupi {
        project: String,
        block: String,
        paragraph: Option<String>,
        change: Option<Option<String>>,
    },
}

pub(crate) fn parse(args: &[String]) -> Result<TranslationAction, Box<dyn Error>> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let usage = "用法: ziyuan text translate|review|revise|references|zhupi|finalize|reopen|context|status|resume；运行 ziyuan text help 查看参数";
    // 位置参数不接受选项，避免误把缺失的参数当成项目或块。
    let positional = |s: &str| !s.starts_with("--") && !s.trim().is_empty();
    Ok(match a.as_slice() {
        ["references", "show", task] => {
            TranslationAction::ReferencesShow(TaskId(task.parse().map_err(|_| usage)?))
        }
        ["references", "preview", p, b, rest @ ..] if positional(p) && positional(b) => {
            let flags = reference_flags(rest, &["--kind", "--selection"], usage)?;
            TranslationAction::ReferencesPreview(
                (*p).into(),
                (*b).into(),
                reference_kind(flags["--kind"], usage)?,
                flags["--selection"].into(),
            )
        }
        [kind @ ("translate" | "revise"), p, b, rest @ ..]
            if positional(p)
                && positional(b)
                && rest
                    .iter()
                    .any(|v| matches!(*v, "--references" | "--confirm" | "--submission")) =>
        {
            let allowed: &[&str] = if *kind == "translate" {
                &["--references", "--confirm", "--submission", "--dept"]
            } else {
                &["--references", "--confirm", "--submission"]
            };
            let flags = reference_flags(rest, allowed, usage)?;
            if flags.get("--dept").is_some_and(|v| *v != "works") {
                return Err(usage.into());
            }
            let submission = flags.get("--submission").ok_or(usage)?;
            if submission.len() > 128
                || !submission
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            {
                return Err(usage.into());
            }
            TranslationAction::WithReferences {
                project: (*p).into(),
                block: (*b).into(),
                kind: reference_kind(kind, usage)?,
                selection: (*flags.get("--references").ok_or(usage)?).into(),
                fingerprint: (*flags.get("--confirm").ok_or(usage)?).into(),
                submission: (*submission).into(),
            }
        }
        ["translate", p, b] | ["translate", p, b, "--dept", "works"]
            if positional(p) && positional(b) =>
        {
            TranslationAction::Translate((*p).into(), (*b).into())
        }
        ["review", p, b] if positional(p) && positional(b) => {
            TranslationAction::Review((*p).into(), (*b).into())
        }
        ["revise", p, b] if positional(p) && positional(b) => {
            TranslationAction::Revise((*p).into(), (*b).into())
        }
        ["finalize", p, b] if positional(p) && positional(b) => {
            TranslationAction::Finalize((*p).into(), (*b).into())
        }
        ["reopen", p, b, "--reason", reason]
            if positional(p) && positional(b) && positional(reason) =>
        {
            TranslationAction::Reopen((*p).into(), (*b).into(), (*reason).into())
        }
        ["context", "prepare", p] if positional(p) => {
            TranslationAction::ContextPrepare((*p).into())
        }
        ["context", "diff", p] if positional(p) => TranslationAction::ContextDiff((*p).into()),
        ["qa", p, b] if positional(p) && positional(b) => {
            TranslationAction::Qa((*p).into(), (*b).into())
        }
        ["qa-report", p] if positional(p) => TranslationAction::QaReport((*p).into()),
        ["qa-report", ..] => {
            return Err("用法: ziyuan text qa-report <项目ID> [--json]".into());
        }
        ["review-report", p, rest @ ..] if positional(p) => {
            let usage = "用法: ziyuan text review-report <项目ID> [--format md|csv] [--bom] [--output <文件>] [--json]";
            let mut format = "md".to_owned();
            let mut bom = false;
            let mut output: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i] {
                    "--format" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(usage.into());
                        };
                        match *val {
                            "md" | "markdown" => format = "md".into(),
                            "csv" => format = "csv".into(),
                            _ => return Err(usage.into()),
                        }
                        i += 2;
                    }
                    "--bom" => {
                        bom = true;
                        i += 1;
                    }
                    "--output" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(usage.into());
                        };
                        if val.starts_with('-') || val.trim().is_empty() {
                            return Err(usage.into());
                        }
                        output = Some(PathBuf::from(val));
                        i += 2;
                    }
                    _ => return Err(usage.into()),
                }
            }
            TranslationAction::ReviewReport {
                project: (*p).into(),
                format,
                bom,
                output,
            }
        }
        ["review-report", ..] => {
            return Err("用法: ziyuan text review-report <项目ID> [--format md|csv] [--bom] [--output <文件>] [--json]".into());
        }
        ["batch-preview", p, rest @ ..] => {
            let (project, req, _) = batch::parse_batch_args(false, p, rest)?;
            TranslationAction::BatchPreview(project, req)
        }
        ["batch-preview", ..] => {
            return Err("用法: ziyuan text batch-preview <项目ID> [--kind translate|review] [--chapter <章ID>] [--limit <N>] [--json]".into());
        }
        ["batch-issue", p, rest @ ..] => {
            let (project, req, confirm) = batch::parse_batch_args(true, p, rest)?;
            TranslationAction::BatchIssue(project, req, confirm.expect("validated confirm"))
        }
        ["batch-issue", ..] => {
            return Err("用法: ziyuan text batch-issue <项目ID> --confirm <预览指纹> [--kind translate|review] [--chapter <章ID>] [--limit <N>] [--json]".into());
        }
        ["qa-ignore", p] if positional(p) => TranslationAction::QaIgnoreList((*p).into()),
        ["qa-ignore", p, b, para, code, rest @ ..]
            if positional(p) && positional(b) && positional(para) && positional(code) =>
        {
            let mut note = String::new();
            let mut remove = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i] {
                    "--remove" => {
                        remove = true;
                        i += 1;
                    }
                    "--note" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err("用法: ziyuan text qa-ignore <项目ID> <块ID> <段号|-> <问题码> [--note <说明>] [--remove]".into());
                        };
                        note = (*val).to_owned();
                        i += 2;
                    }
                    _ => {
                        return Err("用法: ziyuan text qa-ignore <项目ID> <块ID> <段号|-> <问题码> [--note <说明>] [--remove]".into());
                    }
                }
            }
            TranslationAction::QaIgnoreEdit {
                project: (*p).into(),
                block: (*b).into(),
                paragraph: if *para == "-" {
                    String::new()
                } else {
                    (*para).into()
                },
                code: (*code).into(),
                note,
                remove,
            }
        }
        ["qa-ignore", ..] => {
            return Err("用法: ziyuan text qa-ignore <项目ID> [<块ID> <段号|-> <问题码> [--note <说明>] [--remove]] [--json]".into());
        }
        ["termbase", "export", p, f] if positional(p) && positional(f) => {
            TranslationAction::TermbaseExport((*p).into(), (*f).into(), false)
        }
        ["termbase", "export", p, f, "--bom"] if positional(p) && positional(f) => {
            TranslationAction::TermbaseExport((*p).into(), (*f).into(), true)
        }
        ["termbase", "propose", p, b] if positional(p) && positional(b) => {
            TranslationAction::TermbasePropose((*p).into(), (*b).into(), false)
        }
        ["termbase", "propose", p, b, "--write"] if positional(p) && positional(b) => {
            TranslationAction::TermbasePropose((*p).into(), (*b).into(), true)
        }
        ["termbase", "import", p, f] if positional(p) && positional(f) => {
            TranslationAction::TermbaseImport((*p).into(), (*f).into())
        }
        ["concordance", p, q] if positional(p) && positional(q) => {
            TranslationAction::Concordance((*p).into(), (*q).into())
        }
        ["tm", "list", p] if positional(p) => TranslationAction::TmList((*p).into()),
        ["tm", "add", p, s, t] if positional(p) && positional(s) && positional(t) => {
            TranslationAction::TmAdd((*p).into(), (*s).into(), (*t).into())
        }
        ["tm", "update", p, id, s, t]
            if positional(p) && positional(id) && positional(s) && positional(t) =>
        {
            TranslationAction::TmUpdate((*p).into(), (*id).into(), (*s).into(), (*t).into())
        }
        ["tm", "delete", p, id] if positional(p) && positional(id) => {
            TranslationAction::TmDelete((*p).into(), (*id).into())
        }
        ["tm", "adopt", p, id] if positional(p) && positional(id) => {
            TranslationAction::TmAdopt((*p).into(), (*id).into())
        }
        ["tm", "build", p] if positional(p) => TranslationAction::TmBuild((*p).into()),
        ["tm", "suggest", p, "--query", q] if positional(p) && positional(q) => {
            TranslationAction::TmSuggest((*p).into(), (*q).into(), 5)
        }
        ["tm", "suggest", p, "--query", q, "--limit", n] if positional(p) && positional(q) => {
            let limit = n
                .parse::<usize>()
                .map_err(|_| "--limit 须为 1 到 50 的整数")?;
            if !(1..=50).contains(&limit) {
                return Err("--limit 须为 1 到 50 的整数".into());
            }
            TranslationAction::TmSuggest((*p).into(), (*q).into(), limit)
        }
        ["termbase", "export-tbx", p, f] if positional(p) && positional(f) => {
            TranslationAction::TbxExport((*p).into(), (*f).into())
        }
        ["termbase", "import-tbx", p, f] if positional(p) && positional(f) => {
            TranslationAction::TbxImport((*p).into(), (*f).into())
        }
        ["termbase", "export-bundle", p, f] if positional(p) && positional(f) => {
            TranslationAction::BundleExport((*p).into(), (*f).into())
        }
        ["termbase", "import-bundle", p, f] if positional(p) && positional(f) => {
            TranslationAction::BundleImport((*p).into(), (*f).into(), None)
        }
        ["termbase", "import-bundle", p, f, "--confirm", fp]
            if positional(p) && positional(f) && positional(fp) =>
        {
            TranslationAction::BundleImport((*p).into(), (*f).into(), Some((*fp).into()))
        }
        ["comment", "list", p] if positional(p) => {
            TranslationAction::CommentList((*p).into(), None)
        }
        ["comment", "list", p, b] if positional(p) && positional(b) => {
            TranslationAction::CommentList((*p).into(), Some((*b).into()))
        }
        ["comment", "add", p, b, para, body]
            if positional(p) && positional(b) && positional(para) && positional(body) =>
        {
            TranslationAction::CommentAdd((*p).into(), (*b).into(), (*para).into(), (*body).into())
        }
        ["comment", "resolve", p, id] if positional(p) && positional(id) => {
            TranslationAction::CommentResolve((*p).into(), (*id).into(), true)
        }
        ["comment", "reopen", p, id] if positional(p) && positional(id) => {
            TranslationAction::CommentResolve((*p).into(), (*id).into(), false)
        }
        ["comment", "reply", p, id, body]
            if positional(p) && positional(id) && positional(body) =>
        {
            TranslationAction::CommentReply((*p).into(), (*id).into(), (*body).into())
        }
        ["comment", "assign", p, id, who] if positional(p) && positional(id) && positional(who) => {
            TranslationAction::CommentAssign((*p).into(), (*id).into(), (*who).into())
        }
        ["compare", p, b, f] if positional(p) && positional(b) && positional(f) => {
            TranslationAction::Compare((*p).into(), (*b).into(), (*f).into())
        }
        ["version", "save", p, b] if positional(p) && positional(b) => {
            TranslationAction::VersionSave((*p).into(), (*b).into(), "manual".into())
        }
        ["version", "save", p, b, label] if positional(p) && positional(b) && positional(label) => {
            TranslationAction::VersionSave((*p).into(), (*b).into(), (*label).into())
        }
        ["version", "list", p, b] if positional(p) && positional(b) => {
            TranslationAction::VersionList((*p).into(), (*b).into())
        }
        ["version", "compare", p, b, id] if positional(p) && positional(b) && positional(id) => {
            TranslationAction::VersionCompare((*p).into(), (*b).into(), (*id).into())
        }
        ["version", "compare-draft", p, b, id]
            if positional(p) && positional(b) && positional(id) =>
        {
            TranslationAction::VersionCompareDraft((*p).into(), (*b).into(), (*id).into())
        }
        ["version", "prune", p, b, rest @ ..] if positional(p) && positional(b) => {
            let (mut keep, mut include_manual, mut apply) = (3usize, false, false);
            let mut rest = rest.iter();
            while let Some(flag) = rest.next() {
                match *flag {
                    "--keep" => {
                        let value = rest.next().ok_or(usage)?;
                        keep = value.parse().map_err(|_| usage)?;
                        if keep == 0 || keep > 100 {
                            return Err(usage.into());
                        }
                    }
                    "--include-manual" => include_manual = true,
                    "--yes" => apply = true,
                    _ => return Err(usage.into()),
                }
            }
            TranslationAction::VersionPrune {
                project: (*p).into(),
                block: (*b).into(),
                keep,
                include_manual,
                apply,
            }
        }
        ["context", "approve", p] if positional(p) => {
            TranslationAction::ContextApprove((*p).into())
        }
        ["status", p] if positional(p) => TranslationAction::Status((*p).into()),
        ["resume", p] if positional(p) => TranslationAction::Resume((*p).into(), false),
        ["resume", p, "--yes"] if positional(p) => TranslationAction::Resume((*p).into(), true),
        ["zhupi", p, b, rest @ ..] if positional(p) && positional(b) => {
            let (paragraph, change) = match rest {
                [] | ["--show"] => (None, None),
                [para] | [para, "--show"] if positional(para) => (Some((*para).into()), None),
                [para, "--clear"] if positional(para) => (Some((*para).into()), Some(None)),
                [para, text] if positional(para) && positional(text) => {
                    (Some((*para).into()), Some(Some((*text).into())))
                }
                _ => return Err(usage.into()),
            };
            TranslationAction::Zhupi {
                project: (*p).into(),
                block: (*b).into(),
                paragraph,
                change,
            }
        }
        _ => return Err(usage.into()),
    })
}

fn reference_kind(value: &str, usage: &str) -> Result<TranslationKind, Box<dyn Error>> {
    match value {
        "translate" => Ok(TranslationKind::Translate),
        "revise" => Ok(TranslationKind::Revise),
        _ => Err(usage.into()),
    }
}

fn reference_flags<'a>(
    args: &[&'a str],
    allowed: &[&str],
    usage: &str,
) -> Result<std::collections::BTreeMap<&'a str, &'a str>, Box<dyn Error>> {
    let mut flags = std::collections::BTreeMap::new();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(usage)?;
        if !allowed.contains(flag)
            || value.starts_with('-')
            || value.trim().is_empty()
            || flags.insert(*flag, *value).is_some()
        {
            return Err(usage.into());
        }
    }
    for flag in allowed.iter().filter(|f| **f != "--dept") {
        if !flags.contains_key(flag) {
            return Err(usage.into());
        }
    }
    Ok(flags)
}

fn read_reference_request(path: &std::path::Path) -> Result<ReferenceRequest, Box<dyn Error>> {
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("参考选择文件超过 16 MiB".into());
    }
    serde_json::from_slice(&bytes)
        .map_err(|e| format!("参考选择文件 {} 无效：{e}", path.display()).into())
}

fn print_reference_preview(preview: &ReferencePreview) -> Result<(), Box<dyn Error>> {
    // Include all target/version/reference metadata, not only the rendered prompt.
    println!("{}", serde_json::to_string_pretty(preview)?);
    println!("完整提示：\n{}", preview.prompt);
    println!(
        "提示字节数：{}\n预览指纹：{}",
        preview.bytes, preview.fingerprint
    );
    println!(
        "警告：完整提示含原文与所选参考，执行时将发送给外部模型；预览不发送，下诏仅入队，不调用模型。"
    );
    Ok(())
}

pub(crate) fn run(action: TranslationAction, json: bool) -> Result<(), Box<dyn Error>> {
    let root = std::env::current_dir()?;
    let translations = Translations::new(&root);
    let Some(action) = materials::run_offline(&root, &translations, action, json)? else {
        return Ok(());
    };
    let mut session = Session::open(EventLog::new(&root))?;
    let result = run_session(&mut session, &root, action, json);
    crate::chronicle(&mut session);
    result
}

fn run_session(
    session: &mut Session<EventLog>,
    root: &std::path::Path,
    action: TranslationAction,
    json: bool,
) -> Result<(), Box<dyn Error>> {
    let (project, block, kind, edicts) = match action {
        TranslationAction::ReferencesPreview(project, block, kind, selection) => {
            let request = read_reference_request(&selection)?;
            let preview = session.preview_references(root, &project, &block, kind, &request)?;
            if json {
                print_json(serde_json::to_value(&preview)?)?;
            } else {
                print_reference_preview(&preview)?;
            }
            return Ok(());
        }
        TranslationAction::ReferencesShow(task) => {
            let view = session.reference_task(root, task)?;
            if json {
                print_json(serde_json::to_value(&view)?)?;
            } else {
                println!(
                    "诏令 #{}：{}",
                    view.task,
                    if view.current {
                        "当前有效 (current)"
                    } else {
                        "已失效 (stale)"
                    }
                );
                if let Some(reason) = &view.reason {
                    println!("原因：{reason}");
                }
                print_reference_preview(&view.snapshot)?;
            }
            return Ok(());
        }
        TranslationAction::WithReferences {
            project,
            block,
            kind,
            selection,
            fingerprint,
            submission,
        } => {
            let submission = ReferenceSubmission {
                request: read_reference_request(&selection)?,
                fingerprint,
                submission,
            };
            let edict = session.issue_with_references(root, &project, &block, kind, &submission)?;
            let kind = if kind == TranslationKind::Translate {
                "translate"
            } else {
                "revise"
            };
            (project, block, kind, vec![edict])
        }
        TranslationAction::Status(project) => {
            let statuses = session.translation_status(root, &project)?;
            if json {
                print_json(serde_json::to_value(&statuses)?)?;
            } else {
                print_statuses(&statuses);
            }
            return Ok(());
        }
        TranslationAction::Resume(project, yes) => {
            let statuses = session.translation_status(root, &project)?;
            let outcome = session.resume_translation(
                root,
                &project,
                ResumeOptions {
                    include_failed: yes,
                    include_stale: false,
                },
            )?;
            if json {
                print_json(
                    serde_json::json!({"issued":outcome.issued,"errors":outcome.errors,"statuses":statuses}),
                )?;
            } else {
                print_statuses(&statuses);
                if !yes {
                    println!("失败/撤销未重试；确认后可加 --yes。版本失效与不确定块须先对账。");
                }
                for (block, task) in &outcome.issued {
                    println!("{block}：初译诏令 #{task} 已入队；用 ziyuan run 执行。");
                }
                for (block, error) in &outcome.errors {
                    eprintln!("{block}：{error}");
                }
            }
            if !outcome.errors.is_empty() {
                return Err("部分块续做下诏失败".into());
            }
            return Ok(());
        }
        TranslationAction::Finalize(project, block) => {
            let hash = session.finalize_translation(root, &project, &block)?;
            let snapshot = Translations::new(root).auto_snapshot(
                &project,
                &block,
                ziyuan_app::translation::VersionState::Finalized,
            );
            if json {
                let mut value = serde_json::json!({"project":project,"block":block,"translation_hash":hash,"finalized":true});
                if let Some(snapshot) = &snapshot {
                    value["snapshot"] = serde_json::to_value(snapshot)?;
                }
                print_json(value)?;
            } else {
                println!("{project} / {block} 已御览定稿：{hash}");
                print_snapshot(&snapshot);
            }
            return Ok(());
        }
        TranslationAction::Reopen(project, block, reason) => {
            session.reopen_translation(root, &project, &block, &reason)?;
            if json {
                print_json(
                    serde_json::json!({"project":project,"block":block,"reason":reason,"reopened":true}),
                )?;
            } else {
                println!("{project} / {block} 已退回重修：{reason}");
            }
            return Ok(());
        }
        TranslationAction::Translate(p, b) => {
            let edict = session.issue_translation(root, &p, &b)?;
            (p, b, "translate", vec![edict])
        }
        TranslationAction::Revise(p, b) => {
            let edict = session.issue_revise(root, &p, &b)?;
            (p, b, "revise", vec![edict])
        }
        TranslationAction::Review(p, b) => {
            let edicts = session.issue_review(root, &p, &b)?;
            (p, b, "review", edicts)
        }
        TranslationAction::BatchPreview(p, req) => {
            batch::run_batch_preview(session, root, &p, &req, json)?;
            return Ok(());
        }
        TranslationAction::BatchIssue(p, req, confirm) => {
            batch::run_batch_issue(session, root, &p, &req, &confirm, json)?;
            return Ok(());
        }
        _ => unreachable!("离线操作已处理"),
    };
    let tasks: Vec<u64> = edicts.iter().map(|e| e.id.0).collect();
    if json {
        let mut value =
            serde_json::json!({"project":project,"block":block,"kind":kind,"tasks":tasks});
        if tasks.len() == 1 {
            value["task"] = tasks[0].into();
        }
        print_json(value)?;
    } else {
        for edict in edicts {
            println!(
                "诏令 #{} 已入队：{} / {}（{}）",
                edict.id.0,
                project,
                block,
                edict.department.label()
            );
        }
        println!("下一步：ziyuan run；译稿完成后仍须 ziyuan apply 准奏。");
    }
    Ok(())
}

/// 自动快照结果的简短文字；写快照失败不改变已完成的定稿或准奏。
pub(crate) fn print_snapshot(snapshot: &Option<ziyuan_app::translation::AutoSnapshot>) {
    let Some(snapshot) = snapshot else {
        println!("（自动快照未能写入；定稿与译稿不受影响，可稍后手工 version save）");
        return;
    };
    let info = &snapshot.info;
    if snapshot.compared_with_draft {
        println!(
            "自动快照 {}（{}）；与最近草稿快照比较：{} 处差异（用 ziyuan text version compare-draft 查看）。",
            info.id,
            info.state.label(),
            snapshot.draft_changes.len()
        );
    } else {
        println!("自动快照 {}（{}）。", info.id, info.state.label());
    }
}

fn format_context_diff_header(diff: &ziyuan_app::translation::materials::MaterialDiff) -> String {
    let approved = match diff.approved_version {
        Some(v) => format!("已批准 v{v}（共 {} 版）", diff.approved_versions.len()),
        None => "尚未批准".to_string(),
    };
    let legacy = if diff.legacy_production {
        " · 生产仍是旧数组，结构对比不可用"
    } else {
        ""
    };
    format!("草稿 {} · {approved}{legacy}", diff.draft_revision)
}

fn format_block_status_line(s: &BlockStatus) -> String {
    let tasks = if s.tasks.is_empty() {
        "无".to_string()
    } else {
        s.tasks
            .iter()
            .map(|id| format!("#{id}"))
            .collect::<Vec<_>>()
            .join("、")
    };
    format!(
        "{} / {}：{}，诏令 {tasks}",
        s.chapter,
        s.block,
        s.state.label()
    )
}

fn print_statuses(statuses: &[BlockStatus]) {
    for s in statuses {
        println!("{}", format_block_status_line(s));
        match &s.state {
            BlockState::Stale { reasons, .. } | BlockState::HumanStale { reasons, .. } => {
                for reason in reasons {
                    println!("  {}", reason.describe());
                }
            }
            BlockState::Failed { reason, .. } | BlockState::Uncertain { reason } => {
                println!("  {reason}")
            }
            _ => {}
        }
        if let Some(note) = &s.note {
            println!("  {note}");
        }
    }
}

#[cfg(test)]
mod tests;
