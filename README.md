# quick-cli

A terminal in a Serpantinum quick actions tab.

- Session tabs, resizable panel, on/off button
- Colours from the Serpantinum theme, a kitty config or your own
- Any installed font, or a `.ttf`/`.otf` file
- Prompt: shell default, Starship, Oh My Zsh or your own

## Install

The helper is written in Rust and has to be built once, and again after an update:

```sh
serpantinum plugin install lumkmoo.quick-cli
sh "${XDG_DATA_HOME:-$HOME/.local/share}/serpantinum/plugins/lumkmoo.quick-cli/build.sh"
```

`build.sh` installs `~/.local/bin/quick-cli-term`. It uses cargo and a C compiler, or `nix-shell` when they are missing.
The crates are downloaded from crates.io.

Optional: Ski (font file dialog), `starship`, `zsh`, `oh-my-zsh`.

## Permission

`exec`: starts your shell, which runs with your user rights, and the helper.

## Files

Generated prompt rc files, and the saved text when "Keep text" is on (mode 0600), are kept in the plugin's data folder.
Your own shell files are not changed.

## Limits

Mouse input inside programs and text selection are not supported. Ctrl+Shift+V pastes, the wheel scrolls back.
