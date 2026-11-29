//! Application state and keyboard behaviour.

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    commands,
    config::ConfigFile,
    execution,
    key::Key,
    search::{Entry, EntryKind, SearchIndex},
    theme::Theme,
    tmux::{Context, TmuxData, TmuxError},
    tree::{Action, Item, Menu, Tree, move_selection},
};

/// Everything the UI needs for one draw and the loop needs for one key.
#[derive(Debug)]
pub(crate) struct App {
    pub(crate) tree: Tree,
    pub(crate) nav: Nav,
    pub(crate) search: SearchIndex,
    pub(crate) query: String,
    pub(crate) results: Vec<usize>,
    pub(crate) result_selected: usize,
    pub(crate) mode: Mode,
    pub(crate) prompt: Option<PromptState>,
    pub(crate) confirm: Option<ConfirmState>,
    pub(crate) theme: Theme,
    pub(crate) context: Context,
    pub(crate) dry_run: bool,
    pub(crate) cwd: PathBuf,
    pub(crate) status: Option<String>,
    pub(crate) quit: bool,
}

impl App {
    /// Build the application from live tmux data and the configured tree.
    pub(crate) fn new(options: &Options) -> Result<Self, AppError> {
        let started = std::time::Instant::now();
        let context = Context::detect();
        let data = TmuxData::load(&context)?;
        timing("data", started.elapsed());
        Self::from_data(options, context, data)
    }

    fn from_data(options: &Options, context: Context, data: TmuxData) -> Result<Self, AppError> {
        let started = std::time::Instant::now();
        let theme = Theme::from_styles(data.styles.menu, data.styles.selected, data.styles.border);
        let config_path = resolve_config_path(options);
        let mut tree = match ConfigFile::load(&config_path) {
            Ok(config) => config.build()?,
            Err(error) if is_missing(&error) => data.fallback_tree(),
            Err(error) => return Err(AppError::Config(error)),
        };
        data.resolve_tree(&mut tree);
        let search = build_index(&tree, &data);
        let results = search.default_indices();
        let nav = Nav::new(&tree);
        timing("model", started.elapsed());
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Ok(Self {
            tree,
            nav,
            search,
            query: String::new(),
            results,
            result_selected: 0,
            mode: Mode::Tree,
            prompt: None,
            confirm: None,
            theme,
            context,
            dry_run: options.dry_run,
            cwd,
            status: None,
            quit: false,
        })
    }

    /// The menu currently displayed.
    pub(crate) fn current_menu(&self) -> Option<&Menu> {
        self.tree.menu(self.nav.menu)
    }

    /// The selected row in the current menu.
    pub(crate) fn current_item(&self) -> Option<&Item> {
        let menu = self.current_menu()?;
        menu.items.get(self.nav.selected?)
    }

    /// Breadcrumb labels from the root to the current menu.
    pub(crate) fn breadcrumbs(&self) -> Vec<String> {
        let mut labels = Vec::new();
        for frame in &self.nav.stack {
            if let Some(menu) = self.tree.menu(frame.menu) {
                labels.push(menu.title.clone());
            }
        }
        if let Some(menu) = self.current_menu() {
            labels.push(menu.title.clone());
        }
        labels
    }

    /// The selected search result.
    pub(crate) fn selected_result(&self) -> Option<&Entry> {
        self.results
            .get(self.result_selected)
            .and_then(|index| self.search.entries.get(*index))
    }

    /// Handle one key event and return an action to run when the menu closes.
    pub(crate) fn handle_key(&mut self, event: KeyEvent) -> Option<Action> {
        self.status = None;
        if event.modifiers.contains(KeyModifiers::CONTROL) && event.code == KeyCode::Char('c') {
            self.quit = true;
            return None;
        }
        if self.navigate(event.code) {
            return None;
        }
        match self.mode {
            Mode::Tree => self.handle_tree(event),
            Mode::Search => self.handle_search(event),
            Mode::Prompt => self.handle_prompt(event),
            Mode::Confirm => self.handle_confirm(event),
        }
    }

    fn navigate(&mut self, code: KeyCode) -> bool {
        match self.mode {
            Mode::Tree => match code {
                KeyCode::Up => self.move_current(-1),
                KeyCode::Down => self.move_current(1),
                KeyCode::PageUp => self.move_current(-10),
                KeyCode::PageDown => self.move_current(10),
                KeyCode::Home => self.select_boundary(true),
                KeyCode::End => self.select_boundary(false),
                _ => return false,
            },
            Mode::Search => match code {
                KeyCode::Up => self.move_result(-1),
                KeyCode::Down => self.move_result(1),
                KeyCode::PageUp => self.move_result(-10),
                KeyCode::PageDown => self.move_result(10),
                KeyCode::Home => self.result_selected = 0,
                KeyCode::End => self.result_selected = self.results.len().saturating_sub(1),
                _ => return false,
            },
            Mode::Prompt | Mode::Confirm => return false,
        }
        true
    }

    fn handle_tree(&mut self, event: KeyEvent) -> Option<Action> {
        match event.code {
            KeyCode::Esc => self.request_quit(),
            KeyCode::Left | KeyCode::Backspace => self.go_back(),
            KeyCode::Right | KeyCode::Enter => self.enter_selected(false),
            KeyCode::Char('/') => self.open_search(),
            _ => self.direct_key(&event),
        }
    }

    fn handle_search(&mut self, event: KeyEvent) -> Option<Action> {
        match event.code {
            KeyCode::Esc => self.leave_search(),
            KeyCode::Backspace => self.pop_query(),
            KeyCode::Enter => self.run_selected_result(),
            KeyCode::Char(character)
                if !event
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.push_query(character)
            }
            _ => None,
        }
    }

    fn request_quit(&mut self) -> Option<Action> {
        self.quit = true;
        None
    }

    fn go_back(&mut self) -> Option<Action> {
        self.back();
        None
    }

    fn open_search(&mut self) -> Option<Action> {
        self.start_search();
        None
    }

    fn leave_search(&mut self) -> Option<Action> {
        self.mode = Mode::Tree;
        self.query.clear();
        self.results = self.search.default_indices();
        self.result_selected = 0;
        None
    }

    fn pop_query(&mut self) -> Option<Action> {
        self.query.pop();
        self.refresh_results();
        None
    }

    fn push_query(&mut self, character: char) -> Option<Action> {
        self.query.push(character);
        self.refresh_results();
        None
    }

    fn handle_prompt(&mut self, event: KeyEvent) -> Option<Action> {
        let Some(prompt) = &mut self.prompt else {
            self.mode = Mode::Tree;
            return None;
        };
        match event.code {
            KeyCode::Esc => {
                let return_search = prompt.return_search;
                self.prompt = None;
                self.mode = if return_search {
                    Mode::Search
                } else {
                    Mode::Tree
                };
                None
            }
            KeyCode::Enter => {
                let input = prompt.input.trim().to_owned();
                if input.is_empty() {
                    self.status = Some("empty command".to_owned());
                    return None;
                }
                let action = replace_command(&prompt.action, &input);
                let return_search = prompt.return_search;
                let confirm = prompt.confirm;
                self.prompt = None;
                if confirm || is_confirm_needed(&action) {
                    self.confirm = Some(ConfirmState {
                        action,
                        message: "Run this destructive command?".to_owned(),
                        return_search,
                    });
                    self.mode = Mode::Confirm;
                    None
                } else {
                    Some(action)
                }
            }
            KeyCode::Backspace => {
                prompt.input.pop();
                None
            }
            KeyCode::Char(character)
                if !event
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                prompt.input.push(character);
                None
            }
            _ => None,
        }
    }

    fn handle_confirm(&mut self, event: KeyEvent) -> Option<Action> {
        let Some(confirm) = &self.confirm else {
            self.mode = Mode::Tree;
            return None;
        };
        match event.code {
            KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                let action = confirm.action.clone();
                self.confirm = None;
                Some(action)
            }
            KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                let return_search = confirm.return_search;
                self.confirm = None;
                self.mode = if return_search {
                    Mode::Search
                } else {
                    Mode::Tree
                };
                None
            }
            _ => None,
        }
    }

    fn direct_key(&mut self, event: &KeyEvent) -> Option<Action> {
        let menu = self.current_menu()?;
        let index = menu
            .items
            .iter()
            .position(|item| item.key.as_ref().is_some_and(|key| key.matches(event)))?;
        self.nav.selected = Some(index);
        self.enter_selected(false)
    }

    fn enter_selected(&mut self, from_search: bool) -> Option<Action> {
        let item = self.current_item()?;
        let action = item.action.clone();
        let prompt = item.prompt;
        let confirm = item.confirm;
        match action {
            Action::Child(index) => {
                let frame = Frame {
                    menu: self.nav.menu,
                    selected: self.nav.selected,
                };
                self.nav.stack.push(frame);
                self.nav.menu = index;
                self.nav.selected = self.tree.menu(index).and_then(Menu::first_selectable);
                None
            }
            Action::Unavailable(message) => {
                self.status = Some(message);
                None
            }
            action => self.prepare(action, prompt, confirm, from_search),
        }
    }

    fn run_selected_result(&mut self) -> Option<Action> {
        let entry = self.selected_result()?.clone();
        if entry.kind == EntryKind::Command || entry.prompt {
            let input = format!("{} ", entry.detail());
            self.start_prompt(entry.action, input, true, entry.confirm);
            None
        } else if matches!(entry.action, Action::Unavailable(_)) {
            if let Action::Unavailable(message) = entry.action {
                self.status = Some(message);
            }
            None
        } else if entry.confirm || is_confirm_needed(&entry.action) {
            self.confirm = Some(ConfirmState {
                action: entry.action,
                message: "Run this destructive command?".to_owned(),
                return_search: true,
            });
            self.mode = Mode::Confirm;
            None
        } else {
            Some(entry.action)
        }
    }

    fn prepare(
        &mut self,
        action: Action,
        prompt: bool,
        confirm: bool,
        from_search: bool,
    ) -> Option<Action> {
        let command = match &action {
            Action::Tmux(command) | Action::Shell(command) => Some(command.clone()),
            _ => None,
        };
        if prompt {
            let command = format!("{} ", command.unwrap_or_default());
            self.start_prompt(action, command, from_search, confirm);
            None
        } else if confirm || is_confirm_needed(&action) {
            self.confirm = Some(ConfirmState {
                action,
                message: "Run this destructive command?".to_owned(),
                return_search: from_search,
            });
            self.mode = Mode::Confirm;
            None
        } else {
            Some(action)
        }
    }

    fn start_prompt(&mut self, action: Action, input: String, return_search: bool, confirm: bool) {
        self.prompt = Some(PromptState {
            input,
            action,
            return_search,
            confirm,
        });
        self.mode = Mode::Prompt;
    }

    fn start_search(&mut self) {
        self.mode = Mode::Search;
        self.query.clear();
        self.results = self.search.default_indices();
        self.result_selected = 0;
    }

    fn refresh_results(&mut self) {
        self.results = self.search.filter(&self.query);
        self.result_selected = 0;
    }

    fn move_current(&mut self, delta: isize) {
        let Some(menu) = self.current_menu() else {
            return;
        };
        self.nav.selected = move_selection(&menu.items, self.nav.selected, delta);
    }

    fn select_boundary(&mut self, first: bool) {
        let Some(menu) = self.current_menu() else {
            return;
        };
        let selectable = menu.selectable();
        self.nav.selected = if first {
            selectable.first().copied()
        } else {
            selectable.last().copied()
        };
    }

    fn move_result(&mut self, delta: isize) {
        if self.results.is_empty() {
            return;
        }
        let next = self
            .result_selected
            .saturating_add_signed(delta)
            .min(self.results.len().saturating_sub(1));
        self.result_selected = next;
    }

    fn back(&mut self) {
        let Some(frame) = self.nav.stack.pop() else {
            return;
        };
        self.nav.menu = frame.menu;
        self.nav.selected = frame.selected;
    }
}

/// The current menu and its parent stack.
#[derive(Clone, Debug)]
pub(crate) struct Nav {
    pub(crate) stack: Vec<Frame>,
    pub(crate) menu: usize,
    pub(crate) selected: Option<usize>,
}

impl Nav {
    fn new(tree: &Tree) -> Self {
        let selected = tree.root_menu().and_then(Menu::first_selectable);
        Self {
            stack: Vec::new(),
            menu: tree.root,
            selected,
        }
    }
}

/// One frame of the contextual stack.
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub(crate) menu: usize,
    pub(crate) selected: Option<usize>,
}

/// The active surface mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Contextual tree.
    Tree,
    /// Global search.
    Search,
    /// Editing a command line before running it.
    Prompt,
    /// Confirming a destructive action.
    Confirm,
}

/// A pending argument prompt.
#[derive(Clone, Debug)]
pub(crate) struct PromptState {
    pub(crate) input: String,
    pub(crate) action: Action,
    pub(crate) return_search: bool,
    pub(crate) confirm: bool,
}

/// A pending destructive-action confirmation.
#[derive(Clone, Debug)]
pub(crate) struct ConfirmState {
    pub(crate) action: Action,
    pub(crate) message: String,
    pub(crate) return_search: bool,
}

/// Options passed by the executable.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// An explicit configuration path.
    pub config: Option<PathBuf>,
    /// Print commands instead of running them.
    pub dry_run: bool,
}

/// Replace the base command in an action with the edited prompt text.
fn replace_command(action: &Action, input: &str) -> Action {
    match action {
        Action::Tmux(_) => Action::Tmux(input.to_owned()),
        Action::Shell(_) => Action::Shell(input.to_owned()),
        other => other.clone(),
    }
}

fn is_confirm_needed(action: &Action) -> bool {
    let Action::Tmux(command) = action else {
        return false;
    };
    let name = command.split_whitespace().next().unwrap_or("");
    name.starts_with("kill-") || matches!(name, "kill-server" | "detach-client" | "suspend-client")
}

fn build_index(tree: &Tree, data: &TmuxData) -> SearchIndex {
    let mut entries = Vec::new();
    collect_tree_entries(
        tree,
        tree.root,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut entries,
    );
    for binding in &data.bindings {
        if ignored_binding(&binding.key) {
            continue;
        }
        let key = Key::parse(&binding.key);
        let command_name = binding.command.split_whitespace().next().unwrap_or("");
        let title = binding.note.clone().unwrap_or_else(|| {
            if command_name.is_empty() {
                key.display().to_owned()
            } else {
                commands::humanize(command_name)
            }
        });
        let description = if command_name.is_empty() {
            binding.command.clone()
        } else {
            commands::describe(command_name, "").description
        };
        let shortcut = format!("{} + {}", table_label(&binding.table), key.display());
        entries.push(Entry {
            kind: EntryKind::Binding,
            title: title.clone(),
            description,
            category: format!("Keyboard · {}", table_label(&binding.table)),
            shortcut: Some(shortcut.clone()),
            path: format!("binding › {} › {}", binding.table, binding.key),
            action: Action::Tmux(binding.command.clone()),
            prompt: false,
            confirm: false,
            aliases: vec![
                title,
                binding.key.clone(),
                binding.command.clone(),
                shortcut,
                binding.table.clone(),
            ],
            default_visible: matches!(binding.table.as_str(), "prefix" | "root")
                && binding.note.is_some(),
        });
    }
    for command in &data.commands {
        let meta = commands::describe(&command.name, &command.usage);
        entries.push(Entry {
            kind: EntryKind::Command,
            title: meta.title.clone(),
            description: meta.description,
            category: meta.category.to_owned(),
            shortcut: None,
            path: format!("command › {}", command.name),
            action: Action::Tmux(command.name.clone()),
            prompt: true,
            confirm: is_confirm_needed(&Action::Tmux(command.name.clone())),
            aliases: meta.aliases,
            default_visible: false,
        });
    }
    SearchIndex::new(entries)
}

fn ignored_binding(key: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "Mouse",
        "Wheel",
        "DoubleClick",
        "TripleClick",
        "SecondClick",
        "Focus",
        "Paste",
        "Any",
        "M-Mouse",
        "C-Mouse",
        "S-Mouse",
    ];
    PREFIXES.iter().any(|prefix| key.starts_with(prefix))
}

fn table_label(table: &str) -> &str {
    match table {
        "prefix" => "prefix",
        "root" => "root",
        "copy-mode-vi" => "copy mode",
        other => other,
    }
}

fn collect_tree_entries(
    tree: &Tree,
    menu_index: usize,
    trail: &mut Vec<String>,
    keys: &mut Vec<String>,
    visited: &mut Vec<usize>,
    entries: &mut Vec<Entry>,
) {
    if visited.contains(&menu_index) {
        return;
    }
    visited.push(menu_index);
    let Some(menu) = tree.menu(menu_index) else {
        return;
    };
    trail.push(menu.title.clone());
    for item in &menu.items {
        match &item.action {
            Action::Child(child) => {
                if let Some(key) = &item.key {
                    keys.push(key.display().to_owned());
                }
                collect_tree_entries(tree, *child, trail, keys, visited, entries);
                if item.key.is_some() {
                    keys.pop();
                }
            }
            Action::Tmux(_) | Action::Shell(_) | Action::Unavailable(_) => {
                if item.separator {
                    continue;
                }
                let mut path = trail.join(" › ");
                if let Some(key) = &item.key {
                    path.push_str(" › ");
                    path.push_str(key.display());
                }
                let category = trail.last().cloned().unwrap_or_default();
                let description = item.hint.clone().unwrap_or_else(|| item.action_text());
                let mut key_path = keys.join(" › ");
                if let Some(key) = &item.key {
                    if !key_path.is_empty() {
                        key_path.push_str(" › ");
                    }
                    key_path.push_str(key.display());
                }
                entries.push(Entry {
                    kind: EntryKind::Action,
                    title: item.label.clone(),
                    description,
                    category,
                    shortcut: (!key_path.is_empty()).then_some(key_path.clone()),
                    path: path.clone(),
                    action: item.action.clone(),
                    prompt: item.prompt,
                    confirm: item.confirm,
                    aliases: vec![
                        item.label.clone(),
                        path,
                        item.key
                            .as_ref()
                            .map_or_else(String::new, |key| key.display().to_owned()),
                        key_path,
                    ],
                    default_visible: true,
                });
            }
            Action::Binding(_) => {}
        }
    }
    trail.pop();
    visited.pop();
}

pub(crate) fn default_config_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("tmux/whichkey-palette.toml")
    } else if let Ok(home) = std::env::var("HOME") {
        Path::new(&home).join(".config/tmux/whichkey-palette.toml")
    } else {
        PathBuf::from("whichkey-palette.toml")
    }
}

fn resolve_config_path(options: &Options) -> PathBuf {
    options
        .config
        .clone()
        .or_else(|| std::env::var("WKP_CONFIG").ok().map(PathBuf::from))
        .unwrap_or_else(default_config_path)
}

fn is_missing(error: &crate::config::ConfigError) -> bool {
    matches!(
        error,
        crate::config::ConfigError::Read { source, .. }
            if source.kind() == std::io::ErrorKind::NotFound
    )
}

/// Dispatch a selected action using the live context.
pub(crate) fn execute(
    action: &Action,
    context: &Context,
    cwd: &Path,
    dry_run: bool,
) -> Result<(), execution::ExecutionError> {
    execution::execute(action, context, cwd, dry_run)
}

fn timing(stage: &str, elapsed: std::time::Duration) {
    let Ok(path) = std::env::var("WKP_TIMING") else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        if writeln!(file, "{stage}={:.1}", elapsed.as_secs_f64() * 1000.0).is_err() {
            // Timing is best effort and must never affect the menu.
        }
    }
}

/// Application construction errors.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AppError {
    /// Reading tmux failed.
    #[error(transparent)]
    Tmux(#[from] TmuxError),
    /// Reading or validating the tree failed.
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
}

#[cfg(test)]
pub(crate) fn test_app() -> App {
    let config = ConfigFile::parse(include_str!("../examples/whichkey-palette.toml"))
        .expect("example configuration");
    let mut tree = config.build().expect("example tree");
    let data = TmuxData {
        bindings: vec![
            crate::tmux::Binding {
                table: "prefix".to_owned(),
                key: "l".to_owned(),
                note: Some("Last window".to_owned()),
                command: "last-window".to_owned(),
            },
            crate::tmux::Binding {
                table: "prefix".to_owned(),
                key: "z".to_owned(),
                note: None,
                command: "resize-pane -Z".to_owned(),
            },
        ],
        commands: vec![
            crate::tmux::CommandInfo {
                name: "split-window".to_owned(),
                usage: "[-h]".to_owned(),
            },
            crate::tmux::CommandInfo {
                name: "kill-window".to_owned(),
                usage: String::new(),
            },
        ],
        styles: crate::tmux::MenuStyles::default(),
    };
    data.resolve_tree(&mut tree);
    let search = build_index(&tree, &data);
    let results = search.default_indices();
    let nav = Nav::new(&tree);
    App {
        tree,
        nav,
        search,
        query: String::new(),
        results,
        result_selected: 0,
        mode: Mode::Tree,
        prompt: None,
        confirm: None,
        theme: Theme::from_styles(
            crate::theme::StyleSpec::default(),
            crate::theme::StyleSpec::default(),
            crate::theme::StyleSpec::default(),
        ),
        context: Context {
            binary: "tmux".to_owned(),
            client: Some("test".to_owned()),
            window: None,
            pane: None,
        },
        dry_run: true,
        cwd: PathBuf::from("."),
        status: None,
        quit: false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::{
        app::{
            App, ConfirmState, Mode, Options, PromptState, is_confirm_needed, replace_command,
            test_app,
        },
        search::EntryKind,
        tmux::{Binding, CommandInfo, Context, MenuStyles, TmuxData},
        tree::Action,
    };

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn destructive_commands_need_confirmation() {
        assert!(is_confirm_needed(&Action::Tmux("kill-session".to_owned())));
        assert!(is_confirm_needed(&Action::Tmux("kill-server".to_owned())));
        assert!(!is_confirm_needed(&Action::Tmux(
            "rename-window kill".to_owned()
        )));
        assert!(!is_confirm_needed(&Action::Tmux(
            "confirm-before kill-window".to_owned()
        )));
    }

    #[test]
    fn prompt_replaces_the_command() {
        let action = replace_command(
            &Action::Tmux("rename-window".to_owned()),
            "rename-window work",
        );
        assert!(matches!(action, Action::Tmux(command) if command == "rename-window work"));
        let shell = replace_command(&Action::Shell("echo".to_owned()), "echo hi");
        assert!(matches!(shell, Action::Shell(command) if command == "echo hi"));
    }

    #[test]
    fn navigates_tree_and_search() {
        let mut app = test_app();
        for code in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::PageUp,
            KeyCode::PageDown,
            KeyCode::Home,
            KeyCode::End,
        ] {
            app.handle_key(key(code));
        }
        app.handle_key(key(KeyCode::Char('/')));
        assert_eq!(app.mode, Mode::Search);
        app.handle_key(key(KeyCode::Char('s')));
        app.handle_key(key(KeyCode::Char('p')));
        app.handle_key(key(KeyCode::Backspace));
        for code in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::PageUp,
            KeyCode::PageDown,
            KeyCode::Home,
            KeyCode::End,
        ] {
            app.handle_key(key(code));
        }
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.mode, Mode::Tree);
    }

    #[test]
    fn opens_menus_and_goes_back() {
        let mut app = test_app();
        app.handle_key(key(KeyCode::Char('w')));
        assert_ne!(app.nav.menu, app.tree.root);
        app.handle_key(key(KeyCode::Left));
        assert_eq!(app.nav.menu, app.tree.root);
        app.handle_key(key(KeyCode::Enter));
        app.handle_key(key(KeyCode::Backspace));
        assert_eq!(app.nav.menu, app.tree.root);
        app.handle_key(key(KeyCode::Esc));
        assert!(app.quit);
    }

    #[test]
    fn handles_prompt_and_confirmation() {
        let mut app = test_app();
        app.mode = Mode::Prompt;
        app.prompt = Some(PromptState {
            input: "rename-window ".to_owned(),
            action: Action::Tmux("rename-window".to_owned()),
            return_search: false,
            confirm: false,
        });
        app.handle_key(key(KeyCode::Char('x')));
        app.handle_key(key(KeyCode::Backspace));
        let action = app.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, Some(Action::Tmux(command)) if command == "rename-window"));

        app.mode = Mode::Prompt;
        app.prompt = Some(PromptState {
            input: String::new(),
            action: Action::Tmux("rename-window".to_owned()),
            return_search: false,
            confirm: false,
        });
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.status.as_deref(), Some("empty command"));
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.mode, Mode::Tree);

        app.mode = Mode::Prompt;
        app.prompt = Some(PromptState {
            input: "kill-window".to_owned(),
            action: Action::Tmux("kill-window".to_owned()),
            return_search: false,
            confirm: true,
        });
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Confirm);
        assert!(app.confirm.is_some());
        app.handle_key(key(KeyCode::Char('n')));
        assert_eq!(app.mode, Mode::Tree);

        app.mode = Mode::Prompt;
        app.prompt = None;
        app.handle_key(key(KeyCode::Char('x')));
        assert_eq!(app.mode, Mode::Tree);
    }

    #[test]
    fn confirms_and_cancels_destructive_actions() {
        let mut app = test_app();
        app.mode = Mode::Confirm;
        app.confirm = Some(ConfirmState {
            action: Action::Tmux("kill-window".to_owned()),
            message: "confirm".to_owned(),
            return_search: false,
        });
        let action = app.handle_key(key(KeyCode::Char('y')));
        assert!(matches!(action, Some(Action::Tmux(command)) if command == "kill-window"));

        app.mode = Mode::Confirm;
        app.confirm = Some(ConfirmState {
            action: Action::Tmux("kill-window".to_owned()),
            message: "confirm".to_owned(),
            return_search: true,
        });
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.mode, Mode::Search);

        app.mode = Mode::Confirm;
        app.confirm = Some(ConfirmState {
            action: Action::Tmux("kill-window".to_owned()),
            message: "confirm".to_owned(),
            return_search: false,
        });
        app.handle_key(key(KeyCode::Char('?')));
        assert!(app.confirm.is_some());
        app.handle_key(key(KeyCode::Enter));
        assert!(app.confirm.is_none());
    }

    #[test]
    fn dispatches_search_results() {
        let mut app = test_app();
        let normal = app
            .search
            .entries
            .iter()
            .position(|entry| {
                entry.kind == EntryKind::Action
                    && matches!(entry.action, Action::Tmux(_))
                    && !entry.prompt
                    && !entry.confirm
            })
            .expect("normal action");
        app.mode = Mode::Search;
        app.results = vec![normal];
        app.result_selected = 0;
        assert!(app.handle_key(key(KeyCode::Enter)).is_some());

        let prompt = app
            .search
            .entries
            .iter()
            .position(|entry| entry.kind == EntryKind::Command)
            .expect("command entry");
        app.mode = Mode::Search;
        app.results = vec![prompt];
        app.result_selected = 0;
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Prompt);

        app.search.entries.push(crate::search::Entry {
            kind: EntryKind::Action,
            title: "Unavailable".to_owned(),
            description: String::new(),
            category: "Test".to_owned(),
            shortcut: None,
            path: "test".to_owned(),
            action: Action::Unavailable("missing".to_owned()),
            prompt: false,
            confirm: false,
            aliases: Vec::new(),
            default_visible: true,
        });
        app.mode = Mode::Search;
        app.results = vec![app.search.entries.len() - 1];
        app.result_selected = 0;
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.status.as_deref(), Some("missing"));

        app.mode = Mode::Search;
        app.results.clear();
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Search);
    }

    #[test]
    fn builds_and_reloads_the_model() {
        let app = test_app();
        assert!(
            app.search
                .entries
                .iter()
                .any(|entry| entry.kind == EntryKind::Action)
        );
        assert!(
            app.search
                .entries
                .iter()
                .any(|entry| entry.kind == EntryKind::Binding)
        );
        assert!(
            app.search
                .entries
                .iter()
                .any(|entry| entry.kind == EntryKind::Command)
        );
        assert!(!app.breadcrumbs().is_empty());

        let context = Context {
            binary: "tmux".to_owned(),
            client: Some("test".to_owned()),
            window: None,
            pane: None,
        };
        let data = TmuxData {
            bindings: vec![Binding {
                table: "prefix".to_owned(),
                key: "l".to_owned(),
                note: Some("Last".to_owned()),
                command: "last-window".to_owned(),
            }],
            commands: vec![CommandInfo {
                name: "split-window".to_owned(),
                usage: String::new(),
            }],
            styles: MenuStyles::default(),
        };
        let options = Options {
            config: Some(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/whichkey-palette.toml"),
            ),
            dry_run: true,
        };
        App::from_data(&options, context.clone(), data.clone()).expect("valid config");

        let missing = Options {
            config: Some(PathBuf::from("does-not-exist.toml")),
            dry_run: true,
        };
        App::from_data(&missing, context.clone(), data.clone()).expect("fallback config");

        let invalid = Options {
            config: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")),
            dry_run: true,
        };
        App::from_data(&invalid, context, data).expect_err("invalid config");
    }

    #[test]
    fn prepares_actions_from_the_tree() {
        let mut app = test_app();
        app.handle_key(key(KeyCode::Char('w')));
        let action = app.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, Some(Action::Tmux(_))));

        let mut prompt = test_app();
        prompt.handle_key(key(KeyCode::Char('w')));
        prompt.handle_key(key(KeyCode::Char(',')));
        assert_eq!(prompt.mode, Mode::Prompt);

        let mut confirm = test_app();
        confirm.handle_key(key(KeyCode::Char('w')));
        confirm.handle_key(key(KeyCode::Char('X')));
        assert_eq!(confirm.mode, Mode::Confirm);
    }
}
