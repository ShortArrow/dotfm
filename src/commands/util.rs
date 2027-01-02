use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::Config;
use crate::error::Error;
use crate::registry::{self, Registry, ResolvedLink};
use crate::style::Icons;

/// Resolve dotfiles root: `--dotfiles` flag wins over `config.toml`.
pub fn effective_root(cfg: &Config, override_: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = override_ {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()?.join(p)
        };
        return Ok(abs);
    }
    cfg.dotfiles_root()
}

pub fn load_registry(root: &Path) -> Result<Registry> {
    let path = root.join(registry::FILE_NAME);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    for key in registry::unknown_keys(&text) {
        eprintln!(
            "warning: dotfm does not know the key `{key}` in {}, so it has no effect; check its spelling, or update dotfm",
            path.display()
        );
    }
    registry::load(root)
}

pub fn unknown_tool(reg: &Registry, name: &str) -> Error {
    Error::UnknownTool {
        name: name.to_string(),
        available: sorted_keys(reg),
    }
}

fn sorted_keys(reg: &Registry) -> String {
    let mut keys: Vec<&String> = reg.tools.keys().collect();
    keys.sort();
    keys.iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The line `status`, `diff` and `doctor` print for a link whose source is
/// gone; `owner` is what `doctor` puts before the destination (`foo: `).
pub fn gone_line(icons: Icons, owner: &str, link: &ResolvedLink) -> String {
    format!(
        "  {}  {owner}{} (source is missing: {})",
        icons.gone,
        link.dst.display(),
        link.src.display()
    )
}
