use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;

use crate::commands::apply;
use crate::config::Config;
use crate::error::Error;
use crate::os::Os;
use crate::registry;
use crate::style::Icons;

pub fn run(
    dotfiles_override: Option<&Path>,
    tools: &[String],
    then_apply: bool,
    dry_run: bool,
    force_on_apply: bool,
    icons: Icons,
) -> Result<ExitCode> {
    let cfg_path = Config::default_path()?;
    let mut cfg = Config::load(&cfg_path)?;
    let root = super::util::effective_root(&cfg, dotfiles_override)?;
    let reg = registry::load(&root)?;

    for t in tools {
        if !reg.tools.contains_key(t) {
            return Err(Error::UnknownTool {
                name: t.clone(),
                available: super::util::sorted_keys(&reg),
            }
            .into());
        }
    }

    let mut added = vec![];
    let mut skipped = vec![];
    for t in tools {
        if cfg.enable(t) {
            added.push(t.clone());
        } else {
            skipped.push(t.clone());
        }
    }

    if !dry_run {
        cfg.save()?;
    }

    let enabled = if dry_run { "would enable" } else { "enabled" };
    for t in &added {
        println!("{enabled} {t}");
    }
    for t in &skipped {
        println!("already enabled: {t}");
    }

    if then_apply {
        return apply::run_with(
            &cfg,
            dotfiles_override,
            tools,
            apply::ApplyOptions {
                force: force_on_apply,
                dry_run,
                relink: false,
            },
            icons,
        );
    }

    let is_for_this_os = |t: &String| reg.tools[t].supports(Os::current());
    let named: BTreeSet<&String> = tools.iter().collect();
    for t in named.into_iter().filter(|t| !is_for_this_os(t)) {
        println!("note: `{t}` is not for this OS; `dotfm apply` skips it here.");
    }
    if added.iter().any(is_for_this_os) && !dry_run {
        println!("run `dotfm apply` to create symlinks.");
    }
    Ok(ExitCode::SUCCESS)
}
