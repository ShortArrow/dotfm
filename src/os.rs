use std::path::PathBuf;

use anyhow::Result;

use crate::error::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }
}

/// Expand `$VAR`, `${VAR}`, and a leading `~` that stands alone or is followed by a path separator.
///
/// In addition to the environment, falls back to sensible defaults:
/// - `$XDG_CONFIG_HOME` -> `$HOME/.config` (or `$USERPROFILE/.config` on Windows) if unset
/// - `~` -> `$HOME` (or `$USERPROFILE` on Windows)
pub fn expand(path: &str) -> Result<PathBuf> {
    let mut out = shellexpand::env_with_context(path, |var| {
        value_or_fallback(var)
            .map(Some)
            .ok_or_else(|| Error::VariableNotSet { name: var.into() })
    })
    .map_err(|e| e.cause)?
    .into_owned();

    if begins_with_the_home_folder(&out) {
        let home = home_dir_string()
            .ok_or_else(|| anyhow::anyhow!("cannot expand ~ without HOME/USERPROFILE"))?;
        out.replace_range(..1, &home);
    }

    Ok(PathBuf::from(out))
}

fn value_or_fallback(var: &str) -> Option<String> {
    std::env::var(var).ok().or_else(|| match var {
        "XDG_CONFIG_HOME" => {
            let config = PathBuf::from(home_dir_string()?).join(".config");
            Some(config.to_string_lossy().into_owned())
        }
        "HOME" | "USERPROFILE" => home_dir_string(),
        _ => None,
    })
}

fn begins_with_the_home_folder(path: &str) -> bool {
    path.strip_prefix('~')
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(std::path::is_separator))
}

pub fn home_folders() -> Vec<PathBuf> {
    ["HOME", "USERPROFILE"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect()
}

fn home_dir_string() -> Option<String> {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_home_tilde() {
        // SAFETY: single-threaded test; no other test touches HOME here.
        unsafe {
            std::env::set_var("HOME", "/home/me");
        }
        let p = expand("~/foo").unwrap();
        assert!(p.to_string_lossy().starts_with("/home/me"));
    }

    #[test]
    fn expand_env_var() {
        unsafe {
            std::env::set_var("DOTFM_TEST_VAR", "/tmp/x");
        }
        let p = expand("$DOTFM_TEST_VAR/y").unwrap();
        assert_eq!(p, PathBuf::from("/tmp/x/y"));
    }

    #[test]
    fn expand_xdg_fallback() {
        unsafe {
            std::env::remove_var("XDG_CONFIG_HOME");
            std::env::set_var("HOME", "/home/me");
        }
        let p = expand("$XDG_CONFIG_HOME/app").unwrap();
        assert_eq!(p, PathBuf::from("/home/me/.config/app"));
    }
}
