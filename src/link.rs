use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};

use crate::error::Error;
use crate::registry;

/// Bounds link following so a loop of links ends.
const MOST_LINKS_FOLLOWED: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkState {
    Missing,
    /// A link that leads to the source, or an ordinary file or folder that is the very file or folder the source opens.
    CorrectLink,
    WrongLink {
        target: PathBuf,
    },
    ExistingFile,
    ExistingDir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Noop,
    Created,
    Updated,
    BackedUpAndReplaced,
    Removed,
    Skipped { reason: String },
}

/// Logs the destination, the source and what is at the destination, for `--verbose`. Looks at
/// the disk only when that log line is wanted.
pub fn log_what_is_there(src: &Path, dst: &Path) {
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    let state = match inspect(src, dst) {
        Ok(state) => state.to_string(),
        Err(error) => format!("cannot be looked at: {error}"),
    };
    let (src, dst) = (src.display(), dst.display());
    tracing::debug!("{dst}: {state} (source: {src})");
}

impl std::fmt::Display for LinkState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkState::Missing => write!(f, "nothing is there"),
            LinkState::CorrectLink => write!(f, "leads to the source"),
            LinkState::WrongLink { target } => {
                write!(f, "a link to {}, not to the source", target.display())
            }
            LinkState::ExistingFile => write!(f, "a file is in the way"),
            LinkState::ExistingDir => write!(f, "a folder is in the way"),
        }
    }
}

/// Inspect the destination path relative to the expected source.
pub fn inspect(src: &Path, dst: &Path) -> std::io::Result<LinkState> {
    let dst = &as_it_stands_on_disk(dst);
    match fs::symlink_metadata(dst) {
        Err(e) if nothing_is_there(&e) => Ok(LinkState::Missing),
        Err(e) => Err(e),
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                let actual = fs::read_link(dst)?;
                if leads_to(dst, &actual, src) {
                    Ok(LinkState::CorrectLink)
                } else {
                    Ok(LinkState::WrongLink { target: actual })
                }
            } else if is_the_same_file(src, dst) {
                Ok(LinkState::CorrectLink)
            } else if meta.is_dir() {
                Ok(LinkState::ExistingDir)
            } else {
                Ok(LinkState::ExistingFile)
            }
        }
    }
}

fn nothing_is_there(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    matches!(e.kind(), NotFound | NotADirectory)
}

fn leads_to(link: &Path, written: &Path, src: &Path) -> bool {
    let followed_from = if written.is_absolute() { written } else { link };
    paths_equal(followed_from, src)
}

fn is_the_same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

/// `Places` contains the dotfiles folder and the home folders. `ensure` and `remove_if_ours`
/// use them to tell the user's own dotfiles from what they may replace or delete.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    pub dotfiles_root: &'a Path,
    pub homes: &'a [PathBuf],
}

/// Ensure `dst` is a symlink pointing at `src`. Idempotent unless `relink`,
/// which re-creates a correct link under the current token: Windows records
/// the creator's redirection trust level in the link, and a process under the
/// Redirection Trust mitigation (an SSH session) follows only links made by
/// an elevated actor.
pub fn ensure(
    src: &Path,
    dst: &Path,
    places: Places,
    force: bool,
    dry_run: bool,
    relink: bool,
) -> Result<Change> {
    let state = inspect(src, dst).with_context(|| format!("inspecting {}", dst.display()))?;
    let entry = &as_it_stands_on_disk(dst);
    match state {
        LinkState::CorrectLink if !relink || is_on_the_way_to(src, entry) => Ok(Change::Noop),
        LinkState::Missing => {
            check_parent_can_exist(entry)?;
            if !dry_run {
                create_parent(entry)?;
                create_symlink(src, entry)?;
            }
            Ok(Change::Created)
        }
        _ if is_on_the_way_to(src, entry) => Err(would_take_away(src, dst)),
        _ if is_linked_into(places, entry) && !is_made_by_dotfm(entry) => match state {
            LinkState::CorrectLink => Ok(Change::Noop),
            LinkState::WrongLink { .. } => Err(Error::LinkInDotfiles {
                path: dst.to_path_buf(),
            }
            .into()),
            _ => Err(Error::DestinationInDotfiles {
                path: dst.to_path_buf(),
            }
            .into()),
        },
        LinkState::CorrectLink | LinkState::WrongLink { .. } => {
            if !dry_run && !replace_link(src, entry)? {
                return if state == LinkState::CorrectLink {
                    Ok(Change::Noop)
                } else {
                    Err(would_take_away(src, dst))
                };
            }
            Ok(Change::Updated)
        }
        LinkState::ExistingFile | LinkState::ExistingDir => {
            if !force {
                return Err(Error::DestinationOccupied {
                    path: dst.to_path_buf(),
                }
                .into());
            }
            let backup = backup_path(entry);
            if fs::symlink_metadata(&backup).is_ok() {
                return Err(Error::BackupOccupied {
                    path: dst.to_path_buf(),
                    backup,
                }
                .into());
            }
            if !dry_run {
                if !move_aside(src, entry, &backup).with_context(|| {
                    format!("backing up {} to {}", dst.display(), backup.display())
                })? {
                    return Err(would_take_away(src, dst));
                }
                or_put_back(create_symlink(src, entry), &backup, entry)?;
            }
            Ok(Change::BackedUpAndReplaced)
        }
    }
}

/// Fail when the nearest existing ancestor of `dst` is not a directory, so
/// that a dry run reports the parent the real run could not create.
fn check_parent_can_exist(dst: &Path) -> Result<()> {
    let nearest = dst
        .ancestors()
        .skip(1)
        .find(|p| fs::symlink_metadata(p).is_ok());
    match nearest {
        Some(p) if !p.is_dir() => Err(Error::ParentNotDirectory {
            path: dst.to_path_buf(),
            blocker: p.to_path_buf(),
        }
        .into()),
        _ => Ok(()),
    }
}

/// The path with every symlink on the way resolved. A path whose end does
/// not exist is resolved as far as it exists, and the rest is appended, so
/// that a file that is gone is still placed in the folder it was in.
///
/// `None` when the part that does not exist cannot be appended as it stands:
/// it holds a `..`, and where that leads is not known.
fn as_the_system_spells_it(path: &Path) -> Option<PathBuf> {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(resolved) = fs::canonicalize(existing) {
            return Some(
                missing
                    .iter()
                    .rev()
                    .fold(resolved, |so_far, name| so_far.join(name)),
            );
        }
        missing.push(existing.file_name()?);
        existing = existing.parent()?;
    }
}

/// Returns where the path written in `link` leads.
/// Returns `None` for every broken relative link on Windows whose folder is
/// reached through a link, whether or not its path contains `..`, because
/// Windows may count `..` differently through a symlink and a junction, and
/// dotfm does not try to tell.
fn where_it_leads(link: &Path, written: PathBuf) -> Option<PathBuf> {
    if written.is_absolute() {
        return Some(written);
    }
    if let Ok(end) = fs::canonicalize(link) {
        return Some(end);
    }
    let folder = link.parent()?;
    if cfg!(windows) && is_reached_through_a_link(folder) {
        return None;
    }
    Some(folder.join(written))
}

fn is_reached_through_a_link(folder: &Path) -> bool {
    folder
        .ancestors()
        .any(|f| fs::symlink_metadata(f).is_ok_and(|meta| meta.file_type().is_symlink()))
}

fn is_the_source_itself(src: &Path, dst: &Path) -> bool {
    link_entry(dst).is_some_and(|dst| link_entry(src) == Some(dst))
}

fn link_entry(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let folder = fs::canonicalize(path.parent()?).ok()?;
    Some((folder, fs::read_link(path).ok()?))
}

/// Whether replacing `dst` would take away `src`, because opening `src` goes through
/// the link `dst`, or the folder `dst` holds `src` or holds a link that opening
/// `src` goes through. This is only a hint: `..` behind a junction may be
/// counted differently on Windows; `move_aside` checks the disk.
fn is_on_the_way_to(src: &Path, dst: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(dst) else {
        return false;
    };
    if !meta.file_type().is_symlink() {
        let Ok(folder) = fs::canonicalize(dst) else {
            return false;
        };
        let holds_a_link_followed = || {
            links_followed_to_open(src)
                .iter()
                .filter_map(|link| link_entry(link))
                .any(|(holder, _)| holder.starts_with(&folder))
        };
        return fs::canonicalize(src).is_ok_and(|src| src.starts_with(&folder))
            || holds_a_link_followed();
    }
    let Some(entry) = link_entry(dst) else {
        return false;
    };
    links_followed_to_open(src).iter().any(|link| {
        have_the_same_name(link, dst) && link_entry(link).is_some_and(|other| other == entry)
    })
}

/// Whether the folder of `entry` is reached through a link that leads from outside the dotfiles
/// folder into it. Links on the path to the dotfiles folder or to a home folder are not counted.
fn is_linked_into(places: Places, entry: &Path) -> bool {
    let (Some(folder), Ok(inside)) = (entry.parent(), fs::canonicalize(places.dotfiles_root))
    else {
        return false;
    };
    let leads_inside = |path: &Path| fs::canonicalize(path).is_ok_and(|p| p.starts_with(&inside));
    let mut known = links_followed_to_open(places.dotfiles_root);
    known.extend(places.homes.iter().flat_map(|h| links_followed_to_open(h)));
    let as_written = folder.ancestors().filter(|f| fs::read_link(f).is_ok());
    let mut links = links_followed_to_open(folder);
    links.extend(as_written.map(Path::to_path_buf));
    leads_inside(folder)
        && links.iter().any(|link| {
            leads_inside(link)
                && !link.parent().is_some_and(leads_inside)
                && !known.iter().any(|other| is_the_same_link(link, other))
        })
}

/// Whether `entry` is treated as a link made by dotfm.
/// An absolute link is broken, or has the registry file in a folder on its written path.
/// A relative link is not treated as one made by dotfm, because `apply` writes full paths.
/// On Windows, a drive-less path beginning with `\` is absolute.
fn is_made_by_dotfm(entry: &Path) -> bool {
    let Ok(written) = fs::read_link(entry) else {
        return false;
    };
    let holds_a_registry = |folder: &Path| folder.join(registry::FILE_NAME).is_file();
    written.has_root()
        && (fs::metadata(entry).is_err() || written.ancestors().any(holds_a_registry))
}

fn is_the_same_link(a: &Path, b: &Path) -> bool {
    have_the_same_name(a, b) && link_entry(a).is_some_and(|a| link_entry(b) == Some(a))
}

fn have_the_same_name(a: &Path, b: &Path) -> bool {
    name_on_disk(a) == name_on_disk(b)
}

/// The path of the entry `path` names, without following a link there.
/// A slash at the end and, on Windows, `..`, are resolved, and the last name
/// is spelled as the folder stores it, so moving the entry away and back
/// restores its own name.
fn as_it_stands_on_disk(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match (path.parent(), name_on_disk(&path)) {
        (Some(folder), Some(name)) => entry_in(folder, &name),
        _ => fs::canonicalize(&path).unwrap_or(path),
    }
}

/// A path to compare destinations by: two destinations that are one place on
/// disk, as the folders stand now, have the same one. On Windows and macOS,
/// letter case does not count. The path itself need not exist.
pub fn place_on_disk(dst: &Path) -> PathBuf {
    let entry = as_it_stands_on_disk(dst);
    let place = match (entry.parent(), entry.file_name()) {
        (Some(folder), Some(name)) => folder_to_be(folder).join(name),
        _ => entry,
    };
    if cfg!(any(windows, target_os = "macos")) {
        PathBuf::from(place.to_string_lossy().to_lowercase())
    } else {
        place
    }
}

/// The folder with every symlink on the way resolved, even when a part of it
/// does not exist yet; a link that leads nowhere is kept as written. A `..`
/// after a part that does not exist leads back to the folder before it, as it
/// will when that part is made.
fn folder_to_be(folder: &Path) -> PathBuf {
    if let Some(resolved) = as_the_system_spells_it(folder) {
        return resolved;
    }
    folder
        .components()
        .fold(PathBuf::new(), |so_far, part| match part {
            Component::ParentDir if fs::symlink_metadata(&so_far).is_err() => {
                so_far.parent().map_or(so_far.clone(), Path::to_path_buf)
            }
            _ => {
                let next = so_far.join(part);
                fs::canonicalize(&next).unwrap_or(next)
            }
        })
}

fn entry_in(folder: &Path, name: &OsStr) -> PathBuf {
    let mut entry = folder.join("").into_os_string();
    entry.push(name);
    PathBuf::from(entry)
}

#[cfg(unix)]
fn name_on_disk(path: &Path) -> Option<OsString> {
    let written = path.file_name()?;
    let folder = path.parent()?;
    if fs::symlink_metadata(entry_in(folder, written)).is_err() {
        return Some(written.to_os_string());
    }
    let listed = || {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.file_name())
    };
    let without_case = |name: &OsStr| name.to_string_lossy().to_lowercase();
    listed()
        .find(|name| name == written)
        .or_else(|| listed().find(|name| without_case(name) == without_case(written)))
        .or_else(|| Some(written.to_os_string()))
}

#[cfg(windows)]
fn name_on_disk(path: &Path) -> Option<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};

    let written = path.file_name()?;
    if fs::symlink_metadata(path).is_err() {
        return Some(written.to_os_string());
    }
    let Ok(folder) = fs::canonicalize(path.parent()?) else {
        return Some(written.to_os_string());
    };
    let searched: Vec<u16> = entry_in(&folder, written)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: searched ends with a zero and outlives the call; found is a
    // valid place for the one structure the call writes.
    let search = unsafe { FindFirstFileW(searched.as_ptr(), &mut found) };
    if search == INVALID_HANDLE_VALUE {
        return Some(written.to_os_string());
    }
    // SAFETY: search is the valid handle just returned and is closed once.
    unsafe { FindClose(search) };
    let length = found
        .cFileName
        .iter()
        .take_while(|unit| **unit != 0)
        .count();
    Some(OsString::from_wide(&found.cFileName[..length]))
}

/// Every link met while opening `path`, part by part and in order.
/// Stops after `MOST_LINKS_FOLLOWED`.
fn links_followed_to_open(path: &Path) -> Vec<PathBuf> {
    let parts = |path: &Path| -> Vec<PathBuf> {
        path.components()
            .rev()
            .map(|part| PathBuf::from(part.as_os_str()))
            .collect()
    };
    let mut links = Vec::new();
    let mut at = PathBuf::new();
    let mut ahead = parts(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    while let Some(part) = ahead.pop() {
        if part == Path::new("..") {
            at.pop();
            continue;
        }
        at.push(part);
        if let Ok(written) = fs::read_link(&at) {
            links.push(at.clone());
            if links.len() == MOST_LINKS_FOLLOWED {
                break;
            }
            at.pop();
            ahead.extend(parts(&written));
        }
    }
    links
}

fn would_take_away(src: &Path, dst: &Path) -> anyhow::Error {
    Error::DestinationHoldsSource {
        path: dst.to_path_buf(),
        src: src.to_path_buf(),
    }
    .into()
}

/// Moves `dst` to `aside`. If `src` no longer opens the same file, moves it back
/// and returns `false`.
fn move_aside(src: &Path, dst: &Path, aside: &Path) -> std::io::Result<bool> {
    let opens = || (fs::metadata(src).is_ok(), fs::canonicalize(src).ok());
    let before = opens();
    fs::rename(dst, aside)?;
    if opens() == before {
        return Ok(true);
    }
    put_back(aside, dst)?;
    Ok(false)
}

/// Replaces link `dst` with one to `src`.
/// Returns `false` if this would take away `src`; the old link is restored.
/// The old link is also restored if creating the new link fails.
fn replace_link(src: &Path, dst: &Path) -> Result<bool> {
    let aside = dst.with_file_name(format!(".dotfm-{}", std::process::id()));
    if fs::symlink_metadata(&aside).is_ok() {
        return Err(Error::BackupOccupied {
            path: dst.to_path_buf(),
            backup: aside,
        }
        .into());
    }
    let moved = move_aside(src, dst, &aside)
        .with_context(|| format!("moving {} to {}", dst.display(), aside.display()))?;
    if !moved {
        return Ok(false);
    }
    let replaced = create_symlink(src, dst).and_then(|()| {
        remove_symlink(&aside)
            .with_context(|| format!("removing stale symlink {}", dst.display()))
            .inspect_err(|_| {
                let _ = remove_symlink(dst);
            })
    });
    or_put_back(replaced, &aside, dst)?;
    Ok(true)
}

fn put_back(aside: &Path, dst: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(dst).is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(aside, dst)
}

fn or_put_back(made: Result<()>, aside: &Path, dst: &Path) -> Result<()> {
    made.map_err(|refused| match put_back(aside, dst) {
        Ok(()) => refused,
        Err(e) => refused.context(format!(
            "moving {} back to {}: {e}",
            aside.display(),
            dst.display()
        )),
    })
}

/// Remove `dst` only if it is a symlink whose target is inside `dotfiles_root`. A link that is
/// the source itself, and a link in the dotfiles folder that is reached through a linked folder
/// and is not treated as made by dotfm, are kept.
pub fn remove_if_ours(src: &Path, dst: &Path, places: Places, dry_run: bool) -> Result<Change> {
    let entry = &as_it_stands_on_disk(dst);
    let meta = match fs::symlink_metadata(entry) {
        Err(e) if nothing_is_there(&e) => {
            return Ok(Change::Skipped {
                reason: format!("{} does not exist", dst.display()),
            });
        }
        other => other.with_context(|| format!("stat {}", dst.display()))?,
    };
    if !meta.file_type().is_symlink() {
        return Ok(Change::Skipped {
            reason: format!("{} is not a symlink", dst.display()),
        });
    }
    if is_the_source_itself(src, entry) {
        return Ok(Change::Skipped {
            reason: format!(
                "{} is the source itself or a nearby link with the same target",
                dst.display()
            ),
        });
    }

    let written =
        fs::read_link(entry).with_context(|| format!("reading link {}", dst.display()))?;
    let Some(target) = where_it_leads(entry, written.clone()) else {
        return Ok(Change::Skipped {
            reason: format!(
                "{} is a broken link that may point outside dotfiles_root ({})",
                dst.display(),
                written.display()
            ),
        });
    };
    let canonical_target = as_the_system_spells_it(&target);
    let inside = match (
        &canonical_target,
        as_the_system_spells_it(places.dotfiles_root),
    ) {
        (Some(target), Some(root)) => target.starts_with(root),
        _ => false,
    };
    if !inside {
        return Ok(Change::Skipped {
            reason: format!(
                "{} points outside dotfiles_root ({})",
                dst.display(),
                canonical_target.unwrap_or(target).display()
            ),
        });
    }

    if is_linked_into(places, entry) && !is_made_by_dotfm(entry) {
        return Ok(Change::Skipped {
            reason: format!(
                "{} is in the dotfiles folder, reached through a linked folder, and is not treated as made by dotfm",
                dst.display()
            ),
        });
    }

    if !dry_run {
        remove_symlink(entry).with_context(|| format!("removing {}", dst.display()))?;
    }
    Ok(Change::Removed)
}

/// Remove a symlink without following it. On Windows a directory symlink is a
/// directory entry: remove_file returns "Access is denied", and remove_dir is
/// the call that deletes the link itself, target present or not.
fn remove_symlink(dst: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if fs::symlink_metadata(dst)?.file_type().is_symlink_dir() {
            return fs::remove_dir(dst);
        }
    }
    fs::remove_file(dst)
}

fn backup_path(dst: &Path) -> PathBuf {
    let mut p = dst.as_os_str().to_os_string();
    p.push(".bak");
    PathBuf::from(p)
}

fn create_parent(dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating parent {}", parent.display()))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn create_symlink(src: &Path, dst: &Path) -> Result<()> {
    std::os::unix::fs::symlink(src, dst)
        .with_context(|| format!("creating symlink {} -> {}", dst.display(), src.display()))
}

#[cfg(windows)]
fn create_symlink(src: &Path, dst: &Path) -> Result<()> {
    let is_dir = src.is_dir();
    let result = if is_dir {
        std::os::windows::fs::symlink_dir(src, dst)
    } else {
        std::os::windows::fs::symlink_file(src, dst)
    };
    result.map_err(|e| symlink_refused(e, src, dst))
}

/// The error for a link Windows would not make. A missing privilege
/// (ERROR_PRIVILEGE_NOT_HELD, 1314) is answered with what to turn on.
#[cfg(windows)]
fn symlink_refused(e: std::io::Error, src: &Path, dst: &Path) -> anyhow::Error {
    if e.raw_os_error() == Some(1314) {
        anyhow::anyhow!(
            "creating symlink {} -> {}: Windows requires Developer Mode or an elevated (Admin) shell to create symlinks. \
             Enable Developer Mode in Settings, or run dotfm from an elevated PowerShell.",
            dst.display(),
            src.display()
        )
    } else {
        anyhow::Error::from(e).context(format!(
            "creating symlink {} -> {}",
            dst.display(),
            src.display()
        ))
    }
}

#[cfg(test)]
impl<'a> Places<'a> {
    fn none() -> Self {
        Places::only(Path::new("no-such-folder"))
    }

    fn only(dotfiles_root: &'a Path) -> Self {
        Places {
            dotfiles_root,
            homes: &[],
        }
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    use tempfile::tempdir;

    /// A path no system will look at: it holds a NUL character. It stands for
    /// any destination whose state cannot be read, such as one in a folder
    /// the user may not enter.
    const UNREADABLE: &str = "bad\0name";

    #[test]
    fn given_a_destination_that_cannot_be_examined_when_ensured_then_it_is_an_error_not_absent() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        fs::write(&src, "from dotfiles").unwrap();

        let err = ensure(
            &src,
            Path::new(UNREADABLE),
            Places::none(),
            false,
            true,
            false,
        )
        .unwrap_err();

        assert!(format!("{err:#}").contains("inspecting bad"), "{err:#}");
    }

    #[test]
    fn given_a_destination_that_cannot_be_examined_when_removed_then_it_is_an_error_not_absent() {
        let dir = tempdir().unwrap();

        let err = remove_if_ours(
            Path::new("src"),
            Path::new(UNREADABLE),
            Places::only(dir.path()),
            true,
        )
        .unwrap_err();

        assert!(format!("{err:#}").contains("stat bad"), "{err:#}");
    }

    #[test]
    fn ensure_dry_run_reports_a_parent_that_is_a_file() {
        // Given a regular file where the destination's parent folder must be
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "managed").unwrap();
        let blocker = dir.path().join("f");
        std::fs::write(&blocker, "not a folder").unwrap();

        // When a dry run previews the link
        let result = ensure(
            &src,
            &blocker.join("sub").join("dst"),
            Places::none(),
            false,
            true,
            false,
        );

        // Then it reports the link as blocked, as the real run would
        assert!(result.is_err(), "{result:?}");
    }

    #[test]
    fn ensure_force_keeps_an_existing_backup() {
        // Given a destination file and a backup left by an earlier --force run
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "managed").unwrap();
        let dst = dir.path().join("dst");
        std::fs::write(&dst, "second").unwrap();
        let backup = dir.path().join("dst.bak");
        std::fs::write(&backup, "first").unwrap();

        // When --force runs again
        let result = ensure(&src, &dst, Places::none(), true, false, false);

        // Then the earlier backup still holds what it held
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "first");
        // and the destination was left alone, with the reason reported
        let err = result.unwrap_err().to_string();
        assert!(err.contains("dst.bak"), "{err}");
        assert!(err.contains("move or delete"), "{err}");
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "second");
    }

    #[test]
    fn ensure_force_dry_run_reports_an_existing_backup() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "managed").unwrap();
        let dst = dir.path().join("dst");
        std::fs::write(&dst, "second").unwrap();
        std::fs::write(dir.path().join("dst.bak"), "first").unwrap();

        assert!(ensure(&src, &dst, Places::none(), true, true, false).is_err());
    }

    #[test]
    fn ensure_force_backs_up_when_no_backup_exists() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "managed").unwrap();
        let dst = dir.path().join("dst");
        std::fs::write(&dst, "original").unwrap();

        let Ok(change) = ensure(&src, &dst, Places::none(), true, false, false) else {
            // Creating the link needs Developer Mode or elevation on Windows.
            assert_eq!(std::fs::read_to_string(&dst).unwrap(), "original");
            assert!(!dir.path().join("dst.bak").exists());
            return;
        };
        assert_eq!(change, Change::BackedUpAndReplaced);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("dst.bak")).unwrap(),
            "original"
        );
    }

    #[test]
    fn given_a_link_that_cannot_be_created_when_ensure_force_then_what_was_there_is_put_back() {
        let dir = tempdir().unwrap();
        let no_system_takes_this_name = dir.path().join("src\0");
        let file = dir.path().join("file");
        std::fs::write(&file, "mine").unwrap();
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("inside"), "mine").unwrap();

        for dst in [&file, &folder] {
            let refused = ensure(
                &no_system_takes_this_name,
                dst,
                Places::none(),
                true,
                false,
                false,
            )
            .unwrap_err();

            assert!(
                format!("{refused:#}").contains("creating symlink"),
                "{refused:#}"
            );
            assert!(!backup_path(dst).exists(), "{}", dst.display());
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
        assert_eq!(
            std::fs::read_to_string(folder.join("inside")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn given_another_link_and_a_new_one_that_cannot_be_created_when_ensure_then_the_old_is_put_back()
     {
        let dir = tempdir().unwrap();
        let other = dir.path().join("other");
        std::fs::write(&other, "other").unwrap();
        let dst = dir.path().join("dst");
        create_symlink(&other, &dst).unwrap();

        for force in [false, true] {
            let no_system_takes_this_name = dir.path().join("src\0");
            ensure(
                &no_system_takes_this_name,
                &dst,
                Places::none(),
                force,
                false,
                false,
            )
            .unwrap_err();

            assert_eq!(std::fs::read_link(&dst).unwrap(), other);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        }
    }

    #[test]
    fn given_a_new_file_took_the_place_when_put_back_then_both_files_stay_and_the_old_is_named() {
        let dir = tempdir().unwrap();
        let (aside, dst) = (dir.path().join("dst.bak"), dir.path().join("dst"));
        std::fs::write(&aside, "old").unwrap();
        std::fs::write(&dst, "new").unwrap();

        let told = or_put_back(Err(anyhow::anyhow!("no link")), &aside, &dst).unwrap_err();

        let told = format!("{told:#}");
        assert!(told.contains(&aside.display().to_string()), "{told}");
        assert!(told.ends_with("no link"), "{told}");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "new");
    }

    #[test]
    fn given_what_was_moved_aside_cannot_come_back_when_put_back_then_where_it_is_and_why_are_told()
    {
        let dir = tempdir().unwrap();
        let (aside, dst) = (dir.path().join("no-folder/aside"), dir.path().join("dst"));

        let told = or_put_back(Err(anyhow::anyhow!("no link")), &aside, &dst).unwrap_err();

        let told = format!("{told:#}");
        assert!(told.contains(&aside.display().to_string()), "{told}");
        assert!(told.ends_with("no link"), "{told}");
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use tempfile::tempdir;

    /// The refusal is fed in as the system's error code; no link is attempted.
    #[test]
    fn given_windows_refuses_the_privilege_when_a_link_is_made_then_the_error_names_what_to_turn_on()
     {
        let refusal = std::io::Error::from_raw_os_error(1314);

        let message = symlink_refused(refusal, Path::new("src"), Path::new("dst")).to_string();

        assert!(message.contains("creating symlink dst -> src"), "{message}");
        assert!(
            message.contains(
                "Windows requires Developer Mode or an elevated (Admin) shell to create symlinks"
            ),
            "{message}"
        );
        assert!(
            message.contains("Enable Developer Mode in Settings"),
            "{message}"
        );
        assert!(message.contains("elevated PowerShell"), "{message}");
    }

    #[test]
    fn ensure_replaces_wrong_dir_symlink() {
        let dir = tempdir().unwrap();
        let old_src = dir.path().join("old_src");
        std::fs::create_dir(&old_src).unwrap();
        let new_src = dir.path().join("new_src");
        std::fs::create_dir(&new_src).unwrap();
        let dst = dir.path().join("dst");
        std::os::windows::fs::symlink_dir(&old_src, &dst).unwrap();

        let ch = ensure(&new_src, &dst, Places::none(), false, false, false).unwrap();
        assert_eq!(ch, Change::Updated);
        assert!(paths_equal(&std::fs::read_link(&dst).unwrap(), &new_src));
    }

    #[test]
    fn ensure_replaces_dangling_dir_symlink() {
        // A directory symlink whose target no longer exists — the state every
        // directory link is left in after the dotfiles root moves.
        let dir = tempdir().unwrap();
        let old_src = dir.path().join("old_src");
        std::fs::create_dir(&old_src).unwrap();
        let dst = dir.path().join("dst");
        std::os::windows::fs::symlink_dir(&old_src, &dst).unwrap();
        std::fs::remove_dir(&old_src).unwrap();

        let new_src = dir.path().join("new_src");
        std::fs::create_dir(&new_src).unwrap();

        let ch = ensure(&new_src, &dst, Places::none(), false, false, false).unwrap();
        assert_eq!(ch, Change::Updated);
        assert!(paths_equal(&std::fs::read_link(&dst).unwrap(), &new_src));
    }

    #[test]
    fn ensure_relink_recreates_a_correct_dir_link() {
        // A link created without elevation carries an untrusted redirection
        // level; relink re-creates it under the current token even though it
        // already points at the right place.
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir(&src).unwrap();
        let dst = dir.path().join("dst");
        std::os::windows::fs::symlink_dir(&src, &dst).unwrap();

        assert_eq!(
            ensure(&src, &dst, Places::none(), false, false, false).unwrap(),
            Change::Noop
        );
        assert_eq!(
            ensure(&src, &dst, Places::none(), false, false, true).unwrap(),
            Change::Updated
        );
        assert!(paths_equal(&std::fs::read_link(&dst).unwrap(), &src));
    }

    #[test]
    fn remove_deletes_our_dir_link() {
        let dir = tempdir().unwrap();
        let dotfiles_root = dir.path().join("dotfiles");
        std::fs::create_dir(&dotfiles_root).unwrap();
        let src = dotfiles_root.join("src");
        std::fs::create_dir(&src).unwrap();
        let dst = dir.path().join("dst");
        std::os::windows::fs::symlink_dir(&src, &dst).unwrap();

        let ch = remove_if_ours(&src, &dst, Places::only(&dotfiles_root), false).unwrap();
        assert_eq!(ch, Change::Removed);
        assert!(fs::symlink_metadata(&dst).is_err());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn inspect_states() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "x").unwrap();

        let missing = dir.path().join("missing");
        assert_eq!(inspect(&src, &missing).unwrap(), LinkState::Missing);

        let correct = dir.path().join("correct");
        std::os::unix::fs::symlink(&src, &correct).unwrap();
        assert_eq!(inspect(&src, &correct).unwrap(), LinkState::CorrectLink);

        let other_src = dir.path().join("other");
        std::fs::write(&other_src, "y").unwrap();
        let wrong = dir.path().join("wrong");
        std::os::unix::fs::symlink(&other_src, &wrong).unwrap();
        assert!(matches!(
            inspect(&src, &wrong).unwrap(),
            LinkState::WrongLink { .. }
        ));

        let file = dir.path().join("file");
        std::fs::write(&file, "z").unwrap();
        assert_eq!(inspect(&src, &file).unwrap(), LinkState::ExistingFile);

        let subdir = dir.path().join("subdir");
        std::fs::create_dir(&subdir).unwrap();
        assert_eq!(inspect(&src, &subdir).unwrap(), LinkState::ExistingDir);
    }

    #[test]
    fn ensure_creates_and_is_idempotent() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "x").unwrap();
        let dst = dir.path().join("child/dst");

        let ch = ensure(&src, &dst, Places::none(), false, false, false).unwrap();
        assert_eq!(ch, Change::Created);

        let ch = ensure(&src, &dst, Places::none(), false, false, false).unwrap();
        assert_eq!(ch, Change::Noop);
    }

    #[test]
    fn ensure_relink_recreates_a_correct_link() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "x").unwrap();
        let dst = dir.path().join("dst");
        std::os::unix::fs::symlink(&src, &dst).unwrap();

        assert_eq!(
            ensure(&src, &dst, Places::none(), false, false, false).unwrap(),
            Change::Noop
        );
        assert_eq!(
            ensure(&src, &dst, Places::none(), false, false, true).unwrap(),
            Change::Updated
        );
        assert_eq!(std::fs::read_link(&dst).unwrap(), src);
    }

    #[test]
    fn ensure_force_backs_up() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::write(&src, "x").unwrap();
        let dst = dir.path().join("dst");
        std::fs::write(&dst, "existing").unwrap();

        let err = ensure(&src, &dst, Places::none(), false, false, false).unwrap_err();
        assert!(err.to_string().contains("exists"));

        let ch = ensure(&src, &dst, Places::none(), true, false, false).unwrap();
        assert_eq!(ch, Change::BackedUpAndReplaced);
        assert!(dir.path().join("dst.bak").exists());
    }

    #[test]
    fn remove_skips_foreign_link() {
        let dir = tempdir().unwrap();
        let foreign = dir.path().join("foreign");
        std::fs::write(&foreign, "f").unwrap();
        let dst = dir.path().join("dst");
        std::os::unix::fs::symlink(&foreign, &dst).unwrap();
        let dotfiles_root = dir.path().join("dotfiles");
        std::fs::create_dir(&dotfiles_root).unwrap();

        let ch = remove_if_ours(&foreign, &dst, Places::only(&dotfiles_root), false).unwrap();
        assert!(matches!(ch, Change::Skipped { .. }));
        assert!(dst.exists());
    }

    #[test]
    fn remove_deletes_our_link() {
        let dir = tempdir().unwrap();
        let dotfiles_root = dir.path().join("dotfiles");
        std::fs::create_dir(&dotfiles_root).unwrap();
        let src = dotfiles_root.join("src");
        std::fs::write(&src, "x").unwrap();
        let dst = dir.path().join("dst");
        std::os::unix::fs::symlink(&src, &dst).unwrap();

        let ch = remove_if_ours(&src, &dst, Places::only(&dotfiles_root), false).unwrap();
        assert_eq!(ch, Change::Removed);
        assert!(!dst.exists());
    }
}
