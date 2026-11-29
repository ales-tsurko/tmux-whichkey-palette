# tmux-whichkey-palette

A tmux 3.8+ popup with a contextual key menu and a searchable command palette.

![tmux-whichkey-palette demo](docs/demo.gif)




## What it does

`prefix e` opens the popup. The menu shows the keys for the current menu. Press
a key to run it, or press `Enter` to open a submenu. Press `/` to search
configured actions, live tmux bindings and tmux commands.

Commands that need arguments open an inline prompt. Destructive commands ask for
confirmation. The popup reads live tmux data each time it opens.




## Requirements

- tmux 3.8 or newer.
- Rust with Cargo for the first install. TPM builds the binary with
  `cargo install` on first start. Cargo is not needed after that.
- A Nerd Font for icons. The menu works without one.




## Install

Install the binary:

```sh
just install
```

The recipe runs `cargo install --path . --locked --force` and puts the binary in
`~/.cargo/bin/tmux-whichkey-palette`. Set `WKP_BIN` to use another path.

For a local checkout, add this to `~/.tmux.conf` and replace the path:

```tmux
set -g @whichkey_palette_key 'e'
set -g @whichkey_palette_config '~/.config/tmux/whichkey-palette.toml'
run-shell 'bash "$HOME/path/to/tmux-whichkey-palette/scripts/setup.sh"'
```

Reload tmux with `tmux source-file ~/.tmux.conf`.

For TPM, add the repository and run `prefix + I`:

```tmux
set -g @plugin 'OWNER/tmux-whichkey-palette'
```

`OWNER` is the GitHub user or organization that hosts the repository. The
project is not published yet, so use the local checkout until it is. TPM only
clones the repository. The first tmux start installs the binary with Cargo.




## Configure

Copy [`examples/whichkey-palette.toml`](examples/whichkey-palette.toml) to
`~/.config/tmux/whichkey-palette.toml`. Without that file, the plugin builds a
one-level tree from the live prefix bindings.

```toml
root = "root"

[menus.root]
title = "Keys"

[[menus.root.items]]
key = "w"
label = "Windows"
menu = "windows"

[menus.windows]
title = "Windows"

[[menus.windows.items]]
key = "l"
label = "Last window"
bind = "prefix:l"
```

A leaf uses exactly one action:

| Field | Action |
| --- | --- |
| `menu` | Open another menu. |
| `bind` | Run a binding from the live tmux key table. |
| `command` | Run a tmux command. |
| `shell` | Run a shell command. |

Add `hint`, `icon` or `color` to make a row easier to scan. Set `prompt = true`
for actions that need arguments, and `confirm = true` before destructive ones.
Use `separator = true` for a section break. Keys must be unique inside a menu.
`/` is reserved for search.

To dim the window behind the popup, point the launcher at the option your
`window-style` checks:

```tmux
set -g @whichkey_palette_dim_option '@dim-popup'
set -g window-style '#{?#{@dim-popup},dim=35,}'
```




## Search

The empty search view lists configured actions and prefix bindings. Typing
searches all actions, bindings and tmux commands. Each row shows a title,
category, hint and the key path or command that will run.




## Keys

| Key | Action |
| --- | --- |
| a menu key | Run or open that item. |
| `Up`, `Down` | Move the selection. |
| `Enter`, `Right` | Run or open the selected item. |
| `Backspace`, `Left` | Go back one menu. |
| `/` | Search all actions, bindings and commands. |
| `Esc` | Clear search, cancel a prompt or close. |




## Development

```sh
just init          # install development tools
just check
just test
just lint
just code-health   # duplicates, dependencies, coverage, Kani
just bench         # application startup and first frame
```

`just build --release` writes a local artifact to `target/release`. The
installed plugin uses the Cargo-installed binary, not that artifact.
`just code-health` runs the Kani selection proof. `just bench` uses Cargo's
benchmark harness and needs no tmux server.
