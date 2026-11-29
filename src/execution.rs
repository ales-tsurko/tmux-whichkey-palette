//! Run a selected action after the popup has closed.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{tmux::Context, tree::Action};

/// Execute a leaf action in the tmux server's shell environment.
pub(crate) fn execute(
    action: &Action,
    context: &Context,
    cwd: &std::path::Path,
    dry_run: bool,
) -> Result<(), ExecutionError> {
    match action {
        Action::Tmux(command) => execute_tmux(command, context, cwd, dry_run),
        Action::Shell(command) => execute_shell(command, context, cwd, dry_run),
        Action::Binding(_) | Action::Unavailable(_) | Action::Child(_) => {
            Err(ExecutionError::Unresolved)
        }
    }
}

fn execute_tmux(
    command: &str,
    context: &Context,
    _cwd: &std::path::Path,
    dry_run: bool,
) -> Result<(), ExecutionError> {
    if dry_run {
        print_command(command);
        return Ok(());
    }
    let file = command_file(command)?;
    let quoted_file = shell_quote(&file.display().to_string());
    let pid = std::process::id();
    let tmux = shell_quote(&context.binary);
    let wait = format!("while kill -0 {pid} 2>/dev/null; do sleep 0.02; done\n");
    let action = if let Some(client) = &context.client {
        let client = shell_quote(client);
        format!(
            "{tmux} bind-key -T root -N 'whichkey palette exec' F12 \"source-file {quoted_file} ; \
             unbind-key -T root F12\"\n{tmux} send-keys -K -c {client} F12\n"
        )
    } else if let Some(pane) = &context.pane {
        let pane = shell_quote(pane);
        format!("{tmux} source-file -t {pane} {quoted_file}\n")
    } else {
        format!("{tmux} source-file {quoted_file}\n")
    };
    let cleanup = format!("sleep 1\nrm -f {quoted_file}\n");
    let script = format!("{wait}{action}{cleanup}");
    run_shell_script(&script, context, None)?;
    Ok(())
}

fn execute_shell(
    command: &str,
    context: &Context,
    cwd: &std::path::Path,
    dry_run: bool,
) -> Result<(), ExecutionError> {
    let pid = std::process::id();
    let cwd = shell_quote(&cwd.display().to_string());
    let script = format!(
        "while kill -0 {pid} 2>/dev/null; do sleep 0.02; done\ncd {cwd} || exit 1\n{command}\n"
    );
    if dry_run {
        print_command(command);
        return Ok(());
    }
    run_shell_script(&script, context, context.pane.as_deref())?;
    Ok(())
}

fn command_file(command: &str) -> Result<PathBuf, ExecutionError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|source| ExecutionError::Clock { source })?
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tmux-whichkey-palette-{}-{nanos}.tmux",
        std::process::id()
    ));
    fs::write(&path, format!("{command}\n")).map_err(|source| ExecutionError::Write {
        path: path.clone(),
        source,
    })?;
    Ok(path)
}

fn run_shell_script(
    script: &str,
    context: &Context,
    pane: Option<&str>,
) -> Result<(), ExecutionError> {
    let mut command = Command::new(&context.binary);
    command.args(["run-shell", "-b"]);
    if let Some(pane) = pane {
        command.args(["-t", pane]);
    }
    command.arg(script);
    let status = command.output().map_err(ExecutionError::Spawn)?;
    if !status.status.success() {
        return Err(ExecutionError::Tmux {
            stderr: String::from_utf8_lossy(&status.stderr).trim().to_owned(),
            status: status.status.code(),
        });
    }
    Ok(())
}

fn print_command(command: &str) {
    eprintln!("would run: {command}");
}

/// Quote a string for a POSIX shell.
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Execution failures.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ExecutionError {
    /// A leaf still contains an unresolved action.
    #[error("the selected action is not executable")]
    Unresolved,
    /// A temporary command file could not be written.
    #[error("cannot write {path}: {source}")]
    Write {
        /// The temporary path.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The clock is before the Unix epoch.
    #[error("system clock is invalid: {source}")]
    Clock {
        /// The underlying time error.
        source: std::time::SystemTimeError,
    },
    /// tmux could not be started.
    #[error("cannot run tmux: {0}")]
    Spawn(std::io::Error),
    /// tmux returned an error.
    #[error("tmux execution failed ({status:?}): {stderr}")]
    Tmux {
        /// Exit status.
        status: Option<i32>,
        /// Standard error.
        stderr: String,
    },
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ExecutionError, execute, shell_quote};
    use crate::{tmux::Context, tree::Action};

    fn context(client: Option<&str>, pane: Option<&str>) -> Context {
        Context {
            binary: "tmux".to_owned(),
            client: client.map(str::to_owned),
            window: None,
            pane: pane.map(str::to_owned),
        }
    }

    #[test]
    fn quotes_single_quotes() {
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn dry_run_covers_every_target() {
        let action = Action::Tmux("split-window".to_owned());
        for target in [
            context(Some("client"), None),
            context(None, Some("%1")),
            context(None, None),
        ] {
            execute(&action, &target, Path::new("."), true).expect("dry run");
        }
        let shell = Action::Shell("echo hello".to_owned());
        execute(&shell, &context(None, None), Path::new("."), true).expect("dry run");
        let unresolved = execute(
            &Action::Child(0),
            &context(None, None),
            Path::new("."),
            true,
        );
        assert!(matches!(unresolved, Err(ExecutionError::Unresolved)));
    }
}
