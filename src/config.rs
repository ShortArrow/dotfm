use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use toml_edit::{Array, DocumentMut, Item, Value, value};

use crate::error::Error;
use crate::os;

/// In-memory representation of `~/.config/dotfm/config.toml` with format preservation.
#[derive(Debug)]
pub struct Config {
    pub path: PathBuf,
    doc: DocumentMut,
}

impl Config {
    /// Default location: `$XDG_CONFIG_HOME/dotfm/config.toml`,
    /// falling back to `$HOME/.config/dotfm/config.toml`
    /// (or `$USERPROFILE/.config/dotfm/config.toml` on Windows when `HOME` is unset or empty).
    ///
    /// Can be overridden for testing with the `DOTFM_CONFIG` environment variable.
    pub fn default_path() -> Result<PathBuf> {
        if let Some(p) = os::variable("DOTFM_CONFIG") {
            return Ok(PathBuf::from(p));
        }
        os::expand("$XDG_CONFIG_HOME/dotfm/config.toml")
    }

    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(Error::ConfigMissing {
                path: path.to_path_buf(),
            }
            .into());
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let doc: DocumentMut = text
            .parse()
            .with_context(|| format!("parsing {}", path.display()))?;
        if let Some(found) = what_enabled_holds_instead_of_strings(&doc) {
            return Err(Error::EnabledNotStrings {
                path: path.to_path_buf(),
                found,
            }
            .into());
        }
        Ok(Self {
            path: path.to_path_buf(),
            doc,
        })
    }

    pub fn create(path: &Path, dotfiles_root: &Path, force: bool) -> Result<Self> {
        if path.exists() && !force {
            return Err(Error::ConfigExists {
                path: path.to_path_buf(),
            }
            .into());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut doc = DocumentMut::new();
        doc["dotfiles_root"] = value(dotfiles_root.to_string_lossy().into_owned());
        doc["enabled"] = Item::Value(Value::Array(Array::new()));
        write_file(path, |file| file.write_all(doc.to_string().as_bytes()))?;
        Ok(Self {
            path: path.to_path_buf(),
            doc,
        })
    }

    pub fn save(&self) -> Result<()> {
        write_file(&self.path, |file| {
            file.write_all(self.doc.to_string().as_bytes())
        })
    }

    /// Returns the folder named by `dotfiles_root`. Expands ~ and variables
    /// in values that are not full paths. Returns an error when the key is
    /// absent or not a string, or when the result is not a full path.
    pub fn dotfiles_root(&self) -> Result<PathBuf> {
        let Some(value) = self.doc.get("dotfiles_root").and_then(Item::as_str) else {
            return Err(Error::DotfilesRootMissing {
                path: self.path.clone(),
            }
            .into());
        };
        let written = PathBuf::from(value);
        if written.has_root() {
            return Ok(written);
        }
        let expanded = os::expand(value).with_context(|| {
            format!(
                "in the file {}, `dotfiles_root` is \"{value}\", which cannot be used",
                self.path.display()
            )
        })?;
        if !expanded.has_root() {
            return Err(Error::DotfilesRootRelative {
                path: self.path.clone(),
                value: value.to_string(),
            }
            .into());
        }
        Ok(expanded)
    }

    pub fn set_dotfiles_root(&mut self, path: &Path) {
        self.doc["dotfiles_root"] = value(path.to_string_lossy().into_owned());
    }

    pub fn enabled(&self) -> Vec<String> {
        let Some(array) = self.doc.get("enabled").and_then(|i| i.as_array()) else {
            return vec![];
        };
        array
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect()
    }

    /// Returns true if the tool was newly added, false if already present.
    pub fn enable(&mut self, tool: &str) -> bool {
        let array = self.ensure_enabled_array();
        if array_contains_str(array, tool) {
            return false;
        }
        array.push(tool);
        sort_array(array);
        true
    }

    /// Returns true if the tool was removed, false if not present.
    pub fn disable(&mut self, tool: &str) -> bool {
        let array = self.ensure_enabled_array();
        let mut removed = false;
        let mut i = 0;
        while i < array.len() {
            if array.get(i).and_then(|v| v.as_str()) == Some(tool) {
                array.remove(i);
                removed = true;
            } else {
                i += 1;
            }
        }
        removed
    }

    fn ensure_enabled_array(&mut self) -> &mut Array {
        if !self.doc.contains_key("enabled") {
            self.doc["enabled"] = Item::Value(Value::Array(Array::new()));
        }
        self.doc["enabled"]
            .as_array_mut()
            .expect("enabled is array")
    }
}

/// Returns, in words for an error (`it is a string`, `entry 2 is an integer`),
/// what the `enabled` key holds where an array of strings is required; `None`
/// when the key is absent or is such an array. `Config::load` refuses any
/// other config, so that the methods `enabled`, `enable` and `disable` never
/// meet one.
fn what_enabled_holds_instead_of_strings(doc: &DocumentMut) -> Option<String> {
    let enabled = doc.get("enabled")?;
    let Some(array) = enabled.as_array() else {
        return Some(format!("it is {}", with_article(enabled.type_name())));
    };
    let (at, entry) = array.iter().enumerate().find(|(_, v)| !v.is_str())?;
    Some(format!(
        "entry {} is {}",
        at + 1,
        with_article(entry.type_name())
    ))
}

fn with_article(type_name: &str) -> String {
    let article = if type_name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {type_name}")
}

/// Give the file at `path` the content that `fill` writes, or leave it as it
/// was: the content goes to a second file in the same folder, which takes the
/// place of the first in one step once it is complete.
///
/// A symlink at `path` is kept and the file it points to is replaced. A file
/// that may not be written is not replaced. The new file keeps the old one's
/// permissions and owner.
///
/// Where the file has a second name (a hard link), or the second file cannot
/// be made, made like the first, or moved into its place, the file is written
/// in place instead, and a write that is cut short there leaves it cut short.
/// Once content has gone to the second file, a failure to write or to flush
/// it is an error and the first file is not touched.
fn write_file(path: &Path, fill: impl Fn(&mut File) -> std::io::Result<()>) -> Result<()> {
    write_file_flushed_by(path, fill, File::sync_all)
}

/// `write_file`, with the step that makes the second file reach the disk
/// given as `flush`.
fn write_file_flushed_by(
    path: &Path,
    fill: impl Fn(&mut File) -> std::io::Result<()>,
    flush: impl Fn(&File) -> std::io::Result<()>,
) -> Result<()> {
    let target = file_behind(path);
    let staged = staging_path(&target);
    let written = match replace(&target, &staged, &fill, flush) {
        Ok(Replaced::Yes) => Ok(()),
        Ok(Replaced::NotPossible) => File::create(&target).and_then(|mut file| fill(&mut file)),
        Err(error) => Err(error),
    };
    let _ = std::fs::remove_file(&staged);
    written.with_context(|| format!("writing {}", path.display()))
}

#[derive(Debug, PartialEq)]
enum Replaced {
    Yes,
    NotPossible,
}

fn replace(
    target: &Path,
    staged: &Path,
    fill: impl Fn(&mut File) -> std::io::Result<()>,
    flush: impl Fn(&File) -> std::io::Result<()>,
) -> std::io::Result<Replaced> {
    let old = match OpenOptions::new().write(true).open(target) {
        Ok(existing) if has_other_names(&existing)? => return Ok(Replaced::NotPossible),
        Ok(existing) => Some(existing.metadata()?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let _ = std::fs::remove_file(staged);
    let Ok(mut file) = create_staged(staged, old.is_some()) else {
        return Ok(Replaced::NotPossible);
    };
    if let Some(old) = old {
        let like_the_old =
            keep_owner(&file, &old).and_then(|()| file.set_permissions(old.permissions()));
        if like_the_old.is_err() {
            return Ok(Replaced::NotPossible);
        }
    }
    fill(&mut file)?;
    flush(&file)?;
    drop(file);
    match std::fs::rename(staged, target) {
        Ok(()) => Ok(Replaced::Yes),
        Err(_) => Ok(Replaced::NotPossible),
    }
}

/// Create the second file. With `private`, nobody but its owner may open it
/// until it is given the permissions of the file it replaces.
fn create_staged(staged: &Path, private: bool) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    options.open(staged)
}

/// Whether the file is reached by a second name (a hard link), which a
/// replacement would leave with the old text.
#[cfg(unix)]
fn has_other_names(old: &File) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(old.metadata()?.nlink() > 1)
}

#[cfg(windows)]
fn has_other_names(old: &File) -> std::io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for as long as `old` is borrowed, and
    // `information` is a valid place for the one structure the call writes.
    let answered = unsafe { GetFileInformationByHandle(old.as_raw_handle(), &mut information) };
    if answered == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(information.nNumberOfLinks > 1)
}

#[cfg(unix)]
fn keep_owner(file: &File, old: &std::fs::Metadata) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let new = file.metadata()?;
    if (new.uid(), new.gid()) == (old.uid(), old.gid()) {
        return Ok(());
    }
    std::os::unix::fs::fchown(file, Some(old.uid()), Some(old.gid()))
}

#[cfg(not(unix))]
fn keep_owner(_file: &File, _old: &std::fs::Metadata) -> std::io::Result<()> {
    Ok(())
}

/// The file that `path` names once the symlinks at `path` itself are followed.
/// The file need not exist.
fn file_behind(path: &Path) -> PathBuf {
    const MOST_LINKS_FOLLOWED: usize = 40;
    let mut file = path.to_path_buf();
    for _ in 0..MOST_LINKS_FOLLOWED {
        let Ok(pointed_to) = std::fs::read_link(&file) else {
            break;
        };
        file = match file.parent() {
            Some(folder) => folder.join(pointed_to),
            None => pointed_to,
        };
    }
    file
}

fn staging_path(target: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".tmp-{}", std::process::id()));
    target.with_file_name(name)
}

fn array_contains_str(array: &Array, needle: &str) -> bool {
    array.iter().any(|v| v.as_str() == Some(needle))
}

fn sort_array(array: &mut Array) {
    let mut items: Vec<String> = array
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    items.sort();
    array.clear();
    for item in items {
        array.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn create_load_roundtrip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let root = dir.path();
        let cfg = Config::create(&path, root, false).unwrap();
        assert_eq!(cfg.enabled(), Vec::<String>::new());
        assert_eq!(cfg.dotfiles_root().unwrap(), root);

        let cfg2 = Config::load(&path).unwrap();
        assert_eq!(cfg2.dotfiles_root().unwrap(), root);
    }

    #[test]
    fn enable_disable_preserves_format() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "# leading comment\ndotfiles_root = \"/tmp/d\"\nenabled = [\n    \"a\",\n    \"b\",\n]\n",
        )
        .unwrap();

        let mut cfg = Config::load(&path).unwrap();
        assert!(cfg.enable("c"));
        assert!(!cfg.enable("a"));
        assert!(cfg.disable("b"));
        assert!(!cfg.disable("missing"));
        cfg.save().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# leading comment"));
        assert_eq!(cfg.enabled(), vec!["a".to_string(), "c".to_string()]);
    }

    #[test]
    fn given_a_write_that_stops_part_way_when_the_config_is_written_then_the_old_file_is_whole_and_alone()
     {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "old and whole").unwrap();

        let stopped = write_file(&path, |file| {
            file.write_all(b"ha")?;
            Err(std::io::Error::other("the disk is full"))
        });

        let message = format!("{:#}", stopped.unwrap_err());
        assert!(message.contains("writing"), "{message}");
        assert!(message.contains("the disk is full"), "{message}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old and whole");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["config.toml"]);
    }

    #[test]
    fn given_a_flush_that_fails_when_the_config_is_written_then_the_old_file_is_whole_and_alone() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "old and whole").unwrap();

        let stopped = write_file_flushed_by(
            &path,
            |file| file.write_all(b"new"),
            |_| Err(std::io::Error::other("the disk is full")),
        );

        let message = format!("{:#}", stopped.unwrap_err());
        assert!(message.contains("writing"), "{message}");
        assert!(message.contains("the disk is full"), "{message}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old and whole");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["config.toml"]);
    }

    #[test]
    fn given_a_second_file_left_by_an_earlier_run_when_the_config_is_written_then_it_is_still_replaced()
     {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "old").unwrap();
        let staged = staging_path(&path);
        std::fs::write(&staged, "left by a run that was killed").unwrap();

        let replaced = replace(
            &path,
            &staged,
            |file| file.write_all(b"new"),
            File::sync_all,
        );

        assert_eq!(replaced.unwrap(), Replaced::Yes);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!staged.exists());
    }

    #[cfg(unix)]
    #[test]
    fn given_a_file_to_replace_when_the_second_file_is_made_then_only_its_owner_may_open_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();

        let file = create_staged(&dir.path().join("second"), true).unwrap();

        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}
