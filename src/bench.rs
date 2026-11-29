//! Startup benchmark support for `cargo bench`.

use std::time::{Duration, Instant};

use ratatui::{Terminal, backend::TestBackend};

use crate::{
    app::{App, Options},
    ui,
};

/// Startup and first-frame timings.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    /// Median application construction time.
    pub init_p50: Duration,
    /// 95th percentile application construction time.
    pub init_p95: Duration,
    /// Median time to render the first frame.
    pub render_p50: Duration,
    /// 95th percentile time to render the first frame.
    pub render_p95: Duration,
}

/// Measure application construction and the first rendered frame.
///
/// # Errors
///
/// Returns an error when tmux data, the configuration or the terminal cannot
/// be read.
pub fn startup(options: &Options, iterations: usize) -> Result<Report, Box<dyn std::error::Error>> {
    let mut init = Vec::with_capacity(iterations);
    let mut render = Vec::with_capacity(iterations);
    for _ in 0..iterations.max(1) {
        let started = Instant::now();
        let app = App::new(options)?;
        init.push(started.elapsed());

        let backend = TestBackend::new(160, 24);
        let mut terminal = Terminal::new(backend)?;
        let started = Instant::now();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        render.push(started.elapsed());
    }
    init.sort_unstable();
    render.sort_unstable();
    Ok(Report {
        init_p50: percentile(&init, 50),
        init_p95: percentile(&init, 95),
        render_p50: percentile(&render, 50),
        render_p95: percentile(&render, 95),
    })
}

fn percentile(values: &[Duration], percent: usize) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let index = (values.len() * percent / 100).min(values.len().saturating_sub(1));
    values.get(index).copied().unwrap_or_default()
}

/// Render a duration as milliseconds.
#[must_use]
pub fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
