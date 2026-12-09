//! TOML config from `~/.config/gterm/config.toml`. Every field is optional;
//! defaults must be usable with no file at all.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub font_family: String,
    pub font_size: f32,
    pub theme: String,
    pub scrollback: usize,
    pub shell: String,
    /// Block chrome visibility (command header inside each block).
    pub block_headers: bool,
    /// Blank the shell prompt so gterm's input box owns the visuals.
    /// Off by default: prompt frameworks (powerlevel10k, starship, ...)
    /// can fight a forced blank prompt and spin redrawing.
    pub blank_prompt: bool,
    /// Minimal UI: skip the top bar, sidebar and file viewer; just the
    /// block view full-bleed. For diagnosing with-chrome vs without.
    pub minimal_ui: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font_family: "SF Mono".to_string(),
            font_size: 13.0,
            theme: "dark".to_string(),
            scrollback: 10_000,
            shell: "zsh".to_string(),
            block_headers: true,
            blank_prompt: false,
            minimal_ui: false,
        }
    }
}

/// Only the fields present in the file; the rest keep defaults.
#[derive(Debug, Default, Deserialize, Serialize)]
struct ConfigFile {
    font_family: Option<String>,
    font_size: Option<f32>,
    theme: Option<String>,
    scrollback: Option<usize>,
    shell: Option<String>,
    block_headers: Option<bool>,
    blank_prompt: Option<bool>,
    minimal_ui: Option<bool>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: ConfigFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut cfg = Config::default();
        if let Some(v) = file.font_family {
            if !v.trim().is_empty() {
                cfg.font_family = v;
            }
        }
        if let Some(v) = file.font_size {
            cfg.font_size = v.clamp(1.0, 128.0);
        }
        if let Some(v) = file.theme {
            if !v.trim().is_empty() {
                cfg.theme = v;
            }
        }
        if let Some(v) = file.scrollback {
            cfg.scrollback = v.clamp(100, 100_000);
        }
        if let Some(v) = file.shell {
            if !v.trim().is_empty() {
                cfg.shell = v;
            }
        }
        if let Some(v) = file.block_headers {
            cfg.block_headers = v;
        }
        if let Some(v) = file.blank_prompt {
            cfg.blank_prompt = v;
        }
        if let Some(v) = file.minimal_ui {
            cfg.minimal_ui = v;
        }
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_with_empty_file() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn parses_partial_overrides() {
        let cfg = Config::parse("font_size = 15.5\ntheme = \"dark\"\n").unwrap();
        assert_eq!(cfg.font_size, 15.5);
        assert_eq!(cfg.font_family, "SF Mono");
        assert_eq!(cfg.scrollback, 10_000);
    }

    #[test]
    fn clamps_insane_values() {
        let cfg = Config::parse("font_size = 500.0\nscrollback = 2\n").unwrap();
        assert_eq!(cfg.font_size, 128.0);
        assert_eq!(cfg.scrollback, 100);
    }

    #[test]
    fn rejects_garbage() {
        assert!(Config::parse("this is = = not toml [[[").is_err());
    }
}
