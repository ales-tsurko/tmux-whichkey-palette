//! Global search across commands, bindings and configured actions.

use crate::tree::Action;

/// A searchable collection.
#[derive(Clone, Debug, Default)]
pub(crate) struct SearchIndex {
    pub(crate) entries: Vec<Entry>,
}

impl SearchIndex {
    /// Build an index from entries.
    pub(crate) fn new(entries: Vec<Entry>) -> Self {
        Self { entries }
    }

    /// The initial view: configured actions and live bindings, without the full
    /// command reference.
    pub(crate) fn default_indices(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.default_visible.then_some(index))
            .collect()
    }

    /// Return matching entry indices, best match first.
    pub(crate) fn filter(&self, query: &str) -> Vec<usize> {
        if query.trim().is_empty() {
            return self.default_indices();
        }
        let terms = query_terms(query);
        if terms.is_empty() {
            return self.default_indices();
        }
        let mut matches: Vec<(u32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                score_entry(entry, query, &terms).map(|score| (score, index))
            })
            .collect();
        sort_matches(&self.entries, &mut matches);
        matches.into_iter().map(|(_, index)| index).collect()
    }
}

/// Where a search result came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    /// A leaf from the configured tree.
    Action,
    /// A live tmux key binding.
    Binding,
    /// A tmux command from `list-commands`.
    Command,
}

impl EntryKind {
    /// Short label for the result row.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Action => "Action",
            Self::Binding => "Binding",
            Self::Command => "Command",
        }
    }

    /// A one-cell marker that distinguishes the result source.
    pub(crate) fn glyph(self) -> &'static str {
        match self {
            Self::Action => "󰄱",
            Self::Binding => "󰌌",
            Self::Command => "󰆍",
        }
    }
}

/// One searchable action.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) kind: EntryKind,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) category: String,
    pub(crate) shortcut: Option<String>,
    pub(crate) path: String,
    pub(crate) action: Action,
    pub(crate) prompt: bool,
    pub(crate) confirm: bool,
    pub(crate) aliases: Vec<String>,
    pub(crate) default_visible: bool,
}

impl Entry {
    /// Text used by the footer for the selected result.
    pub(crate) fn detail(&self) -> &str {
        match &self.action {
            Action::Tmux(command) | Action::Shell(command) => command,
            Action::Binding(reference) => &reference.key,
            Action::Unavailable(message) => message,
            Action::Child(_) => "submenu",
        }
    }

    /// The right-hand column: a key path when one exists, otherwise the command.
    pub(crate) fn trailing(&self) -> &str {
        self.shortcut.as_deref().unwrap_or_else(|| self.detail())
    }
}

fn query_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|term| term.to_ascii_lowercase())
        .collect()
}

fn score_entry(entry: &Entry, query: &str, terms: &[String]) -> Option<u32> {
    let title = entry.title.to_ascii_lowercase();
    let description = entry.description.to_ascii_lowercase();
    let category = entry.category.to_ascii_lowercase();
    let path = entry.path.to_ascii_lowercase();
    let shortcut = entry
        .shortcut
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let aliases: Vec<String> = entry
        .aliases
        .iter()
        .map(|alias| alias.to_ascii_lowercase())
        .collect();
    let haystack = format!(
        "{title} {description} {category} {path} {shortcut} {} {}",
        entry.kind.label(),
        aliases.join(" ")
    );

    if !terms.iter().all(|term| haystack.contains(term)) {
        return None;
    }

    let mut score = 0;
    let normalized_query = query.trim().to_ascii_lowercase();
    if title == normalized_query {
        score += 1000;
    } else if title.starts_with(&normalized_query) {
        score += 300;
    } else if title.contains(&normalized_query) {
        score += 150;
    }
    if aliases.iter().any(|alias| alias == &normalized_query) {
        score += 800;
    }
    if query.contains(['+', ','])
        && !shortcut.is_empty()
        && shortcut
            .replace(' ', "")
            .contains(&normalized_query.replace(' ', ""))
    {
        score += 400;
    }

    for term in terms {
        score += term_score(term, &title, &description, &category, &aliases);
    }
    Some(score)
}

fn term_score(
    term: &str,
    title: &str,
    description: &str,
    category: &str,
    aliases: &[String],
) -> u32 {
    let title_words: Vec<&str> = title.split_whitespace().collect();
    if title_words.iter().any(|word| word.starts_with(term)) {
        return 40;
    }
    if aliases.iter().any(|alias| alias.starts_with(term)) {
        return 30;
    }
    if title.contains(term) {
        return 20;
    }
    if category.starts_with(term) || category.contains(term) {
        return 8;
    }
    if description.contains(term) {
        return 4;
    }
    0
}

fn sort_matches(entries: &[Entry], matches: &mut [(u32, usize)]) {
    matches.sort_by(|(left_score, left_index), (right_score, right_index)| {
        let left = entries.get(*left_index);
        let right = entries.get(*right_index);
        right_score.cmp(left_score).then_with(|| {
            left.map(|entry| entry.title.as_str())
                .cmp(&right.map(|entry| entry.title.as_str()))
        })
    });
}

#[cfg(test)]
mod tests {
    use crate::{
        search::{Entry, EntryKind, SearchIndex},
        tree::Action,
    };

    fn entry(kind: EntryKind, title: &str, description: &str, category: &str) -> Entry {
        Entry {
            kind,
            title: title.to_owned(),
            description: description.to_owned(),
            category: category.to_owned(),
            shortcut: None,
            path: category.to_owned(),
            action: Action::Tmux(title.to_ascii_lowercase()),
            prompt: kind == EntryKind::Command,
            confirm: false,
            aliases: vec![title.to_ascii_lowercase()],
            default_visible: kind != EntryKind::Command,
        }
    }

    #[test]
    fn default_view_hides_the_command_reference() {
        let index = SearchIndex::new(vec![
            entry(EntryKind::Action, "Windows", "Window actions", "Keys"),
            entry(EntryKind::Binding, "Last Window", "last-window", "Keyboard"),
            entry(EntryKind::Command, "Split Window", "Split a pane", "Panes"),
        ]);
        assert_eq!(index.default_indices(), vec![0, 1]);
    }

    #[test]
    fn ranks_a_title_match_first() {
        let index = SearchIndex::new(vec![
            entry(
                EntryKind::Command,
                "Display Message",
                "show a message",
                "Interface",
            ),
            entry(
                EntryKind::Command,
                "Message Window",
                "show a window",
                "Windows",
            ),
        ]);
        let results = index.filter("display");
        assert_eq!(results.first().copied(), Some(0));
    }

    #[test]
    fn searches_category_and_description() {
        let index = SearchIndex::new(vec![
            entry(EntryKind::Command, "Split Window", "Split a pane", "Panes"),
            entry(
                EntryKind::Command,
                "New Session",
                "Create a session",
                "Clients & Sessions",
            ),
        ]);
        assert_eq!(index.filter("pane"), vec![0]);
        assert_eq!(index.filter("session"), vec![1]);
    }

    #[test]
    fn requires_every_term() {
        let index = SearchIndex::new(vec![entry(
            EntryKind::Command,
            "Display Message",
            "show a message",
            "Interface",
        )]);
        assert!(index.filter("display missing").is_empty());
        assert_eq!(index.filter("display message").len(), 1);
    }
}
