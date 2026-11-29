//! tmux data sources, context and command transport.

use std::process::Command;

use crate::{
    key::Key,
    theme::{StyleSpec, parse_style},
    tree::{Action, BindingRef, Item, Menu, Tree},
};

/// The tmux client and pane that opened the menu.
#[derive(Clone, Debug)]
pub(crate) struct Context {
    pub(crate) binary: String,
    pub(crate) client: Option<String>,
    pub(crate) window: Option<String>,
    pub(crate) pane: Option<String>,
}

impl Context {
    /// Read the context from the environment, falling back to tmux itself.
    pub(crate) fn detect() -> Self {
        let binary = std::env::var("WKP_TMUX").unwrap_or_else(|_| "tmux".to_owned());
        let mut context = Self {
            binary,
            client: non_empty(std::env::var("WKP_CLIENT").ok()),
            window: non_empty(std::env::var("WKP_WINDOW").ok()),
            pane: non_empty(std::env::var("WKP_PANE").ok()),
        };
        context.fill_from_tmux();
        context
    }

    fn fill_from_tmux(&mut self) {
        if self.client.is_some() {
            return;
        }
        let Ok(output) = self.run(&[
            "display-message",
            "-p",
            "C=#{client_name}\tW=#{window_id}\tP=#{pane_id}",
        ]) else {
            return;
        };
        self.read_fields(&output);
    }

    fn read_fields(&mut self, output: &str) {
        for field in output.trim().split('\t') {
            if let Some(value) = field.strip_prefix("C=") {
                self.client = non_empty(Some(value.to_owned()));
            } else if let Some(value) = field.strip_prefix("W=") {
                self.window = non_empty(Some(value.to_owned()));
            } else if let Some(value) = field.strip_prefix("P=") {
                self.pane = non_empty(Some(value.to_owned()));
            }
        }
    }

    /// Run a tmux command and return stdout.
    pub(crate) fn run(&self, args: &[&str]) -> Result<String, TmuxError> {
        let output = Command::new(&self.binary)
            .args(args)
            .output()
            .map_err(TmuxError::Spawn)?;
        if !output.status.success() {
            return Err(TmuxError::Failed {
                command: args.join(" "),
                status: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        String::from_utf8(output.stdout).map_err(|source| TmuxError::Utf8 { source })
    }

    fn option(&self, name: &str) -> Option<String> {
        self.run(&["show-options", "-gv", name]).ok()
    }
}

/// A live key binding reported by tmux.
#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub(crate) table: String,
    pub(crate) key: String,
    pub(crate) note: Option<String>,
    pub(crate) command: String,
}

/// A tmux command from `list-commands`.
#[derive(Clone, Debug)]
pub(crate) struct CommandInfo {
    pub(crate) name: String,
    pub(crate) usage: String,
}

/// Styles read from tmux's standard menu options.
#[derive(Clone, Debug, Default)]
pub(crate) struct MenuStyles {
    pub(crate) menu: StyleSpec,
    pub(crate) selected: StyleSpec,
    pub(crate) border: StyleSpec,
}

impl MenuStyles {
    fn detect(context: &Context) -> Self {
        let menu = std::env::var("WKP_MENU_STYLE").ok();
        let selected = std::env::var("WKP_SELECTED_STYLE").ok();
        let border = std::env::var("WKP_BORDER_STYLE").ok();
        if menu.is_some() || selected.is_some() || border.is_some() {
            return Self {
                menu: menu.map_or_else(StyleSpec::default, |value| parse_style(&value)),
                selected: selected.map_or_else(StyleSpec::default, |value| parse_style(&value)),
                border: border.map_or_else(StyleSpec::default, |value| parse_style(&value)),
            };
        }
        Self {
            menu: context
                .option("menu-style")
                .map_or_else(StyleSpec::default, |value| parse_style(&value)),
            selected: context
                .option("menu-selected-style")
                .map_or_else(StyleSpec::default, |value| parse_style(&value)),
            border: context
                .option("menu-border-style")
                .map_or_else(StyleSpec::default, |value| parse_style(&value)),
        }
    }
}

/// Everything the menu needs from the tmux server.
#[derive(Clone, Debug)]
pub(crate) struct TmuxData {
    pub(crate) bindings: Vec<Binding>,
    pub(crate) commands: Vec<CommandInfo>,
    pub(crate) styles: MenuStyles,
}

impl TmuxData {
    /// Read bindings, commands and menu styles.
    pub(crate) fn load(context: &Context) -> Result<Self, TmuxError> {
        let bindings_marker = "__WKP_BINDINGS__";
        let commands_marker = "__WKP_COMMANDS__";
        let format = "#{key_table}\t#{key_string}\t#{key_note}\t#{key_command}";
        let snapshot = std::env::var("WKP_DATA")
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok());
        let (bindings, commands) = if let Some(snapshot) = snapshot {
            let binding_text = snapshot
                .split_once(bindings_marker)
                .and_then(|(_, rest)| rest.split_once(commands_marker))
                .map(|(bindings, _)| bindings)
                .ok_or(TmuxError::Snapshot)?;
            let command_text = snapshot
                .split_once(commands_marker)
                .map(|(_, commands)| commands)
                .unwrap_or_default();
            (parse_bindings(binding_text), parse_commands(command_text))
        } else {
            let output = context.run(&[
                "display-message",
                "-p",
                bindings_marker,
                ";",
                "list-keys",
                "-a",
                "-F",
                format,
                ";",
                "display-message",
                "-p",
                commands_marker,
                ";",
                "list-commands",
            ])?;
            let (binding_text, command_text) = output
                .split_once(bindings_marker)
                .and_then(|(_, rest)| rest.split_once(commands_marker))
                .ok_or(TmuxError::Snapshot)?;
            (parse_bindings(binding_text), parse_commands(command_text))
        };
        let styles = MenuStyles::detect(context);
        Ok(Self {
            bindings,
            commands,
            styles,
        })
    }

    /// Find a configured binding reference.
    pub(crate) fn binding(&self, reference: &BindingRef) -> Option<&Binding> {
        let wanted = Key::parse(&reference.key);
        self.bindings.iter().find(|binding| {
            binding.table == reference.table
                && (binding.key == reference.key
                    || Key::parse(&binding.key).display() == wanted.display())
        })
    }

    /// Build a one-level fallback tree from the prefix key table.
    pub(crate) fn fallback_tree(&self) -> Tree {
        let mut bindings: Vec<&Binding> = self
            .bindings
            .iter()
            .filter(|binding| binding.table == "prefix")
            .collect();
        if bindings.is_empty() {
            bindings = self.bindings.iter().collect();
        }
        let mut items: Vec<Item> = bindings
            .into_iter()
            .filter_map(|binding| {
                let key = Key::parse(&binding.key);
                if !key.is_direct() {
                    return None;
                }
                let label = binding.note.clone().unwrap_or_else(|| binding.key.clone());
                Some(Item {
                    key: Some(key),
                    label,
                    hint: None,
                    icon: None,
                    color: None,
                    action: Action::Tmux(binding.command.clone()),
                    separator: false,
                    prompt: false,
                    confirm: false,
                })
            })
            .collect();
        if items.is_empty() {
            items.push(Item {
                key: None,
                label: "No bindings found".to_owned(),
                hint: Some("Check `tmux list-keys`".to_owned()),
                icon: None,
                color: None,
                action: Action::Unavailable("no bindings".to_owned()),
                separator: false,
                prompt: false,
                confirm: false,
            });
        }
        Tree {
            menus: vec![Menu {
                title: "Keys".to_owned(),
                items,
            }],
            root: 0,
        }
    }

    /// Replace binding references in a tree with their live commands.
    pub(crate) fn resolve_tree(&self, tree: &mut Tree) {
        for menu in &mut tree.menus {
            for item in &mut menu.items {
                let Action::Binding(reference) = &item.action else {
                    continue;
                };
                item.action = match self.binding(reference) {
                    Some(binding) => Action::Tmux(binding.command.clone()),
                    None => Action::Unavailable(format!(
                        "binding {}:{} not found",
                        reference.table, reference.key
                    )),
                };
            }
        }
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn parse_bindings(output: &str) -> Vec<Binding> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '\t');
            let table = fields.next()?.trim().to_owned();
            let key = fields.next()?.trim().to_owned();
            let note = fields.next()?.trim().to_owned();
            let command = fields.next()?.trim().to_owned();
            if table.is_empty() || key.is_empty() || command.is_empty() {
                return None;
            }
            Some(Binding {
                table,
                key,
                note: (!note.is_empty()).then_some(note),
                command,
            })
        })
        .collect()
}

fn parse_commands(output: &str) -> Vec<CommandInfo> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let rest = rest.trim_start();
            let usage = if let Some(rest) = rest.strip_prefix('(') {
                let (_, after) = rest.split_once(')')?;
                after.trim_start()
            } else {
                rest
            };
            Some(CommandInfo {
                name: name.to_owned(),
                usage: usage.to_owned(),
            })
        })
        .collect()
}

/// A tmux data error.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TmuxError {
    /// The tmux process could not start.
    #[error("cannot run tmux: {0}")]
    Spawn(std::io::Error),
    /// tmux returned a non-zero status.
    #[error("tmux {command} failed ({status:?}): {stderr}")]
    Failed {
        /// The command that failed.
        command: String,
        /// Its exit status.
        status: Option<i32>,
        /// Its stderr.
        stderr: String,
    },
    /// The snapshot passed by the launcher is malformed.
    #[error("tmux snapshot is missing its section markers")]
    Snapshot,
    /// tmux output was not UTF-8.
    #[error("tmux output is not UTF-8: {source}")]
    Utf8 {
        /// The decoding error.
        source: std::string::FromUtf8Error,
    },
}

#[cfg(test)]
mod tests {
    use crate::{
        key::Key,
        tmux::{Binding, MenuStyles, TmuxData},
        tree::{BindingRef, Tree},
    };

    fn data() -> TmuxData {
        TmuxData {
            bindings: vec![Binding {
                table: "prefix".to_owned(),
                key: "l".to_owned(),
                note: Some("Last window".to_owned()),
                command: "last-window".to_owned(),
            }],
            commands: Vec::new(),
            styles: MenuStyles::default(),
        }
    }

    #[test]
    fn resolves_binding_by_key() {
        let reference = BindingRef {
            table: "prefix".to_owned(),
            key: "l".to_owned(),
        };
        assert_eq!(
            data()
                .binding(&reference)
                .map(|binding| binding.command.as_str()),
            Some("last-window")
        );
    }

    #[test]
    fn fallback_tree_uses_prefix_bindings() {
        let tree = data().fallback_tree();
        let root = tree.root_menu().expect("root");
        assert_eq!(root.items.len(), 1);
        assert_eq!(root.items[0].label, "Last window");
        assert_eq!(root.items[0].key.as_ref().map(Key::display), Some("l"));
    }

    #[test]
    fn parses_live_binding_rows() {
        let parsed = crate::tmux::parse_bindings(
            "prefix\tl\tLast window\tlast-window\nprefix\t%\t\tsplit-window \
             -h\ncopy-mode\tEscape\t\tsend-keys -X cancel\n",
        );
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].note.as_deref(), Some("Last window"));
        assert_eq!(parsed[1].command, "split-window -h");
        assert_eq!(parsed[2].table, "copy-mode");
    }

    #[test]
    fn parses_command_aliases_and_usage() {
        let parsed = crate::tmux::parse_commands(
            "last-window (last) [-t target-session]\nkill-server \nrename-window (renamew) [-t \
             target-window] new-name\n",
        );
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].name, "last-window");
        assert_eq!(parsed[0].usage, "[-t target-session]");
        assert!(parsed[1].usage.is_empty());
        assert_eq!(parsed[2].usage, "[-t target-window] new-name");
    }

    #[test]
    fn missing_binding_becomes_unavailable() {
        let mut tree = Tree {
            menus: vec![crate::tree::Menu {
                title: "Keys".to_owned(),
                items: vec![crate::tree::Item {
                    key: Some(Key::parse("x")),
                    label: "Missing".to_owned(),
                    hint: None,
                    icon: None,
                    color: None,
                    action: crate::tree::Action::Binding(BindingRef {
                        table: "prefix".to_owned(),
                        key: "x".to_owned(),
                    }),
                    separator: false,
                    prompt: false,
                    confirm: false,
                }],
            }],
            root: 0,
        };
        data().resolve_tree(&mut tree);
        assert!(matches!(
            tree.root_menu().expect("root").items[0].action,
            crate::tree::Action::Unavailable(_)
        ));
    }
}
