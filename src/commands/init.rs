use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};

use crate::config::Config;
use crate::error::Error;
use crate::registry;

pub fn run(dotfiles: Option<&Path>, force: bool, dry_run: bool) -> Result<ExitCode> {
    let path = Config::default_path()?;
    let root = resolve_dotfiles_root(dotfiles)?;
    let replaced = what_force_replaces(&path, force);
    if dry_run {
        let exists = path.exists();
        if exists && !force {
            return Err(Error::ConfigExists { path }.into());
        }
        let verb = if exists { "replace" } else { "create" };
        println!("would {verb} {}", path.display());
        println!("  dotfiles_root = {}", root.display());
        replaced.tell(true);
        return Ok(ExitCode::SUCCESS);
    }
    let _cfg = Config::create(&path, &root, force)?;
    println!("created {}", path.display());
    println!("  dotfiles_root = {}", root.display());
    println!("run `dotfm add <tool>...` then `dotfm apply`.");
    replaced.tell(false);
    Ok(ExitCode::SUCCESS)
}

enum Replaced {
    NothingEnabled,
    Enabled(Vec<String>),
    Unreadable,
}

fn what_force_replaces(path: &Path, force: bool) -> Replaced {
    if !force || !path.is_file() {
        return Replaced::NothingEnabled;
    }
    match Config::load(path).map(|old| old.enabled()) {
        Ok(tools) if tools.is_empty() => Replaced::NothingEnabled,
        Ok(tools) => Replaced::Enabled(tools),
        Err(_) => Replaced::Unreadable,
    }
}

impl Replaced {
    fn tell(&self, dry_run: bool) {
        match (self, dry_run) {
            (Replaced::NothingEnabled, _) => {}
            (Replaced::Enabled(tools), false) => {
                let tools = tools.join(" ");
                println!("The enabled list is now empty; it held {tools}.");
                println!("Any links made for {tools} stay on disk; dotfm no longer manages them.");
                println!(
                    "To enable {tools} again, run `dotfm add {tools}`; this works only if the dotfiles folder's registry has every tool named."
                );
            }
            (Replaced::Enabled(tools), true) => {
                let tools = tools.join(" ");
                println!("The enabled list would be empty; it held {tools}.");
                println!(
                    "Any links made for {tools} would stay on disk; dotfm would no longer manage them."
                );
                println!(
                    "To enable {tools} again, run `dotfm add {tools}`; this works only if the dotfiles folder's registry has every tool named."
                );
            }
            (Replaced::Unreadable, false) => {
                println!(
                    "The old config could not be read, so dotfm cannot say which tools were enabled."
                );
                println!("Links made earlier stay on disk.");
            }
            (Replaced::Unreadable, true) => {
                println!(
                    "The old config could not be read, so dotfm cannot say which tools were enabled."
                );
                println!("Links made earlier would stay on disk.");
            }
        }
    }
}

/// Resolve the dotfiles root: explicit flag wins; otherwise cwd must contain dotfm.toml.
pub fn resolve_dotfiles_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().context("cwd")?.join(p)
        };
        // Sanity-check that the registry exists.
        registry::load(&abs)?;
        return Ok(abs);
    }
    let cwd = std::env::current_dir().context("cwd")?;
    if cwd.join("dotfm.toml").is_file() {
        return Ok(cwd);
    }
    Err(Error::DotfilesRootUnknown.into())
}
