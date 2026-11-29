//! tmux-whichkey-palette library.
//!
//! The binary is a keyboard-first tmux popup that combines a contextual
//! which-key tree with a global command palette.

use std::io;

use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};

mod app;
#[cfg(feature = "bench")]
pub mod bench;
mod commands;
mod config;
mod execution;
#[cfg(kani)]
mod kani;
mod key;
mod search;
mod theme;
mod tmux;
mod tree;
mod ui;

pub use crate::app::Options;

/// Run the interactive menu.
///
/// # Errors
///
/// Returns an error when tmux data cannot be read, the configuration is
/// invalid, or the terminal cannot be controlled.
pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let started = std::time::Instant::now();
    let mut app = app::App::new(&options)?;
    let init = started.elapsed();
    let action = run_terminal(&mut app, started, init)?;
    if let Some(action) = action {
        app::execute(&action, &app.context, &app.cwd, app.dry_run)?;
    }
    Ok(())
}

fn run_terminal(
    app: &mut app::App,
    started: std::time::Instant,
    init: std::time::Duration,
) -> Result<Option<tree::Action>, Box<dyn std::error::Error>> {
    let mut terminal = enter_terminal()?;
    let result = event_loop(&mut terminal, app, started, init, event::read);
    leave_terminal(&mut terminal)?;
    Ok(result?)
}

fn enter_terminal() -> io::Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    enter_screen(&mut stdout)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(terminal)
}

fn enter_screen(stdout: &mut impl io::Write) -> io::Result<()> {
    if let Err(error) = execute!(stdout, EnterAlternateScreen) {
        disable_raw_mode()?;
        return Err(error);
    }
    Ok(())
}

fn leave_terminal<B: ratatui::backend::Backend + io::Write>(
    terminal: &mut Terminal<B>,
) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()
}

fn event_loop<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut app::App,
    started: std::time::Instant,
    init: std::time::Duration,
    mut next_event: impl FnMut() -> io::Result<Event>,
) -> io::Result<Option<tree::Action>> {
    let mut first_frame = true;
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;
        if first_frame {
            first_frame = false;
            write_timing(started, init);
        }
        match next_event()? {
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                if let Some(action) = app.handle_key(key) {
                    return Ok(Some(action));
                }
                if app.quit {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
}

fn write_timing(started: std::time::Instant, init: std::time::Duration) {
    let Ok(path) = std::env::var("WKP_TIMING") else {
        return;
    };
    write_timing_to(&path, started, init);
}

fn write_timing_to(path: &str, started: std::time::Instant, init: std::time::Duration) {
    let result = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| {
            use std::io::Write;
            writeln!(
                file,
                "init={:.1}\nfirst={:.1}",
                init.as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0
            )
        });
    if result.is_err() {
        // Timing is best effort and must never affect the menu.
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        io,
        time::{Duration, Instant},
    };

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    use crate::{
        app::{Mode, test_app},
        event_loop,
        tree::Action,
        write_timing_to,
    };

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn event_loop_runs_actions_and_quits() {
        let mut app = test_app();
        app.mode = Mode::Search;
        app.results = app.search.default_indices();
        app.result_selected = 0;
        let mut events = VecDeque::from([
            Event::Resize(80, 24),
            Event::FocusGained,
            Event::Key(KeyEvent::new_with_kind(
                KeyCode::Up,
                KeyModifiers::NONE,
                KeyEventKind::Repeat,
            )),
            key(KeyCode::Enter),
        ]);
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal");
        let result = event_loop(
            &mut terminal,
            &mut app,
            Instant::now(),
            Duration::ZERO,
            || {
                events
                    .pop_front()
                    .map_or_else(|| Err(io::Error::other("events exhausted")), Ok)
            },
        );
        assert!(matches!(result, Ok(Some(Action::Tmux(_)))));
    }

    #[test]
    fn event_loop_stops_when_the_app_quits() {
        let mut app = test_app();
        let mut events = VecDeque::from([key(KeyCode::Esc)]);
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal");
        let result = event_loop(
            &mut terminal,
            &mut app,
            Instant::now(),
            Duration::ZERO,
            || {
                events
                    .pop_front()
                    .map_or_else(|| Err(io::Error::other("events exhausted")), Ok)
            },
        );
        assert!(matches!(result, Ok(None)));
    }

    #[test]
    fn writes_timing_to_a_file() {
        let path = std::env::temp_dir().join(format!("wkp-timing-{}.txt", std::process::id()));
        let name = path.display().to_string();
        drop(std::fs::remove_file(&path));
        write_timing_to(&name, Instant::now(), Duration::from_millis(2));
        let contents = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(contents.contains("init=2.0"));
        drop(std::fs::remove_file(&path));
    }
}
