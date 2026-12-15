//! 绘制：页头、页脚、公共样式与字符宽度修正（标签页与弹窗拆分在子模块）。

mod modals;
mod tabs;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Tabs};
use ziyuan_app::{AnsiStyle, RevertStatus, estimate_cost};
use ziyuan_core::{AgentId, BudgetScope, Persona, Speech, Verdict};
use ziyuan_governance::{Court, Task, TaskStatus};

use crate::App;
use crate::app::{InputKind, Modal, TABS, Tab};

/// 一次最多交给 git-delta 渲染的段数：每段起一个进程，且在绘制中同步进行。
pub(super) const DELTA_MAX_HUNKS: usize = 300;

pub(super) fn ansi_style(s: AnsiStyle) -> Style {
    let rgb = |(r, g, b): (u8, u8, u8)| Color::Rgb(r, g, b);
    let mut style = Style::new();
    if let Some(c) = s.fg {
        style = style.fg(rgb(c));
    }
    if let Some(c) = s.bg {
        style = style.bg(rgb(c));
    }
    if s.bold {
        style = style.bold();
    }
    if s.dim {
        style = style.dim();
    }
    if s.italic {
        style = style.italic();
    }
    if s.underline {
        style = style.underlined();
    }
    style
}

/// 起居注页只列最近这么多条：事件簿有几十万条时，逐条描述会让每一帧都卡住。
pub(crate) const HISTORY_LIMIT: usize = 1000;

pub(crate) const VERMILION: Color = Color::Rgb(178, 34, 34);
pub(crate) const GOLD: Color = Color::Rgb(218, 165, 32);

/// 改动预览的语法配色（深色终端）。
pub(super) fn token_color(token: Option<&str>) -> Option<Color> {
    Some(match token? {
        "keyword" => Color::Rgb(230, 110, 95),
        "string" => Color::Rgb(120, 190, 180),
        "comment" => Color::Rgb(140, 130, 110),
        "number" | "constant" => Color::Rgb(190, 150, 220),
        "function" => Color::Rgb(220, 180, 100),
        "type" | "macro" => Color::Rgb(120, 160, 220),
        _ => return None,
    })
}

/// 廷议发言的一行：「官职姓名（人格）：内容」。
pub(crate) fn speech_line(name: &str, speaker: AgentId, speech: &Speech) -> String {
    let persona = Persona::of(speaker).label();
    format!(
        "{}{name}（{persona}）：{}",
        speech.office.label(),
        speech.text
    )
}

pub(crate) fn panel(title: String) -> Block<'static> {
    Block::bordered()
        .border_style(Style::new().fg(VERMILION))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(GOLD).bold(),
        ))
}

pub(crate) fn modal_block(title: String) -> Block<'static> {
    panel(title).border_type(ratatui::widgets::BorderType::Double)
}

pub(crate) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

pub(crate) fn status_badge(court: &Court, task: &Task) -> (String, Style) {
    if court.needs_approval(task) {
        return (
            "待批红".into(),
            Style::new().fg(Color::White).bg(VERMILION).bold(),
        );
    }
    match &task.status {
        TaskStatus::Pending if task.split.is_some() => match court.open_subtasks(task) {
            0 => ("待汇总".into(), Style::new().fg(Color::Yellow)),
            _ => ("分办中".into(), Style::new().fg(Color::Yellow)),
        },
        TaskStatus::Pending if court.blocked_by(task).is_some() => {
            ("受阻".into(), Style::new().fg(Color::LightRed))
        }
        TaskStatus::Pending => ("待办".into(), Style::new().fg(Color::Gray)),
        TaskStatus::Assigned(_) => ("执行中".into(), Style::new().fg(Color::Yellow).bold()),
        TaskStatus::Completed { .. } => match &task.review {
            Some((Verdict::Accepted, _)) => ("已采纳".into(), Style::new().fg(Color::Green)),
            Some((Verdict::Rejected, _)) => ("已驳回".into(), Style::new().fg(Color::Magenta)),
            None => ("待评定".into(), Style::new().fg(Color::Cyan).bold()),
        },
        TaskStatus::Failed { .. } => ("失败".into(), Style::new().fg(Color::Red)),
        TaskStatus::Cancelled => ("已撤销".into(), Style::new().fg(Color::DarkGray)),
    }
}

impl App {
    pub fn draw(&self, frame: &mut Frame) {
        let [header, tabs, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .areas(frame.area());
        self.draw_header(frame, header);
        let titles = TABS
            .iter()
            .enumerate()
            .map(|(i, (_, name))| format!(" {} {name} ", i + 1));
        let selected = TABS.iter().position(|(t, _)| *t == self.tab);
        frame.render_widget(
            Tabs::new(titles)
                .select(selected)
                .highlight_style(Style::new().fg(GOLD).bold().reversed())
                .divider(""),
            tabs,
        );
        match self.tab {
            Tab::Edicts => self.draw_edicts(frame, body),
            Tab::Officials => self.draw_officials(frame, body),
            Tab::History => self.draw_history(frame, body),
            Tab::Human => self.draw_human(frame, body),
        }
        self.draw_footer(frame, footer);
        if let Some(modal) = &self.modal {
            self.draw_modal(frame, modal);
        }
        narrow_ambiguous(frame.buffer_mut());
    }

    /// 按各诏令实际所用模型估算的花费；查不到单价时为空。
    pub(crate) fn cost_note<'a>(&self, tasks: impl IntoIterator<Item = &'a Task>) -> String {
        let backend = &self.config.backend;
        estimate_cost(tasks, self.model.as_deref(), |m| backend.price(m))
            .map_or(String::new(), |c| format!("（{c}）"))
    }

    pub(crate) fn model_label(&self) -> &str {
        self.model.as_deref().unwrap_or("演示")
    }

    pub(crate) fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let court = self.court();
        let usage = court.total_usage();
        let mut spans = vec![
            Span::styled(
                " 紫垣 · 紫禁城 ",
                Style::new().fg(Color::White).bg(VERMILION).bold(),
            ),
            Span::raw("  制度 "),
            Span::styled(court.mode().label(), Style::new().fg(GOLD).bold()),
            Span::styled(
                if court.in_retreat() {
                    " · 西苑修道中"
                } else {
                    ""
                },
                Style::new().fg(Color::Magenta).bold(),
            ),
            Span::raw(format!(
                "  在册 {} · 有职 {}  模型 {}  用量 输入 {} / 输出 {}{}{}",
                court.agents().count(),
                court.appointed_count(),
                self.model_label(),
                usage.input,
                usage.output,
                self.cost_note(court.tasks()),
                if usage.cache_read > 0 {
                    usage
                        .cache_hit_rate()
                        .map_or(String::new(), |r| format!(" · 缓存命中 {:.0}%", r * 100.0))
                } else {
                    String::new()
                },
            )),
        ];
        if let (Some(limit), Some(left)) =
            (court.budget(BudgetScope::Court), court.treasury_remaining())
        {
            let style = match left {
                0 => Style::new().fg(Color::Red).bold(),
                _ => Style::new(),
            };
            spans.push(Span::styled(format!("  度支余 {left}/{limit}"), style));
        }
        if self.run.is_some() {
            let active = self
                .selected_task
                .and_then(|id| self.active_tool.get(&id))
                .or_else(|| self.active_tool.values().next());
            let badge = match active {
                Some(tool) => format!("  ● 执行中 · {tool}"),
                None => "  ● 执行中".to_owned(),
            };
            spans.push(Span::styled(badge, Style::new().fg(Color::Yellow).bold()));
        }
        frame.render_widget(Line::from(spans), area);
    }

    pub(crate) fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let [status, keys] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
        if let Some((message, is_error)) = &self.status {
            let style = if *is_error {
                Style::new().fg(Color::Red).bold()
            } else {
                Style::new().fg(Color::Green)
            };
            frame.render_widget(Line::styled(format!(" {message}"), style), status);
        }
        let hints: &[(&str, &str)] = match (&self.modal, self.tab) {
            // 只有下诏与招募可换部门。
            (
                Some(Modal::Input {
                    kind: InputKind::Edict,
                    ..
                }),
                _,
            ) => &[
                ("Enter", "确定"),
                ("Tab", "换部门"),
                ("↑↓", "换项"),
                ("Esc", "取消"),
            ],
            (
                Some(Modal::Input {
                    kind: InputKind::FromPlan(_) | InputKind::Revise(_),
                    ..
                }),
                _,
            ) => &[("Enter", "下发工部"), ("↑↓", "换项"), ("Esc", "取消")],
            (
                Some(Modal::Input {
                    kind: InputKind::DagAdd(_),
                    ..
                }),
                _,
            ) => &[("Enter", "追加子诏"), ("↑↓", "换项"), ("Esc", "取消")],
            (
                Some(Modal::Input {
                    kind: InputKind::Recruit,
                    ..
                }),
                _,
            ) => &[("Enter", "确定"), ("Tab", "换部门"), ("Esc", "取消")],
            (Some(Modal::Input { .. }), _) => &[("Enter", "确定"), ("Esc", "取消")],
            (Some(Modal::Choose { .. }), _) => {
                &[("↑↓", "选择"), ("Enter", "确定"), ("Esc", "取消")]
            }
            (Some(Modal::Confirm(_)), _) => &[("y", "确认"), ("其他键", "取消")],
            (Some(Modal::Help { .. }), _) => &[("↑↓/PgUp/PgDn", "滚动"), ("?/Esc", "关闭")],
            (Some(Modal::BlockVersions { .. }), _) => {
                &[("↑↓", "选快照"), ("Enter", "刷新对比"), ("Esc", "关闭")]
            }
            (Some(Modal::CrossIssues { .. }), _) => &[
                ("↑↓", "选待查"),
                ("a", "当前段登记"),
                ("x", "标为已解决"),
                ("r", "刷新"),
                ("Esc", "关闭"),
            ],
            (Some(Modal::ReviewReportExport { .. }), _) => {
                &[("Tab", "切换格式"), ("Enter", "导出落盘"), ("Esc", "取消")]
            }
            (Some(Modal::Notice(_)), _) => &[("任意键", "退朝")],
            (Some(Modal::Doctor(_)), _) => &[("r", "刷新"), ("其他键", "关闭")],
            (Some(Modal::QaJump { .. }), _) => {
                &[("↑↓", "选问题"), ("Enter", "跳转定位"), ("Esc", "关闭")]
            }
            (Some(Modal::BatchEnqueue { preview, .. }), _) => {
                if preview.candidates.is_empty() {
                    &[
                        ("Tab", "切换类型"),
                        ("-/+", "调上限"),
                        ("r", "刷新"),
                        ("Esc", "关闭"),
                    ]
                } else {
                    &[
                        ("Tab", "切换类型"),
                        ("-/+", "调上限"),
                        ("y", "凭指纹入队"),
                        ("Esc", "关闭"),
                    ]
                }
            }
            (Some(Modal::Revert(report)), _) => {
                let actionable =
                    report.safe && report.files.iter().any(|f| f.status == RevertStatus::Ready);
                if actionable {
                    &[("y", "确认回滚"), ("其他键", "取消")]
                } else {
                    &[("任意键", "关闭")]
                }
            }
            (None, Tab::Edicts) => &[
                ("n", "下诏"),
                ("T", "模板"),
                ("P", "依条陈写"),
                ("V", "打回再改"),
                ("Q", "续问"),
                ("C", "续办"),
                ("r", "执行"),
                ("s", "停止"),
                ("c", "撤销"),
                ("a/d", "采纳/驳回"),
                ("t/e", "票拟/改票"),
                ("b", "批红"),
                ("w/W/u", "准奏/逐段/驳回改动"),
                ("Z", "安全回滚"),
                ("z", "改动显示"),
                ("f/F", "分办/并行写"),
                ("A/E", "加子诏/改依赖"),
                ("v", "廷议"),
                ("i", "复核"),
                ("x/X", "复勘/平反"),
                ("/", "筛选"),
                ("R", "实录"),
                ("U", "加急"),
                ("K", "考成"),
                ("H", "度支"),
                ("B", "译书"),
                ("M", "自检"),
                ("D", "修道/回朝"),
                ("g", "改制"),
                ("?", "帮助"),
                ("Tab", "切换"),
                ("q", "退出"),
            ],
            (None, Tab::Officials) => &[
                ("n", "招募"),
                ("p", "任命"),
                ("d", "罢免"),
                ("x", "革职"),
                ("e", "应试"),
                ("m", "易名"),
                ("N/L", "廷推/枚卜"),
                ("R", "实录"),
                ("c/P", "廷杖/宽宥"),
                ("M", "自检"),
                ("g", "改制"),
                ("?", "帮助"),
                ("Tab", "切换"),
                ("q", "退出"),
            ],
            (None, Tab::History) => &[
                ("↑↓", "浏览"),
                ("M", "自检"),
                ("?", "帮助"),
                ("Tab", "切换"),
                ("q", "退出"),
            ],
            (None, Tab::Human) => &[
                ("[ ]", "换项目"),
                (", .", "换块"),
                ("Enter", "改当前段"),
                ("g", "术语速查"),
                ("Q", "整书质检跳转"),
                ("v", "版本对比"),
                ("i", "跨章待查"),
                ("E", "审校报告"),
                ("b", "批量推演"),
                ("s", "保存"),
                ("u", "送审"),
                ("a", "准奏"),
                ("f", "定稿"),
                ("p", "核对"),
                ("r", "重读"),
                ("?", "帮助"),
                ("Tab", "切换"),
                ("q", "退出"),
            ],
        };
        let spans: Vec<Span> = hints
            .iter()
            .flat_map(|(key, action)| {
                [
                    Span::styled(format!(" {key} "), Style::new().fg(Color::Black).bg(GOLD)),
                    Span::raw(format!(" {action}  ")),
                ]
            })
            .collect();
        frame.render_widget(Line::from(spans), keys);
    }
}

/// 把宽度有歧义的符号（`·`、`—`、`…`、`→` 等）换成 ASCII。
///
/// 这些符号在 CJK 终端（或用中文字体）里常显示为两格，ratatui 却按一格排版，后面的字便被挤开
/// 或被盖住。界面文字多来自 CLI、Web 共用的描述，故在每帧画完后统一替换，只改终端界面。
/// 边框线与方块字符（U+2500–U+259F）各终端都按一格画，不动；没列出的（如回奏里的希腊字母）也不动。
pub(crate) fn narrow_ambiguous(buffer: &mut ratatui::buffer::Buffer) {
    for cell in &mut buffer.content {
        let mut chars = cell.symbol().chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            continue;
        };
        let ascii = match c {
            '·' | '‧' | '∙' => "/",
            '—' | '–' | '―' => "-",
            '…' => "~",
            '→' | '▶' | '▸' => ">",
            '←' | '◀' => "<",
            '↑' => "^",
            '↓' => "v",
            '•' | '●' | '★' | '※' => "*",
            '○' => "o",
            '×' => "x",
            _ => continue,
        };
        cell.set_symbol(ascii);
    }
}
