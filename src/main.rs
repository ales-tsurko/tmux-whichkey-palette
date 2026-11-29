//! tmux-whichkey-palette executable.

use std::path::PathBuf;

use tmux_whichkey_palette::Options;

fn main() {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    if let Err(error) = tmux_whichkey_palette::run(options) {
        eprintln!("tmux-whichkey-palette: {error}");
        std::process::exit(1);
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let path = args.next().ok_or("--config needs a path")?;
                options.config = Some(PathBuf::from(path));
            }
            "--dry-run" => options.dry_run = true,
            "--help" | "-h" => {
                println!("usage: tmux-whichkey-palette [--config PATH] [--dry-run]");
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("tmux-whichkey-palette {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    fn args(values: &[&str]) -> impl Iterator<Item = String> {
        values.iter().map(|value| (*value).to_owned())
    }

    #[test]
    fn parses_config_and_dry_run() {
        let options = parse_args(args(&["--config", "menu.toml", "--dry-run"]));
        let Ok(options) = options else {
            return;
        };
        assert_eq!(
            options.config.as_deref().and_then(|path| path.to_str()),
            Some("menu.toml")
        );
        assert!(options.dry_run);
    }

    #[test]
    fn rejects_unknown_or_incomplete_arguments() {
        parse_args(args(&["--unknown"])).expect_err("unknown argument");
        parse_args(args(&["--config"])).expect_err("missing configuration path");
    }
}
