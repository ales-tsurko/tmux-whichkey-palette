//! Human-facing metadata for tmux commands.

/// A command's presentation metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandMeta {
    pub(crate) title: String,
    pub(crate) category: &'static str,
    pub(crate) description: String,
    pub(crate) aliases: Vec<String>,
}

/// Build presentation metadata for a tmux command.
pub(crate) fn describe(name: &str, usage: &str) -> CommandMeta {
    let title = humanize(name);
    let category = category(name);
    let description = hint(name).map(str::to_owned).unwrap_or_else(|| {
        if usage.is_empty() {
            "tmux command".to_owned()
        } else {
            usage.to_owned()
        }
    });
    let aliases = vec![name.to_owned()];
    CommandMeta {
        title,
        category,
        description,
        aliases,
    }
}

/// Turn `split-window` into `Split Window`.
pub(crate) fn humanize(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            let Some(first) = characters.next() else {
                return String::new();
            };
            first.to_uppercase().collect::<String>() + characters.as_str()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Command names with their category and a short hint.
const COMMAND_DOCS: &[(&str, &str, &str)] = &[
    (
        "find-window",
        "Windows",
        "Search for a window by name or content.",
    ),
    ("kill-window", "Windows", "Close the active window."),
    (
        "last-window",
        "Windows",
        "Switch to the previously active window.",
    ),
    (
        "link-window",
        "Windows",
        "Link a window into another session.",
    ),
    ("list-windows", "Windows", "List windows in a session."),
    ("move-window", "Windows", "Move a window to another index."),
    ("new-window", "Windows", "Create a window."),
    ("next-window", "Windows", "Switch to the next window."),
    (
        "previous-window",
        "Windows",
        "Switch to the previous window.",
    ),
    ("rename-window", "Windows", "Rename a window."),
    ("resize-window", "Windows", "Resize a window."),
    ("respawn-window", "Windows", "Restart a window."),
    ("select-window", "Windows", "Focus a window."),
    ("swap-window", "Windows", "Swap two windows."),
    ("unlink-window", "Windows", "Unlink a window."),
    (
        "break-pane",
        "Panes",
        "Break the active pane into a new window.",
    ),
    ("display-panes", "Panes", "Show pane numbers."),
    ("join-pane", "Panes", "Move a pane into another window."),
    ("kill-pane", "Panes", "Close the active pane."),
    ("last-pane", "Panes", "Focus the previously active pane."),
    ("list-panes", "Panes", "List panes in a window."),
    ("move-pane", "Panes", "Move a pane into another window."),
    ("pipe-pane", "Panes", "Pipe pane output to a shell command."),
    (
        "resize-pane",
        "Panes",
        "Resize the active pane or toggle zoom.",
    ),
    ("respawn-pane", "Panes", "Restart the command in a pane."),
    ("rotate-window", "Panes", "Rotate the panes in a window."),
    ("select-pane", "Panes", "Focus a pane."),
    ("split-window", "Panes", "Split the active pane."),
    ("swap-pane", "Panes", "Swap two panes."),
    (
        "attach-session",
        "Clients & Sessions",
        "Attach a client to a session.",
    ),
    (
        "detach-client",
        "Clients & Sessions",
        "Detach this client from the session.",
    ),
    (
        "has-session",
        "Clients & Sessions",
        "Check whether a session exists.",
    ),
    ("kill-session", "Clients & Sessions", "Close a session."),
    (
        "list-clients",
        "Clients & Sessions",
        "List clients attached to a session.",
    ),
    ("list-sessions", "Clients & Sessions", "List sessions."),
    ("lock-client", "Clients & Sessions", "Lock this client."),
    ("lock-session", "Clients & Sessions", "Lock a session."),
    ("new-session", "Clients & Sessions", "Create a session."),
    ("refresh-client", "Clients & Sessions", "Redraw a client."),
    ("rename-session", "Clients & Sessions", "Rename a session."),
    (
        "suspend-client",
        "Clients & Sessions",
        "Suspend this client.",
    ),
    (
        "switch-client",
        "Clients & Sessions",
        "Switch a client to another session.",
    ),
    (
        "capture-pane",
        "Buffers & Copy",
        "Capture pane contents into a paste buffer.",
    ),
    (
        "choose-buffer",
        "Buffers & Copy",
        "Choose a paste buffer from a list.",
    ),
    (
        "clear-history",
        "Buffers & Copy",
        "Clear a pane's scrollback.",
    ),
    (
        "copy-mode",
        "Buffers & Copy",
        "Enter copy mode to scroll and copy.",
    ),
    ("delete-buffer", "Buffers & Copy", "Delete a paste buffer."),
    ("list-buffers", "Buffers & Copy", "List paste buffers."),
    (
        "load-buffer",
        "Buffers & Copy",
        "Load a file into a paste buffer.",
    ),
    (
        "paste-buffer",
        "Buffers & Copy",
        "Paste a buffer into the pane.",
    ),
    (
        "save-buffer",
        "Buffers & Copy",
        "Save a paste buffer to a file.",
    ),
    ("set-buffer", "Buffers & Copy", "Set a paste buffer."),
    ("show-buffer", "Buffers & Copy", "Print a paste buffer."),
    ("bind-key", "Configuration", "Bind a key in a key table."),
    ("list-keys", "Configuration", "List key bindings."),
    (
        "set-environment",
        "Configuration",
        "Set a session environment variable.",
    ),
    (
        "set-hook",
        "Configuration",
        "Run a command when an event happens.",
    ),
    ("set-option", "Configuration", "Set a tmux option."),
    ("set-window-option", "Configuration", "Set a window option."),
    (
        "show-environment",
        "Configuration",
        "Show session environment variables.",
    ),
    ("show-hooks", "Configuration", "Show configured hooks."),
    ("show-options", "Configuration", "Show tmux options."),
    (
        "show-window-options",
        "Configuration",
        "Show window options.",
    ),
    (
        "source-file",
        "Configuration",
        "Load a tmux configuration file.",
    ),
    ("unbind-key", "Configuration", "Remove a key binding."),
    (
        "kill-server",
        "Server",
        "Stop the tmux server and all sessions.",
    ),
    ("lock-server", "Server", "Lock the tmux server."),
    ("server-access", "Server", "Manage server access."),
    ("start-server", "Server", "Start the tmux server."),
    ("wait-for", "Server", "Wait for or signal an event."),
    ("command-prompt", "Interface", "Open tmux's command prompt."),
    (
        "confirm-before",
        "Interface",
        "Ask for confirmation before a command.",
    ),
    ("display-menu", "Interface", "Show a menu of commands."),
    (
        "display-message",
        "Interface",
        "Show a message or format in the status line.",
    ),
    (
        "display-popup",
        "Interface",
        "Open a popup running a command.",
    ),
    ("show-messages", "Interface", "Show recent tmux messages."),
    ("choose-client", "Other", "Choose a client from a list."),
    ("choose-tree", "Other", "Browse sessions, windows or panes."),
    ("clock-mode", "Other", "Show a clock in the pane."),
    ("customize-mode", "Other", "Open tmux's options editor."),
    (
        "if-shell",
        "Other",
        "Run a command depending on a shell test.",
    ),
    ("list-commands", "Other", "List all tmux commands."),
    ("new-pane", "Other", "Create a floating pane."),
    ("next-layout", "Other", "Cycle to the next pane layout."),
    (
        "previous-layout",
        "Other",
        "Cycle to the previous pane layout.",
    ),
    ("run-shell", "Other", "Run a shell command."),
    ("select-layout", "Other", "Apply a pane layout."),
    ("send-keys", "Other", "Send keys to a pane."),
    ("send-prefix", "Other", "Send the prefix key to a pane."),
];

fn doc(name: &str) -> Option<(&'static str, &'static str)> {
    COMMAND_DOCS
        .iter()
        .find(|(command, _, _)| *command == name)
        .map(|(_, category, hint)| (*category, *hint))
}

/// The rough area of tmux a command belongs to.
pub(crate) fn category(name: &str) -> &'static str {
    doc(name).map_or("Other", |(category, _)| category)
}

fn hint(name: &str) -> Option<&'static str> {
    doc(name).map(|(_, hint)| hint)
}

#[cfg(test)]
mod tests {
    use super::{category, describe, humanize};

    #[test]
    fn humanizes_command_names() {
        assert_eq!(humanize("split-window"), "Split Window");
        assert_eq!(humanize("display-message"), "Display Message");
        assert_eq!(humanize("lsk"), "Lsk");
    }

    #[test]
    fn categorizes_common_commands() {
        assert_eq!(category("split-window"), "Panes");
        assert_eq!(category("new-window"), "Windows");
        assert_eq!(category("rename-session"), "Clients & Sessions");
        assert_eq!(category("source-file"), "Configuration");
        assert_eq!(category("what-is-this"), "Other");
    }

    #[test]
    fn falls_back_to_usage() {
        let meta = describe("some-command", "[-x] argument");
        assert_eq!(meta.title, "Some Command");
        assert_eq!(meta.description, "[-x] argument");
        assert_eq!(meta.aliases, vec!["some-command"]);
    }
}
