use super::*;
use crate::app::*;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::text::Span;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use ziyuan_app::Session;
use ziyuan_core::{
    AgentId, BudgetScope, Capability, CourtEvent, Department, FileChange, GovernanceMode, Office,
    Seal, TaskId, TokenUsage, TranslationKind, TranslationLink, Verdict,
};
use ziyuan_governance::{Court, founding_events};
use ziyuan_runtime::Limits;
use ziyuan_storage::{EventLog, EventStore};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use unicode_width::UnicodeWidthChar;
use ziyuan_runtime::DemoBackend;

fn temp_app(name: &str) -> (App, UnboundedReceiver<Message>, PathBuf) {
    let root = std::env::temp_dir().join(format!("ziyuan-tui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Session::found(EventLog::new(&root)).unwrap();
    let (app, messages) = App::new(Config {
        root: root.clone(),
        backend: Arc::new(DemoBackend),
        limits: Limits {
            max_concurrent: 2,
            timeout: Duration::from_secs(10),
        },
    })
    .unwrap();
    (app, messages, root)
}

fn press(app: &mut App, keys: &str) {
    for c in keys.chars() {
        let code = match c {
            '\n' => KeyCode::Enter,
            '\t' => KeyCode::Tab,
            '↓' => KeyCode::Down,
            '↑' => KeyCode::Up,
            '⎋' => KeyCode::Esc,
            '⌫' => KeyCode::Backspace,
            c => KeyCode::Char(c),
        };
        app.handle(Message::Input(Event::Key(KeyEvent::from(code))));
    }
}

fn screen(app: &App) -> String {
    screen_at(app, 100, 30)
}

fn screen_at(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            // 宽字符（汉字）之后的占位格不输出。
            let mut line = String::new();
            let mut x = 0;
            while x < buffer.area.width {
                let symbol = buffer[(x, y)].symbol();
                line.push_str(symbol);
                x += Span::raw(symbol).width().max(1) as u16;
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 等待后台执行结束，期间把进度交给界面。
async fn finish_run(app: &mut App, messages: &mut UnboundedReceiver<Message>) {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), messages.recv())
            .await
            .expect("执行应在 10 秒内结束")
            .unwrap();
        let done = matches!(message, Message::RunDone(_));
        app.handle(message);
        if done {
            return;
        }
    }
}

mod court_flow;
mod edicts_and_ops;
mod human_and_modals;
