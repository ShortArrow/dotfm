use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result};

use crate::config::Config;
use crate::link::{self, Change};
use crate::os::{self, Os};
use crate::registry::{self, Registry};
use crate::style::Icons;

pub fn run(
    dotfiles_override: Option<&Path>,
    tools: &[String],
    dry_run: bool,
    icons: Icons,
) -> Result<ExitCode> {
    let cfg_path = Config::default_path()?;
    let mut cfg = Config::load(&cfg_path)?;
    let root = super::util::effective_root(&cfg, dotfiles_override)?;
    let reg = registry::load(&root)?;
    let enabled_before = cfg.enabled();
    let any_skipped = match remove_each(&mut cfg, tools, &reg, &root, dry_run, icons) {
        Ok(any_skipped) => any_skipped,
        Err(error) => {
            let something_was_removed = cfg.enabled() != enabled_before;
            if something_was_removed
                && !dry_run
                && let Err(unsaved) = cfg.save()
            {
                eprintln!("warning: the config was not saved: {unsaved:#}");
            }
            return Err(error);
        }
    };
    if !dry_run {
        cfg.save()?;
    }

    Ok(if any_skipped {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
}

/// Deletes the links of each named tool and disables it in `cfg`, stopping at
/// the first error. `cfg` then holds what was really removed, also after an
/// error: a tool whose links could not all be deleted stays enabled.
///
/// Returns whether any link was left in place.
fn remove_each(
    cfg: &mut Config,
    tools: &[String],
    reg: &Registry,
    root: &Path,
    dry_run: bool,
    icons: Icons,
) -> Result<bool> {
    let current_os = Os::current();
    let enabled = cfg.enabled();
    let mut any_skipped = false;

    for t in tools {
        if !enabled.contains(t) {
            println!("not enabled: {t}");
            continue;
        }
        let disabled = if dry_run { "would disable" } else { "disabled" };
        let Some(tool) = reg.tools.get(t) else {
            println!("not in registry anymore: {t}");
            println!(
                "the registry in use has no entry for {t}; dotfm cannot tell which links are {t}'s and deletes no link for it; links made for it earlier are not touched by this step."
            );
            cfg.disable(t);
            println!("{disabled} {t}");
            continue;
        };

        for link in &tool.links {
            let resolved = link
                .resolve(root, current_os, os::expand)
                .with_context(|| format!("resolving link for tool {t}"))?;
            let Some(items) = resolved else {
                continue;
            };
            for item in items {
                match link::remove_if_ours(&item.src, &item.dst, root, dry_run)? {
                    Change::Removed => println!("  {}  {}", icons.removed, item.dst.display()),
                    Change::Skipped { reason } => {
                        any_skipped = true;
                        println!("  {}  {} ({reason})", icons.skipped, item.dst.display());
                    }
                    other => println!("  {other:?}  {}", item.dst.display()),
                }
            }
        }

        if tool.script.is_some() && tool.unscript.is_none() {
            eprintln!(
                "warning: tool `{t}` uses `script =` with no `unscript`; manual cleanup may be required"
            );
        }

        cfg.disable(t);
        println!("{disabled} {t}");
    }

    Ok(any_skipped)
}
