//! Menu tree, items and selection helpers.

use crate::key::Key;

/// A resolved hierarchy of menus.
#[derive(Clone, Debug)]
pub(crate) struct Tree {
    pub(crate) menus: Vec<Menu>,
    pub(crate) root: usize,
}

impl Tree {
    /// The menu at an index.
    pub(crate) fn menu(&self, index: usize) -> Option<&Menu> {
        self.menus.get(index)
    }

    /// The root menu.
    pub(crate) fn root_menu(&self) -> Option<&Menu> {
        self.menu(self.root)
    }
}

/// A menu with a stable id used by references in the configuration.
#[derive(Clone, Debug)]
pub(crate) struct Menu {
    pub(crate) title: String,
    pub(crate) items: Vec<Item>,
}

impl Menu {
    /// All selectable row indices in display order.
    pub(crate) fn selectable(&self) -> Vec<usize> {
        selectable_indices(&self.items)
    }

    /// The first selectable row, if any.
    pub(crate) fn first_selectable(&self) -> Option<usize> {
        self.items.iter().position(Item::is_selectable)
    }
}

/// One row in a menu.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub(crate) key: Option<Key>,
    pub(crate) label: String,
    pub(crate) hint: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) color: Option<String>,
    pub(crate) action: Action,
    pub(crate) separator: bool,
    pub(crate) prompt: bool,
    pub(crate) confirm: bool,
}

impl Item {
    /// Whether this row can be selected by the cursor.
    pub(crate) fn is_selectable(&self) -> bool {
        !self.separator
    }

    /// A readable representation of the action for search results.
    pub(crate) fn action_text(&self) -> String {
        match &self.action {
            Action::Child(_) => "Submenu".to_owned(),
            Action::Binding(reference) => format!("{}:{}", reference.table, reference.key),
            Action::Tmux(command) | Action::Shell(command) => command.clone(),
            Action::Unavailable(message) => message.clone(),
        }
    }
}

/// What selecting an item does.
#[derive(Clone, Debug)]
pub(crate) enum Action {
    /// Open another menu in the tree.
    Child(usize),
    /// Run the command attached to a live tmux binding.
    Binding(BindingRef),
    /// Run a tmux command string.
    Tmux(String),
    /// Run a shell command.
    Shell(String),
    /// The configured binding could not be resolved.
    Unavailable(String),
}

/// A reference to a live tmux key binding, such as `prefix:l`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindingRef {
    pub(crate) table: String,
    pub(crate) key: String,
}

/// Indices of rows that can hold the cursor.
pub(crate) fn selectable_indices(items: &[Item]) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| item.is_selectable().then_some(index))
        .collect()
}

/// Move the selection by `delta` selectable rows, clamped to the menu.
pub(crate) fn move_selection(
    items: &[Item],
    current: Option<usize>,
    delta: isize,
) -> Option<usize> {
    let mask: Vec<bool> = items.iter().map(Item::is_selectable).collect();
    move_mask(&mask, current, delta)
}

/// Pure selectable-mask version of [`move_selection`], kept small for Kani.
pub(crate) fn move_mask(mask: &[bool], current: Option<usize>, delta: isize) -> Option<usize> {
    let count = mask.iter().filter(|selectable| **selectable).count();
    if count == 0 {
        return None;
    }
    let position = current
        .filter(|index| mask.get(*index).copied().unwrap_or(false))
        .map_or(0, |index| {
            mask.iter()
                .take(index)
                .filter(|selectable| **selectable)
                .count()
        });
    let target = position.saturating_add_signed(delta).min(count - 1);
    let mut seen = 0;
    for (index, selectable) in mask.iter().enumerate() {
        if !selectable {
            continue;
        }
        if seen == target {
            return Some(index);
        }
        seen += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::{
        key::Key,
        tree::{Action, Item, Menu, Tree, move_selection},
    };

    fn item(key: &str, separator: bool) -> Item {
        Item {
            key: (!separator).then(|| Key::parse(key)),
            label: key.to_owned(),
            hint: None,
            icon: None,
            color: None,
            action: Action::Tmux("display-message".to_owned()),
            separator,
            prompt: false,
            confirm: false,
        }
    }

    #[test]
    fn skips_separators_and_clamps() {
        let items = vec![
            item("a", false),
            item("", true),
            item("b", false),
            item("c", false),
        ];
        assert_eq!(move_selection(&items, None, 1), Some(2));
        assert_eq!(move_selection(&items, Some(2), 1), Some(3));
        assert_eq!(move_selection(&items, Some(3), 1), Some(3));
        assert_eq!(move_selection(&items, Some(0), -1), Some(0));
    }

    #[test]
    fn empty_menu_has_no_selection() {
        assert_eq!(move_selection(&[], None, 1), None);
    }

    #[test]
    fn tree_keeps_root() {
        let tree = Tree {
            menus: vec![Menu {
                title: "Keys".to_owned(),
                items: vec![item("a", false)],
            }],
            root: 0,
        };
        assert_eq!(
            tree.root_menu().map(|menu| menu.title.as_str()),
            Some("Keys")
        );
    }
}
