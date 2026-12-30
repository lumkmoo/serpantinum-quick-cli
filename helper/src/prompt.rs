//! Start the shell with the chosen prompt, using generated rc files. The user's own files are not changed.
use crate::which;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::{env, fs};

const COLORS: [(&str, &str); 8] = [
    ("red", "31"), ("green", "32"), ("yellow", "33"), ("blue", "34"),
    ("magenta", "35"), ("cyan", "36"), ("bold", "1"), ("reset", "0"),
];

enum Piece {
    Text(String),
    Token(String),
}

fn parse(template: &str) -> Vec<Piece> {
    const TOKENS: [&str; 7] = ["user", "host", "dir", "time", "git", "status", "nl"];
    let mut pieces = vec![];
    let mut text = String::new();
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        if c == '{' {
            if let Some(end) = rest.find('}') {
                let name = &rest[1..end];
                if TOKENS.contains(&name) || COLORS.iter().any(|x| x.0 == name) {
                    if !text.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    pieces.push(Piece::Token(name.into()));
                    rest = &rest[end + 1..];
                    continue;
                }
            }
        }
        if !c.is_control() {
            text.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    pieces
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn color_code(name: &str) -> Option<&'static str> {
    COLORS.iter().find(|x| x.0 == name).map(|x| x.1)
}

/// Literal text goes into variables, so the shell never runs anything typed into it.
fn bash_prompt(template: &str) -> String {
    let (mut vars, mut ps1) = (String::new(), String::new());
    for (i, piece) in parse(template).iter().enumerate() {
        match piece {
            Piece::Text(t) => {
                vars += &format!("qc_t{i}={}\n", quote(t));
                ps1 += &format!("${{qc_t{i}}}");
            }
            Piece::Token(n) => ps1 += &match n.as_str() {
                "user" => "\\u".into(),
                "host" => "\\h".into(),
                "dir" => "\\w".into(),
                "time" => "\\A".into(),
                "git" => "${qc_git}".into(),
                "status" => "${qc_status}".into(),
                "nl" => "\\n".into(),
                other => format!("\\[\\e[{}m\\]", color_code(other).unwrap_or("0")),
            },
        }
    }
    format!(
        "{vars}qc_update() {{ qc_status=$?; qc_git=$(git branch --show-current 2>/dev/null); }}\n\
         PROMPT_COMMAND=qc_update\nshopt -s promptvars\nPS1={}\n",
        quote(&(ps1 + "\\[\\e[0m\\]"))
    )
}

fn zsh_prompt(template: &str) -> String {
    let (mut vars, mut ps1) = (String::new(), String::new());
    for (i, piece) in parse(template).iter().enumerate() {
        match piece {
            Piece::Text(t) => {
                vars += &format!("qc_t{i}={}\n", quote(&t.replace('%', "%%")));
                ps1 += &format!("${{qc_t{i}}}");
            }
            Piece::Token(n) => ps1 += &match n.as_str() {
                "user" => "%n".into(),
                "host" => "%m".into(),
                "dir" => "%~".into(),
                "time" => "%T".into(),
                "git" => "${qc_git}".into(),
                "status" => "%?".into(),
                "nl" => "\n".into(),
                other => format!("%{{\x1b[{}m%}}", color_code(other).unwrap_or("0")),
            },
        }
    }
    format!(
        "{vars}qc_update() {{ qc_git=${{$(git branch --show-current 2>/dev/null)//\\%/%%}} }}\n\
         precmd_functions=(qc_update)\nsetopt prompt_subst\nPROMPT={}\nRPROMPT=\n",
        quote(&(ps1 + "%{\x1b[0m%}"))
    )
}

fn fish_prompt(template: &str) -> String {
    let mut body = String::from("set -l qc_status $status\n");
    for piece in parse(template) {
        body += &match piece {
            Piece::Text(t) => format!("printf %s '{}'\n", t.replace('\\', "\\\\").replace('\'', "\\'")),
            Piece::Token(n) => match n.as_str() {
                "user" => "printf %s $USER\n".into(),
                "host" => "printf %s (prompt_hostname)\n".into(),
                "dir" => "printf %s (prompt_pwd)\n".into(),
                "time" => "date +%H:%M | tr -d '\\n'\n".into(),
                "git" => "printf %s (git branch --show-current 2>/dev/null)\n".into(),
                "status" => "printf %s $qc_status\n".into(),
                "nl" => "printf '\\n'\n".into(),
                other => format!("printf '\\e[{}m'\n", color_code(other).unwrap_or("0")),
            },
        };
    }
    format!("function fish_prompt\n{body}printf '\\e[0m'\nend")
}

pub fn omz_dir() -> Option<PathBuf> {
    let home = env::var("HOME").unwrap_or_default();
    [
        env::var("ZSH").unwrap_or_default(),
        format!("{home}/.oh-my-zsh"),
        "/run/current-system/sw/share/oh-my-zsh".into(),
        "/usr/share/oh-my-zsh".into(),
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|p| p.join("oh-my-zsh.sh").is_file())
}

pub fn tools() -> Value {
    json!({ "starship": which("starship").is_some(), "zsh": which("zsh").is_some(), "omz": omz_dir().is_some() })
}

fn note(text: &str) -> String {
    format!("echo {}\n", quote(&format!("quick-cli: {text}")))
}

/// Returns the shell and its arguments. `dir` receives the generated rc files.
pub fn command(shell: &str, settings: &Value, dir: &Path) -> (PathBuf, Vec<String>) {
    let mode = settings["mode"].as_str().unwrap_or("default");
    let text = settings["text"].as_str().unwrap_or("");
    let mut shell = which(shell).or_else(|| which("bash")).expect("no shell found");
    if mode == "omz" {
        if let Some(zsh) = which("zsh") {
            shell = zsh; // Oh My Zsh only works in zsh
        }
    }
    let name = shell.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    if mode == "default" || fs::create_dir_all(dir).is_err() {
        return (shell, vec![]);
    }
    let missing_starship = mode == "starship" && which("starship").is_none();

    match name.as_str() {
        "bash" => {
            let mut rc = String::from(
                "for f in /etc/bashrc /etc/bash.bashrc \"$HOME/.bashrc\"; do [ -r \"$f\" ] && . \"$f\"; done\n",
            );
            rc += &match mode {
                "custom" => bash_prompt(text),
                "starship" if !missing_starship => "eval \"$(starship init bash)\"\n".into(),
                "starship" => note("starship is not installed"),
                _ => note("Oh My Zsh needs zsh, which is not installed"),
            };
            let file = dir.join("bashrc");
            if fs::write(&file, rc).is_ok() {
                return (shell, vec!["--rcfile".into(), file.to_string_lossy().into_owned()]);
            }
        }
        "zsh" => {
            // Point zsh at our folder, then hand control back to the user's files.
            let env_file = "[[ -r $HOME/.zshenv ]] && . $HOME/.zshenv\n";
            let mut rc = String::from(
                "qc_dir=$ZDOTDIR\nZDOTDIR=$HOME\n[[ $HISTFILE == $qc_dir/* ]] && HISTFILE=$HOME/.zsh_history\n",
            );
            if mode == "omz" {
                let theme: String = text.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
                let theme = if theme.is_empty() { "robbyrussell".to_string() } else { theme };
                match omz_dir() {
                    // If ~/.zshrc loads Oh My Zsh itself, only its theme is changed.
                    Some(omz) => rc += &format!(
                        "[[ -r $HOME/.zshrc ]] && . $HOME/.zshrc\nZSH_THEME={t}\n\
                         if (( $+functions[omz] )); then omz theme use {t}\n\
                         else ZSH={z}; DISABLE_AUTO_UPDATE=true; . $ZSH/oh-my-zsh.sh; fi\n",
                        t = quote(&theme),
                        z = quote(&omz.to_string_lossy()),
                    ),
                    None => rc += &(String::from("[[ -r $HOME/.zshrc ]] && . $HOME/.zshrc\n") + &note("Oh My Zsh is not installed")),
                }
            } else {
                rc += "[[ -r $HOME/.zshrc ]] && . $HOME/.zshrc\n";
                rc += &match mode {
                    "custom" => zsh_prompt(text),
                    _ if !missing_starship => "eval \"$(starship init zsh)\"\n".into(),
                    _ => note("starship is not installed"),
                };
            }
            if fs::write(dir.join(".zshenv"), env_file).is_ok() && fs::write(dir.join(".zshrc"), rc).is_ok() {
                env::set_var("ZDOTDIR", dir);
            }
        }
        "fish" => {
            let init = match mode {
                "custom" => fish_prompt(text),
                "starship" if !missing_starship => "starship init fish | source".into(),
                _ => return (shell, vec![]),
            };
            return (shell, vec!["-C".into(), init]);
        }
        _ => {}
    }
    (shell, vec![])
}
