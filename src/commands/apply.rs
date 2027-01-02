use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result};

use crate::config::Config;
use crate::error::Error;
use crate::link::{self, Change, Places};
use crate::os::{self, Os};
use crate::registry::{Registry, ResolvedLink, Tool};
use crate::style::Icons;

/// Switches of one `apply` run, as typed on the command line.
#[derive(Clone, Copy, Debug, Default)]
pub struct ApplyOptions {
    pub force: bool,
    pub dry_run: bool,
    pub relink: bool,
}

pub fn run(
    dotfiles_override: Option<&Path>,
    tools_filter: &[String],
    opts: ApplyOptions,
    icons: Icons,
) -> Result<ExitCode> {
    let cfg_path = Config::default_path()?;
    let cfg = Config::load(&cfg_path)?;
    let root = super::util::effective_root(&cfg, dotfiles_override)?;
    let reg = super::util::load_registry(&root)?;
    run_with(&cfg, &root, &reg, tools_filter, opts, icons)
}

/// Apply against `cfg` as it is in memory, saved or not: `add --apply` under
/// `--dry-run` previews the enabled list it would have written.
pub fn run_with(
    cfg: &Config,
    root: &Path,
    reg: &Registry,
    tools_filter: &[String],
    opts: ApplyOptions,
    icons: Icons,
) -> Result<ExitCode> {
    let current_os = Os::current();

    let enabled = cfg.enabled();
    let targets: Vec<&String> = if tools_filter.is_empty() {
        enabled.iter().collect()
    } else {
        for t in tools_filter {
            if !enabled.contains(t) {
                if !reg.tools.contains_key(t) {
                    return Err(super::util::unknown_tool(reg, t).into());
                }
                return Err(Error::NotEnabled { name: t.clone() }.into());
            }
        }
        tools_filter.iter().collect()
    };

    if targets.is_empty() {
        println!("no tools enabled. use `dotfm add <tool>` first.");
        return Ok(ExitCode::SUCCESS);
    }

    let planned = planned_links(reg, &enabled, root, current_os);
    let mut failed = 0usize;

    for name in &targets {
        let Some(tool) = reg.tools.get(name.as_str()) else {
            eprintln!("warning: tool `{name}` not found in registry; skipping");
            failed += 1;
            continue;
        };
        if !tool.supports(current_os) {
            println!("skip {name} (no support for {})", current_os.as_str());
            continue;
        }

        println!("{} {name}", icons.tool_header);
        let ok = apply_tool(
            tool,
            contradictions(&planned, name),
            root,
            current_os,
            opts,
            icons,
        )
        .map_err(|e| {
            eprintln!("  ! {name}: {e:#}");
        })
        .is_ok();
        if !ok {
            failed += 1;
        }
    }

    if failed > 0 {
        eprintln!("{failed} tool(s) failed");
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

struct Planned<'a> {
    tool: &'a str,
    link: ResolvedLink,
    place: PathBuf,
}

/// The links of the enabled tools for this OS. A link whose destination cannot be used is left out; applying its own tool reports it.
fn planned_links<'a>(
    reg: &Registry,
    enabled: &'a [String],
    root: &Path,
    current_os: Os,
) -> Vec<Planned<'a>> {
    let links_of = |name: &'a String| {
        let tool = reg.tools.get(name).filter(|t| t.supports(current_os));
        let links = tool.into_iter().flat_map(|tool| &tool.links);
        links
            .filter_map(|link| link.resolve(root, current_os, os::expand).ok().flatten())
            .flatten()
            .map(move |link| Planned {
                tool: name,
                place: link::place_on_disk(&link.dst),
                link,
            })
    };
    enabled.iter().flat_map(links_of).collect()
}

fn contradictions(planned: &[Planned], tool: &str) -> Vec<Error> {
    let other_source = |(at, own): (usize, &Planned)| {
        let told_already = |before: usize, other: &Planned| other.tool == tool && before < at;
        let (_, other) = planned.iter().enumerate().find(|(before, other)| {
            other.place == own.place
                && !told_already(*before, other)
                && !link::paths_equal(&other.link.src, &own.link.src)
        })?;
        Some(Error::TwoSources {
            path: own.link.dst.clone(),
            src: own.link.src.clone(),
            tool: other.tool.to_string(),
            other: other.link.src.clone(),
        })
    };
    let all = planned.iter().enumerate();
    all.filter(|(_, link)| link.tool == tool)
        .filter_map(other_source)
        .collect()
}

fn apply_tool(
    tool: &Tool,
    contradictions: Vec<Error>,
    root: &Path,
    current_os: Os,
    opts: ApplyOptions,
    icons: Icons,
) -> Result<()> {
    let mut items = Vec::new();
    for link in &tool.links {
        let resolved = link.resolve(root, current_os, os::expand)?;
        items.extend(resolved.into_iter().flatten());
    }

    for item in &items {
        link::log_what_is_there(&item.src, &item.dst);
    }

    let homes = os::home_folders();
    let places = Places {
        dotfiles_root: root,
        homes: &homes,
    };
    let cannot_be_made = items
        .iter()
        .filter_map(|item| ensure_link(item, places, opts.force, true, opts.relink).err());
    let blocked: Vec<String> = contradictions
        .into_iter()
        .map(anyhow::Error::from)
        .chain(cannot_be_made)
        .map(|e| format!("{e:#}"))
        .collect();
    if !blocked.is_empty() {
        anyhow::bail!(
            "no link of this tool was changed; {} blocked:\n      {}",
            blocked.len(),
            blocked.join("\n      ")
        );
    }

    for item in &items {
        let change = ensure_link(item, places, opts.force, opts.dry_run, opts.relink)?;
        let badge = match change {
            Change::Noop => icons.noop,
            Change::Created => icons.link,
            Change::Updated => icons.relink,
            Change::BackedUpAndReplaced => icons.backup,
            Change::Removed => icons.removed,
            Change::Skipped { .. } => icons.skipped,
        };
        println!("  {badge}  {}", item.dst.display());
    }

    // script delegation (run only if no explicit links)
    if let Some(script_map) = &tool.script {
        if let Some(script_rel) = script_map.pick(current_os) {
            let script_path = root.join(script_rel);
            if opts.dry_run {
                println!("  would run script: {}", script_path.display());
            } else {
                run_script(&script_path, current_os)?;
            }
        }
    }

    // post_apply hooks
    for hook in &tool.post_apply {
        if !hook.applies_to(current_os) {
            continue;
        }
        if hook.run.is_empty() {
            continue;
        }
        if opts.dry_run {
            println!("  would run: {}", hook.run.join(" "));
            continue;
        }
        println!("  hook: {}", hook.run.join(" "));
        let status = Command::new(&hook.run[0])
            .args(&hook.run[1..])
            .status()
            .with_context(|| format!("spawning {}", hook.run[0]))?;
        if !status.success() {
            anyhow::bail!("hook failed: {}", hook.run.join(" "));
        }
    }

    Ok(())
}

/// `link::ensure` for one resolved link, refusing a source that is missing.
fn ensure_link(
    item: &ResolvedLink,
    places: Places,
    force: bool,
    dry_run: bool,
    relink: bool,
) -> Result<Change> {
    if item.source_is_gone() {
        anyhow::bail!("src does not exist: {}", item.src.display());
    }
    link::ensure(&item.src, &item.dst, places, force, dry_run, relink)
        .with_context(|| format!("link {} -> {}", item.dst.display(), item.src.display()))
}

fn run_script(script: &Path, os: Os) -> Result<()> {
    let status = match os {
        Os::Windows => Command::new("pwsh")
            .args(["-NoLogo", "-NoProfile", "-File"])
            .arg(script)
            .status()
            .with_context(|| format!("spawning pwsh for {}", script.display()))?,
        Os::Linux => Command::new("bash")
            .arg(script)
            .status()
            .with_context(|| format!("spawning bash for {}", script.display()))?,
    };
    if !status.success() {
        anyhow::bail!("script {} exited {}", script.display(), status);
    }
    Ok(())
}
