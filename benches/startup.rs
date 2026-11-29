//! Startup benchmark for `cargo bench`.

use std::path::PathBuf;

use tmux_whichkey_palette::{Options, bench};

fn main() {
    let options = Options {
        config: Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/whichkey-palette.toml"),
        ),
        dry_run: true,
    };
    match bench::startup(&options, 50) {
        Ok(report) => {
            println!(
                "startup init: p50={:.2}ms p95={:.2}ms",
                bench::millis(report.init_p50),
                bench::millis(report.init_p95),
            );
            println!(
                "first frame:  p50={:.2}ms p95={:.2}ms",
                bench::millis(report.render_p50),
                bench::millis(report.render_p95),
            );
        }
        Err(error) => {
            eprintln!("startup benchmark failed: {error}");
            std::process::exit(1);
        }
    }
}
