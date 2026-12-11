//! Pure SSH target parsing: destination strings and `~/.ssh/config` files.
//! No I/O — file loading happens in `client.rs`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub user: Option<String>,
    pub host: String,
    pub port: u16,
}

/// Parses destination strings like `host`, `user@host`, `user@host:2222`.
pub fn parse_target(dest: &str) -> Result<SshTarget, String> {
    let dest = dest.trim();
    if dest.is_empty() {
        return Err("empty destination".to_string());
    }
    let (user, rest) = match dest.split_once('@') {
        Some((u, r)) => {
            if u.is_empty() || r.is_empty() {
                return Err(format!("invalid destination '{dest}'"));
            }
            (Some(u.to_string()), r)
        }
        None => (None, dest),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => {
            let port = p.parse::<u16>().map_err(|_| format!("bad port '{p}'"))?;
            if port == 0 {
                return Err("port 0 is invalid".to_string());
            }
            (h, port)
        }
        None => (rest, 22),
    };
    if host.is_empty() {
        return Err(format!("invalid destination '{dest}'"));
    }
    Ok(SshTarget {
        user,
        host: host.to_string(),
        port,
    })
}

/// One `Host` block from an ssh_config file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshConfigEntry {
    pub patterns: Vec<String>,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshConfig {
    pub entries: Vec<SshConfigEntry>,
}

/// Fully resolved connection parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTarget {
    pub user: String,
    pub host: String,
    pub port: u16,
    pub identity_files: Vec<String>,
}

impl SshConfig {
    /// Parses an ssh_config file body. Supports Host, HostName, User, Port,
    /// IdentityFile (repeatable). Unknown directives and comments are ignored,
    /// matching OpenSSH's tolerance.
    pub fn parse(text: &str) -> SshConfig {
        let mut entries = Vec::new();
        let mut current: Option<SshConfigEntry> = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = match line.split_once(['=', ' ']) {
                Some((k, v)) => (k.trim(), v.trim()),
                None => continue,
            };
            let value = value.trim_matches('"');
            match key.to_ascii_lowercase().as_str() {
                "host" => {
                    if let Some(e) = current.take() {
                        entries.push(e);
                    }
                    current = Some(SshConfigEntry {
                        patterns: value.split_whitespace().map(str::to_string).collect(),
                        ..Default::default()
                    });
                }
                "hostname" => {
                    if let Some(e) = current.as_mut() {
                        e.hostname = Some(value.to_string());
                    }
                }
                "user" => {
                    if let Some(e) = current.as_mut() {
                        e.user = Some(value.to_string());
                    }
                }
                "port" => {
                    if let Some(e) = current.as_mut() {
                        e.port = value.parse().ok();
                    }
                }
                "identityfile" => {
                    if let Some(e) = current.as_mut() {
                        e.identity_files.push(value.to_string());
                    }
                }
                _ => {}
            }
        }
        if let Some(e) = current.take() {
            entries.push(e);
        }
        SshConfig { entries }
    }

    /// First matching entry wins (OpenSSH semantics); later options in the
    /// file would normally accumulate, but first-match is enough for MVP use.
    pub fn lookup(&self, host: &str) -> Option<&SshConfigEntry> {
        self.entries
            .iter()
            .find(|e| e.patterns.iter().any(|p| glob_match(p, host)))
    }
}

/// Applies an ssh_config: expands aliases and fills defaults.
pub fn resolve(
    dest: &str,
    config: &SshConfig,
    default_user: &str,
) -> Result<ResolvedTarget, String> {
    let target = parse_target(dest)?;
    // The host part of the destination may itself be an ssh_config alias.
    let entry = config.lookup(&target.host);
    let entry_host = entry.and_then(|e| e.hostname.clone());
    let host = match entry_host {
        Some(h) => h,
        None => target.host.clone(),
    };
    // An explicitly typed port always wins; otherwise config, then 22.
    let explicit_port = dest
        .split('@')
        .next_back()
        .map(|h| h.contains(':'))
        .unwrap_or(false);
    let port = if explicit_port {
        target.port
    } else {
        entry.and_then(|e| e.port).unwrap_or(target.port)
    };
    let user = target
        .user
        .or_else(|| entry.and_then(|e| e.user.clone()))
        .unwrap_or_else(|| default_user.to_string());
    let mut identity_files = entry.map(|e| e.identity_files.clone()).unwrap_or_default();
    if identity_files.is_empty() {
        identity_files = vec!["~/.ssh/id_ed25519".to_string(), "~/.ssh/id_rsa".to_string()];
    }
    Ok(ResolvedTarget {
        user,
        host,
        port,
        identity_files,
    })
}

/// Minimal glob for ssh_config Host patterns: `*`, `?` and literal chars.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    fn go(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        match p[0] {
            '*' => go(&p[1..], t) || (!t.is_empty() && go(p, &t[1..])),
            '?' => !t.is_empty() && go(&p[1..], &t[1..]),
            c => !t.is_empty() && t[0] == c && go(&p[1..], &t[1..]),
        }
    }
    go(&p, &t)
}

/// Expands a leading `~` using the given home dir.
pub fn expand_home(path: &str, home: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if path == "~" {
        home.to_string()
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_destination_forms() {
        assert_eq!(
            parse_target("server1").unwrap(),
            SshTarget {
                user: None,
                host: "server1".into(),
                port: 22
            }
        );
        assert_eq!(
            parse_target("gabe@box.internal").unwrap(),
            SshTarget {
                user: Some("gabe".into()),
                host: "box.internal".into(),
                port: 22
            }
        );
        assert_eq!(
            parse_target("gabe@box.internal:2222").unwrap(),
            SshTarget {
                user: Some("gabe".into()),
                host: "box.internal".into(),
                port: 2222
            }
        );
        assert!(parse_target("").is_err());
        assert!(parse_target("@host").is_err());
        assert!(parse_target("user@").is_err());
        assert!(parse_target("user@host:abc").is_err());
        assert!(parse_target("user@host:0").is_err());
    }

    #[test]
    fn parses_ssh_config() {
        let cfg = SshConfig::parse(
            r#"
# comment
Host home
  HostName 192.168.1.10
  User gabe
  IdentityFile ~/.ssh/home_key

Host *.prod.internal
  User deploy
  Port 2200
  IdentityFile ~/.ssh/prod_a
  IdentityFile ~/.ssh/prod_b
"#,
        );
        assert_eq!(cfg.entries.len(), 2);
        let home = cfg.lookup("home").unwrap();
        assert_eq!(home.hostname.as_deref(), Some("192.168.1.10"));
        assert_eq!(home.user.as_deref(), Some("gabe"));
        let prod = cfg.lookup("web1.prod.internal").unwrap();
        assert_eq!(prod.user.as_deref(), Some("deploy"));
        assert_eq!(prod.port, Some(2200));
        assert_eq!(prod.identity_files.len(), 2);
        assert!(cfg.lookup("web1.dev.internal").is_none());
    }

    #[test]
    fn resolves_through_config() {
        let cfg =
            SshConfig::parse("Host home\n  HostName 192.168.1.10\n  User gabe\n  Port 2222\n");
        let r = resolve("home", &cfg, "me").unwrap();
        assert_eq!(r.host, "192.168.1.10");
        assert_eq!(r.user, "gabe");
        assert_eq!(r.port, 2222);

        let r2 = resolve("gabe@other:2200", &cfg, "me").unwrap();
        assert_eq!(r2.host, "other");
        assert_eq!(r2.user, "gabe");
        assert_eq!(r2.port, 2200);

        let r3 = resolve("plain.example", &cfg, "me").unwrap();
        assert_eq!(r3.user, "me");
        assert_eq!(r3.port, 22);
        assert_eq!(
            r3.identity_files,
            vec!["~/.ssh/id_ed25519", "~/.ssh/id_rsa"]
        );
    }

    #[test]
    fn glob_matches_ssh_patterns() {
        assert!(glob_match("*.prod.internal", "web1.prod.internal"));
        assert!(glob_match("home", "home"));
        assert!(glob_match("?", "x"));
        assert!(!glob_match("?", "xy"));
        assert!(!glob_match("*.prod", "web1.dev"));
        assert!(glob_match("*", "anything"));
    }

    #[test]
    fn expands_home() {
        assert_eq!(
            expand_home("~/.ssh/id_rsa", "/home/g"),
            "/home/g/.ssh/id_rsa"
        );
        assert_eq!(expand_home("~", "/home/g"), "/home/g");
        assert_eq!(expand_home("/abs/path", "/home/g"), "/abs/path");
    }
}
