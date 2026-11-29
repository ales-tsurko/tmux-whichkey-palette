//! TOML configuration for the contextual menu tree.

use std::{collections::BTreeMap, fs, path::Path};

use serde::Deserialize;

use crate::{
    key::Key,
    tree::{Action, BindingRef, Item, Menu, Tree},
};

/// A parsed configuration file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfigFile {
    #[serde(default = "default_root")]
    pub(crate) root: String,
    pub(crate) menus: BTreeMap<String, MenuConfig>,
}

impl ConfigFile {
    /// Read a configuration file.
    pub(crate) fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text)
    }

    /// Parse configuration text.
    pub(crate) fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    /// Validate references, keys and action combinations.
    pub(crate) fn validate(&self) -> Result<(), ConfigError> {
        if self.menus.is_empty() {
            return Err(ConfigError::Invalid("no menus are defined".to_owned()));
        }
        if !self.menus.contains_key(&self.root) {
            return Err(ConfigError::Invalid(format!(
                "root menu {:?} does not exist",
                self.root
            )));
        }
        for (id, menu) in &self.menus {
            self.validate_menu(id, menu)?;
        }
        self.check_cycles()
    }

    fn validate_menu(&self, id: &str, menu: &MenuConfig) -> Result<(), ConfigError> {
        let mut keys = BTreeMap::<String, String>::new();
        for (index, item) in menu.items.iter().enumerate() {
            self.validate_item(id, index, item, &mut keys)?;
        }
        Ok(())
    }

    fn validate_item(
        &self,
        id: &str,
        index: usize,
        item: &ItemConfig,
        keys: &mut BTreeMap<String, String>,
    ) -> Result<(), ConfigError> {
        if item.separator {
            return self.validate_separator(id, index, item);
        }
        let key = item.key.as_deref().ok_or_else(|| {
            ConfigError::Invalid(format!("menu {id:?} item {index}: missing key"))
        })?;
        let parsed = Key::parse(key);
        if let Some(previous) = keys.insert(parsed.display().to_owned(), key.to_owned()) {
            return Err(ConfigError::Invalid(format!(
                "menu {id:?}: key {key:?} duplicates {previous:?}"
            )));
        }
        self.validate_action(id, key, item)?;
        self.validate_child(id, key, item)
    }

    fn validate_separator(
        &self,
        id: &str,
        index: usize,
        item: &ItemConfig,
    ) -> Result<(), ConfigError> {
        if item.key.is_some()
            || item.label.is_some()
            || item.menu.is_some()
            || item.bind.is_some()
            || item.command.is_some()
            || item.shell.is_some()
        {
            return Err(ConfigError::Invalid(format!(
                "menu {id:?} item {index}: separator cannot have a key or action"
            )));
        }
        Ok(())
    }

    fn validate_action(&self, id: &str, key: &str, item: &ItemConfig) -> Result<(), ConfigError> {
        let actions = [
            item.menu.is_some(),
            item.bind.is_some(),
            item.command.is_some(),
            item.shell.is_some(),
        ]
        .into_iter()
        .filter(|present| *present)
        .count();
        if actions != 1 {
            return Err(ConfigError::Invalid(format!(
                "menu {id:?} item {key:?}: exactly one of menu, bind, command or shell is required"
            )));
        }
        if let Some(bind) = &item.bind {
            parse_binding(bind).map_err(|message| {
                ConfigError::Invalid(format!("menu {id:?} item {key:?}: {message}"))
            })?;
        }
        Ok(())
    }

    fn validate_child(&self, id: &str, key: &str, item: &ItemConfig) -> Result<(), ConfigError> {
        let Some(menu) = &item.menu else {
            return Ok(());
        };
        if !self.menus.contains_key(menu) {
            return Err(ConfigError::Invalid(format!(
                "menu {id:?} item {key:?}: unknown menu {menu:?}"
            )));
        }
        if item.prompt || item.confirm {
            return Err(ConfigError::Invalid(format!(
                "menu {id:?} item {key:?}: prompt/confirm apply to actions, not submenus"
            )));
        }
        Ok(())
    }

    fn check_cycles(&self) -> Result<(), ConfigError> {
        fn visit(
            id: &str,
            menus: &BTreeMap<String, MenuConfig>,
            visiting: &mut Vec<String>,
            done: &mut Vec<String>,
        ) -> Result<(), ConfigError> {
            if done.iter().any(|seen| seen == id) {
                return Ok(());
            }
            if visiting.iter().any(|seen| seen == id) {
                return Err(ConfigError::Invalid(format!("menu cycle includes {id:?}")));
            }
            visiting.push(id.to_owned());
            if let Some(menu) = menus.get(id) {
                for item in &menu.items {
                    if let Some(child) = &item.menu {
                        visit(child, menus, visiting, done)?;
                    }
                }
            }
            visiting.pop();
            done.push(id.to_owned());
            Ok(())
        }

        let mut visiting = Vec::new();
        let mut done = Vec::new();
        for id in self.menus.keys() {
            visit(id, &self.menus, &mut visiting, &mut done)?;
        }
        Ok(())
    }

    /// Resolve menu references into a tree.
    pub(crate) fn build(&self) -> Result<Tree, ConfigError> {
        let mut ids: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, id) in self.menus.keys().enumerate() {
            ids.insert(id.as_str(), index);
        }
        let mut menus = Vec::with_capacity(self.menus.len());
        for (id, menu) in &self.menus {
            let mut items = Vec::with_capacity(menu.items.len());
            for item in &menu.items {
                items.push(self.build_item(id, item, &ids)?);
            }
            let title = menu.title.clone().unwrap_or_else(|| id.clone());
            menus.push(Menu { title, items });
        }
        let root = ids
            .get(self.root.as_str())
            .copied()
            .ok_or_else(|| ConfigError::Invalid("root menu does not exist".to_owned()))?;
        Ok(Tree { menus, root })
    }

    fn build_item(
        &self,
        menu_id: &str,
        item: &ItemConfig,
        ids: &BTreeMap<&str, usize>,
    ) -> Result<Item, ConfigError> {
        if item.separator {
            return Ok(Item {
                key: None,
                label: String::new(),
                hint: None,
                icon: None,
                color: None,
                action: Action::Unavailable("separator".to_owned()),
                separator: true,
                prompt: false,
                confirm: false,
            });
        }
        let raw_key = item
            .key
            .as_deref()
            .ok_or_else(|| ConfigError::Invalid(format!("menu {menu_id:?}: item without key")))?;
        let key = Key::parse(raw_key);
        let label = item
            .label
            .clone()
            .unwrap_or_else(|| key.display().to_owned());
        let action = if let Some(child) = &item.menu {
            let index = ids.get(child.as_str()).copied().ok_or_else(|| {
                ConfigError::Invalid(format!("menu {menu_id:?}: unknown child menu {child:?}"))
            })?;
            Action::Child(index)
        } else if let Some(bind) = &item.bind {
            Action::Binding(parse_binding(bind)?)
        } else if let Some(command) = &item.command {
            Action::Tmux(command.clone())
        } else if let Some(shell) = &item.shell {
            Action::Shell(shell.clone())
        } else {
            return Err(ConfigError::Invalid(format!(
                "menu {menu_id:?}: item {raw_key:?} has no action"
            )));
        };
        Ok(Item {
            key: Some(key),
            label,
            hint: item.hint.clone(),
            icon: item.icon.clone(),
            color: item.color.clone(),
            action,
            separator: false,
            prompt: item.prompt,
            confirm: item.confirm,
        })
    }
}

/// One menu definition.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MenuConfig {
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) items: Vec<ItemConfig>,
}

/// One row definition.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemConfig {
    #[serde(default)]
    pub(crate) key: Option<String>,
    #[serde(default)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) hint: Option<String>,
    #[serde(default)]
    pub(crate) icon: Option<String>,
    #[serde(default)]
    pub(crate) color: Option<String>,
    #[serde(default)]
    pub(crate) menu: Option<String>,
    #[serde(default)]
    pub(crate) bind: Option<String>,
    #[serde(default)]
    pub(crate) command: Option<String>,
    #[serde(default)]
    pub(crate) shell: Option<String>,
    #[serde(default)]
    pub(crate) prompt: bool,
    #[serde(default)]
    pub(crate) confirm: bool,
    #[serde(default)]
    pub(crate) separator: bool,
}

fn default_root() -> String {
    "root".to_owned()
}

/// Parse `table:key` into a binding reference.
pub(crate) fn parse_binding(raw: &str) -> Result<BindingRef, ConfigError> {
    let (table, key) = raw
        .split_once(':')
        .ok_or_else(|| ConfigError::Invalid(format!("binding {raw:?} must be table:key")))?;
    if table.is_empty() || key.is_empty() {
        return Err(ConfigError::Invalid(format!(
            "binding {raw:?} must be table:key"
        )));
    }
    Ok(BindingRef {
        table: table.to_owned(),
        key: key.to_owned(),
    })
}

/// A configuration problem.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    /// Reading the configuration failed.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The configuration path.
        path: String,
        /// The underlying I/O error.
        source: std::io::Error,
    },
    /// TOML parsing failed.
    #[error("invalid TOML: {0}")]
    Toml(#[from] toml::de::Error),
    /// A semantic rule was violated.
    #[error("{0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use crate::{config::ConfigFile, tree::Action};

    const SAMPLE: &str = r#"
root = "root"

[menus.root]
items = [
  { key = "w", label = "Windows", menu = "windows" },
  { separator = true },
  { key = "space", label = "Run", command = "command-prompt" },
]

[menus.windows]
items = [
  { key = "l", label = "Last", bind = "prefix:l" },
]
"#;

    #[test]
    fn builds_nested_tree() {
        let config = ConfigFile::parse(SAMPLE).expect("valid config");
        let tree = config.build().expect("tree");
        let root = tree.root_menu().expect("root");
        assert_eq!(root.items.len(), 3);
        assert!(root.items[1].separator);
        match &root.items[0].action {
            Action::Child(index) => {
                assert_eq!(tree.menu(*index).map(|m| m.title.as_str()), Some("windows"))
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn rejects_duplicate_keys() {
        let text = r#"
[menus.root]
items = [
  { key = "a", command = "display-message" },
  { key = "a", command = "display-message" },
]
"#;
        assert!(matches!(
            ConfigFile::parse(text),
            Err(crate::config::ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn rejects_cycles() {
        let text = r#"
[menus.root]
items = [{ key = "a", menu = "other" }]
[menus.other]
items = [{ key = "b", menu = "root" }]
"#;
        assert!(matches!(
            ConfigFile::parse(text),
            Err(crate::config::ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn rejects_missing_action() {
        let text = r#"
[menus.root]
items = [{ key = "a", label = "Nothing" }]
"#;
        assert!(matches!(
            ConfigFile::parse(text),
            Err(crate::config::ConfigError::Invalid(_))
        ));
    }
}
