//! One test per row of `docs/BEHAVIOUR.md` that no other test holds.
//!
//! A name ending in `then_today_…` shows behaviour the table lists as
//! differing from what the user expects: it pins the defect until its fix
//! replaces the test with one for the row's Then.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use tempfile::TempDir;

const REGISTRY: &str = r#"
[tools.foo]
description = "first"
[[tools.foo.links]]
src = "foo/a"
dst.windows = "$HOME/a"
dst.linux = "$HOME/a"
[[tools.foo.links]]
src = "foo/b"
dst.windows = "$HOME/sub/b"
dst.linux = "$HOME/sub/b"

[tools.bar]
description = "second"
[[tools.bar.links]]
src = "bar/c"
dst.windows = "$HOME/locked/c"
dst.linux = "$HOME/locked/c"

[tools.elsewhere]
platforms = ["nowhere"]
[[tools.elsewhere.links]]
src = "elsewhere/e"
dst.windows = "$HOME/e"
dst.linux = "$HOME/e"

[tools.scripted]
script.windows = "scripts/pass.ps1"
script.linux = "scripts/pass.sh"

[tools.checked]
doctor.windows = "scripts/pass.ps1"
doctor.linux = "scripts/pass.sh"

[tools.sick]
doctor.windows = "scripts/fail.ps1"
doctor.linux = "scripts/fail.sh"

[tools.marker]
script.windows = "scripts/mark.ps1"
script.linux = "scripts/mark.sh"

[tools.stuck]
script.windows = "scripts/fail.ps1"
script.linux = "scripts/fail.sh"
"#;

/// A dotfiles repository and a home directory, both temporary.
struct World {
    root: TempDir,
    home: TempDir,
}

/// What one run of the program printed and returned.
#[derive(Debug)]
struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl World {
    fn no_config() -> Self {
        let root = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        for (file, text) in [
            ("dotfm.toml", REGISTRY),
            ("foo/a", "a from dotfiles"),
            ("foo/b", "b from dotfiles"),
            ("bar/c", "c from dotfiles"),
            ("elsewhere/e", "e from dotfiles"),
            ("scripts/pass.ps1", "exit 0\n"),
            ("scripts/pass.sh", "exit 0\n"),
            ("scripts/fail.ps1", "exit 1\n"),
            ("scripts/fail.sh", "exit 1\n"),
            (
                "scripts/mark.ps1",
                "Set-Content -Path (Join-Path $env:USERPROFILE 'script-ran') -Value ran\n",
            ),
            ("scripts/mark.sh", "echo ran > \"$HOME/script-ran\"\n"),
        ] {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(home.path().join(".config/dotfm")).unwrap();
        World { root, home }
    }

    /// A config that names this world's dotfiles and enables `tools`.
    fn enabled(tools: &[&str]) -> Self {
        let world = World::no_config();
        let list: Vec<String> = tools.iter().map(|t| format!("\"{t}\"")).collect();
        world.write_config(&format!(
            "dotfiles_root = '{}'\nenabled = [{}]\n",
            world.root.path().display(),
            list.join(", ")
        ));
        world
    }

    /// `enabled`, with the links of those tools made.
    fn applied(tools: &[&str]) -> Self {
        let world = World::enabled(tools);
        let ran = world.run(&["apply"]);
        assert_eq!(ran.code, 0, "{ran:?}");
        world
    }

    fn config(&self) -> PathBuf {
        self.home.path().join(".config/dotfm/config.toml")
    }

    fn write_config(&self, text: &str) {
        std::fs::write(self.config(), text).unwrap();
    }

    fn config_text(&self) -> String {
        std::fs::read_to_string(self.config()).unwrap()
    }

    /// A path under the home directory.
    fn at(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    fn is_link(&self, name: &str) -> bool {
        std::fs::symlink_metadata(self.at(name)).is_ok_and(|m| m.file_type().is_symlink())
    }

    /// Run the program from the home directory.
    fn run(&self, args: &[&str]) -> Ran {
        self.run_in(self.home.path(), args)
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> Ran {
        self.run_with(cwd, args, &[])
    }

    /// Run from the home directory with `changes` to the environment: a
    /// variable set to a value, or removed when the value is `None`.
    fn run_env(&self, args: &[&str], changes: &[(&str, Option<&str>)]) -> Ran {
        self.run_with(self.home.path(), args, changes)
    }

    fn run_with(&self, cwd: &Path, args: &[&str], changes: &[(&str, Option<&str>)]) -> Ran {
        let mut command = Command::cargo_bin("dotfm").unwrap();
        command
            .current_dir(cwd)
            .env("DOTFM_CONFIG", self.config())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("XDG_CONFIG_HOME", self.home.path().join(".config"))
            .env_remove("NERD_FONT")
            .env_remove("RUST_LOG");
        for (name, value) in changes {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        let output = command.args(args).output().unwrap();
        Ran {
            code: output.status.code().unwrap(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn root_arg(&self) -> String {
        self.root.path().display().to_string()
    }

    /// The folder the config names as `dotfiles_root`, with symlinks resolved.
    fn config_root(&self) -> PathBuf {
        let config: toml_edit::DocumentMut = self.config_text().parse().unwrap();
        std::fs::canonicalize(config["dotfiles_root"].as_str().unwrap()).unwrap()
    }

    /// Where the link at `name` points, as stored.
    fn target(&self, name: &str) -> PathBuf {
        std::fs::read_link(self.at(name)).unwrap()
    }
}

/// A symlink to a file, made the way a user makes one by hand.
fn link_by_hand(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, at).unwrap();
}

fn link_folder_by_hand(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(target, at).unwrap();
}

/// The output lines that begin with `mark`.
fn lines_marked<'a>(out: &'a str, mark: &str) -> Vec<&'a str> {
    out.lines()
        .filter(|l| l.split_whitespace().next() == Some(mark))
        .collect()
}

/// How many output lines begin with `mark`, the word a line opens with
/// (`ok`, `link`, `rm`, `missing`). Paths in the output are not searched: a
/// temporary folder's name may hold any short word.
fn marked(out: &str, mark: &str) -> usize {
    out.lines()
        .filter(|l| l.split_whitespace().next() == Some(mark))
        .count()
}

/// Whether Developer Mode is on, read from the registry value the program
/// reads; `None` where there is no such setting (Linux, macOS).
fn developer_mode_of_this_machine() -> Option<bool> {
    if !cfg!(windows) {
        return None;
    }
    let query = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock",
            "/v",
            "AllowDevelopmentWithoutDevLicense",
        ])
        .output();
    Some(query.is_ok_and(|out| {
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("0x1")
    }))
}

/// The dotfiles root as a user reaches it through a symlinked folder. On
/// Windows the plain path is returned: no symlink is needed there to show
/// what `remove` does with a link whose source is gone.
fn root_behind_a_symlink(world: &World) -> PathBuf {
    #[cfg(unix)]
    {
        let link = world.at("dotfiles-link");
        std::os::unix::fs::symlink(world.root.path(), &link).unwrap();
        link
    }
    #[cfg(windows)]
    world.root.path().to_path_buf()
}

// ---- init ----

#[test]
fn given_no_config_in_the_dotfiles_folder_when_init_then_the_config_names_that_folder() {
    let world = World::no_config();

    let ran = world.run_in(world.root.path(), &["init"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let config = world.config_text();
    assert_eq!(
        world.config_root(),
        std::fs::canonicalize(world.root.path()).unwrap()
    );
    assert!(config.contains("enabled = []"), "{config}");
}

#[test]
fn given_no_config_outside_a_dotfiles_folder_when_init_then_the_error_names_two_ways_that_work() {
    let world = World::no_config();
    let folder = world.home.path().file_name().unwrap().to_str().unwrap();

    for args in [&["init"][..], &["init", "--force"], &["--dry-run", "init"]] {
        let ran = world.run(args);

        assert_eq!(ran.code, 1, "{ran:?}");
        for named in [
            folder,
            "run `dotfm init` in your dotfiles folder",
            "pass --dotfiles <path>",
        ] {
            assert!(ran.err.contains(named), "{named}: {ran:?}");
        }
        assert!(!ran.err.contains("init` first"), "{ran:?}");
        assert!(!world.config().exists());
    }

    let root = world.root.path().to_str().unwrap();
    let in_the_folder = world.run_in(world.root.path(), &["--dry-run", "init"]);
    let with_the_flag = world.run(&["init", "--dotfiles", root]);
    assert_eq!(in_the_folder.code, 0, "{in_the_folder:?}");
    assert_eq!(with_the_flag.code, 0, "{with_the_flag:?}");
}

#[test]
fn given_a_folder_without_registry_when_init_dotfiles_then_the_folder_is_named_and_nothing_written()
{
    let world = World::no_config();
    let empty = world.at("empty");
    std::fs::create_dir(&empty).unwrap();

    let ran = world.run(&["init", "--dotfiles", empty.to_str().unwrap()]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("empty"), "{ran:?}");
    assert!(ran.err.contains("does not contain dotfm.toml"), "{ran:?}");
    assert!(!world.config().exists());
}

#[test]
fn given_a_config_when_init_then_it_is_kept_and_force_is_named() {
    let world = World::enabled(&["foo"]);
    let before = world.config_text();

    for ran in [
        world.run(&["init", "--dotfiles", &world.root_arg()]),
        world.run_in(world.root.path(), &["init"]),
        world.run(&["init"]),
        world.run(&["--dry-run", "init"]),
    ] {
        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(ran.err.contains("already exists"), "{ran:?}");
        assert!(ran.err.contains("--force"), "{ran:?}");
        assert_eq!(world.config_text(), before);
    }
}

const FORCE_EMPTIED_THE_LIST: [&str; 3] = [
    "The enabled list is now empty; it held bar foo.",
    "Any links made for bar foo stay on disk; dotfm no longer manages them.",
    "To enable bar foo again, run `dotfm add bar foo`; this works only if the dotfiles folder's registry has every tool named.",
];
const FORCE_WOULD_EMPTY_THE_LIST: [&str; 3] = [
    "The enabled list would be empty; it held bar foo.",
    "Any links made for bar foo would stay on disk; dotfm would no longer manage them.",
    "To enable bar foo again, run `dotfm add bar foo`; this works only if the dotfiles folder's registry has every tool named.",
];
const FORCE_OVER_AN_UNREADABLE_CONFIG: [&str; 2] = [
    "The old config could not be read, so dotfm cannot say which tools were enabled.",
    "Links made earlier stay on disk.",
];
const FORCE_WOULD_REPLACE_AN_UNREADABLE_CONFIG: [&str; 2] = [
    "The old config could not be read, so dotfm cannot say which tools were enabled.",
    "Links made earlier would stay on disk.",
];

fn world_with_two_tools_enabled_and_one_applied() -> World {
    let world = World::enabled(&["bar", "foo"]);
    let ran = world.run(&["apply", "foo"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    world
}

#[test]
fn given_enabled_tools_when_init_force_then_the_tools_are_named_and_their_links_said_to_stay() {
    let world = world_with_two_tools_enabled_and_one_applied();

    let ran = world.run(&["init", "--force", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "");
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 6, "{ran:?}");
    assert!(lines[0].starts_with("created "), "{ran:?}");
    assert!(lines[1].starts_with("  dotfiles_root = "), "{ran:?}");
    assert!(lines[2].starts_with("run `dotfm add"), "{ran:?}");
    assert_eq!(lines[3..], FORCE_EMPTIED_THE_LIST);
    assert!(world.config_text().contains("enabled = []"));
    assert!(world.is_link("a") && world.is_link("sub/b"));

    let added = world.run(&["add", "bar", "foo"]);

    assert_eq!(added.code, 0, "{added:?}");
    assert!(world.config_text().contains("\"bar\""));
    assert!(world.config_text().contains("\"foo\""));
}

#[test]
fn given_enabled_tools_when_dry_run_init_force_then_the_tools_are_named_and_nothing_changes() {
    let world = world_with_two_tools_enabled_and_one_applied();
    let before = world.config_text();

    let ran = world.run(&[
        "--dry-run",
        "init",
        "--force",
        "--dotfiles",
        &world.root_arg(),
    ]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "");
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 5, "{ran:?}");
    assert!(lines[0].starts_with("would replace "), "{ran:?}");
    assert!(lines[1].starts_with("  dotfiles_root = "), "{ran:?}");
    assert_eq!(lines[2..], FORCE_WOULD_EMPTY_THE_LIST);
    assert_eq!(world.config_text(), before);
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_an_empty_enabled_list_when_init_force_then_nothing_is_said_about_tools_or_links() {
    let world = World::enabled(&[]);
    world.write_config(&format!("# mine\n{}", world.config_text()));

    let ran = world.run(&["init", "--force", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "");
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 3, "{ran:?}");
    assert!(lines[2].starts_with("run `dotfm add"), "{ran:?}");
    assert!(world.config_text().contains("enabled = []"));
    assert!(!world.config_text().contains("# mine"));
}

#[test]
fn given_no_config_when_init_force_then_only_the_usual_lines_are_printed() {
    let world = World::no_config();
    let root = world.root_arg();

    let planned = world.run(&["--dry-run", "init", "--force", "--dotfiles", &root]);
    let planned_without = world.run(&["--dry-run", "init", "--dotfiles", &root]);

    assert_eq!(planned.code, 0, "{planned:?}");
    assert_eq!(planned.err, "");
    assert_eq!(planned.out.lines().count(), 2, "{planned:?}");
    assert_eq!(planned.out, planned_without.out);
    assert!(!world.config().exists());

    let ran = world.run(&["init", "--force", "--dotfiles", &root]);
    let written = world.config_text();
    std::fs::remove_file(world.config()).unwrap();
    let ran_without = world.run(&["init", "--dotfiles", &root]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "");
    assert_eq!(ran.out.lines().count(), 3, "{ran:?}");
    assert_eq!(ran.out, ran_without.out);
    assert_eq!(written, world.config_text());
}

#[test]
fn given_a_config_that_cannot_be_read_when_init_force_then_it_says_so_and_that_links_stay() {
    let world = World::applied(&["foo"]);
    world.write_config("enabled = [\n");
    let unreadable = world.config_text();

    let planned = world.run(&[
        "--dry-run",
        "init",
        "--force",
        "--dotfiles",
        &world.root_arg(),
    ]);

    assert_eq!(planned.code, 0, "{planned:?}");
    let lines: Vec<&str> = planned.out.lines().collect();
    assert_eq!(lines.len(), 4, "{planned:?}");
    assert_eq!(lines[2..], FORCE_WOULD_REPLACE_AN_UNREADABLE_CONFIG);
    assert_eq!(world.config_text(), unreadable);

    let ran = world.run(&["init", "--force", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "");
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 5, "{ran:?}");
    assert_eq!(lines[3..], FORCE_OVER_AN_UNREADABLE_CONFIG);
    assert!(world.config_text().contains("enabled = []"));
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_a_config_that_does_not_parse_when_init_then_the_error_says_it_exists_and_names_force() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run(&["init", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("already exists"), "{ran:?}");
    assert!(ran.err.contains("--force"), "{ran:?}");
}

#[test]
fn given_a_config_reached_through_a_link_when_init_force_then_the_link_stays_and_its_file_is_replaced()
 {
    let world = World::enabled(&["foo"]);
    let kept = config_kept_elsewhere(&world, "kept-config.toml");

    let ran = world.run(&["init", "--force", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(config_is_a_link(&world));
    let text = std::fs::read_to_string(&kept).unwrap();
    assert!(text.contains("enabled = []"), "{text}");
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

#[test]
fn given_a_config_link_whose_file_is_gone_when_init_then_the_file_is_made_where_the_link_points() {
    let world = World::no_config();
    let kept = world.at("kept-config.toml");
    link_by_hand(&kept, &world.config());

    let ran = world.run(&["init", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(config_is_a_link(&world));
    assert!(
        std::fs::read_to_string(&kept)
            .unwrap()
            .contains("dotfiles_root")
    );
}

// ---- add ----

#[test]
fn given_an_enabled_tool_when_add_again_then_it_says_already_enabled_and_keeps_the_config() {
    let world = World::enabled(&["foo"]);
    let before = world.config_text();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("already enabled: foo"), "{ran:?}");
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_a_fresh_config_when_add_names_a_tool_twice_then_it_is_enabled_once() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "foo", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(world.config_text().matches("\"foo\"").count(), 1);
}

#[test]
fn given_a_fresh_config_when_add_without_a_name_then_it_is_a_usage_error() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("Usage"), "{ran:?}");
}

#[test]
fn given_a_fresh_config_when_add_apply_then_the_tool_is_enabled_and_linked() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "foo", "--apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

const NOTE_FOR_ELSEWHERE: &str =
    "note: `elsewhere` is not for this OS; `dotfm apply` skips it here.";

#[test]
fn given_a_tool_not_for_this_os_when_add_then_it_is_enabled_with_a_note_and_no_apply_hint() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "elsewhere"]);
    let again = world.run(&["add", "elsewhere"]);

    assert_eq!((ran.code, again.code), (0, 0), "{ran:?} {again:?}");
    assert!(world.config_text().contains("\"elsewhere\""));
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        ["enabled elsewhere", NOTE_FOR_ELSEWHERE]
    );
    assert_eq!(
        again.out.lines().collect::<Vec<_>>(),
        ["already enabled: elsewhere", NOTE_FOR_ELSEWHERE]
    );
}

#[test]
fn given_a_tool_not_for_this_os_and_one_that_is_when_add_both_then_only_the_first_gets_a_note() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "elsewhere", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"elsewhere\""));
    assert!(world.config_text().contains("\"foo\""));
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        [
            "enabled elsewhere",
            "enabled foo",
            NOTE_FOR_ELSEWHERE,
            "run `dotfm apply` to create symlinks."
        ]
    );
}

#[test]
fn given_a_tool_not_for_this_os_when_add_names_it_twice_then_the_note_is_printed_once() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "elsewhere", "elsewhere"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(world.config_text().matches("\"elsewhere\"").count(), 1);
    let notes = ran.out.lines().filter(|l| *l == NOTE_FOR_ELSEWHERE).count();
    assert_eq!(notes, 1, "{ran:?}");
}

#[test]
fn given_a_tool_not_for_this_os_when_dry_run_add_then_the_note_is_printed_and_the_config_kept() {
    let world = World::enabled(&[]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "add", "elsewhere"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        ["would enable elsewhere", NOTE_FOR_ELSEWHERE]
    );
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_a_tool_not_for_this_os_when_add_apply_then_only_apply_says_it_is_skipped() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "elsewhere", "--apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"elsewhere\""));
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 2, "{ran:?}");
    assert_eq!(lines[0], "enabled elsewhere");
    assert!(
        lines[1].starts_with("skip elsewhere (no support for"),
        "{ran:?}"
    );
    assert!(!world.is_link("e"));
}

fn world_where_enabled_is(value: &str) -> World {
    let world = World::enabled(&[]);
    world.write_config(&format!(
        "dotfiles_root = '{}'\nenabled = {value}\n",
        world.root_arg()
    ));
    world
}

fn assert_enabled_is_refused(ran: &Ran, found: &str) {
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert!(
        ran.err.contains("`enabled` must be an array of strings"),
        "{ran:?}"
    );
    assert!(ran.err.contains(found), "{ran:?}");
}

#[test]
fn given_enabled_is_a_string_when_add_then_the_key_and_its_type_are_named_and_the_config_kept() {
    let world = world_where_enabled_is("\"foo\"");
    let before = world.config_text();

    let ran = world.run(&["add", "foo"]);

    assert_enabled_is_refused(&ran, "it is a string");
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_enabled_holds_a_number_when_add_then_the_entry_is_named_and_the_config_kept() {
    let world = world_where_enabled_is("[\"foo\", 1]");
    let before = world.config_text();

    let ran = world.run(&["add", "bar"]);

    assert_enabled_is_refused(&ran, "entry 2 is an integer");
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_enabled_is_a_string_when_apply_then_the_key_and_its_type_are_named_and_no_link_made() {
    let world = world_where_enabled_is("\"foo\"");

    let ran = world.run(&["apply"]);

    assert_enabled_is_refused(&ran, "it is a string");
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
}

#[test]
fn given_no_config_when_add_then_the_error_says_to_run_init() {
    let world = World::no_config();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("run `dotfm init` first"), "{ran:?}");
}

#[test]
fn given_a_config_that_does_not_parse_when_add_then_the_line_is_shown_and_the_config_kept() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("TOML parse error at line"), "{ran:?}");
    assert_eq!(world.config_text(), "enabled = [\n");
}

#[test]
fn given_a_config_without_enabled_when_add_then_the_key_is_created() {
    let world = World::no_config();
    world.write_config(&format!("dotfiles_root = '{}'\n", world.root_arg()));

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        world.config_text().contains("enabled = [\"foo\"]"),
        "{}",
        world.config_text()
    );
}

/// The file names in the folder that holds the config.
fn beside_the_config(world: &World) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(world.config().parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Keep the config's text in `name` under the home directory and leave a
/// symlink to it where the config was, as a user does who keeps the config
/// in the dotfiles repository.
fn config_kept_elsewhere(world: &World, name: &str) -> PathBuf {
    let kept = world.at(name);
    std::fs::rename(world.config(), &kept).unwrap();
    link_by_hand(&kept, &world.config());
    kept
}

fn config_is_a_link(world: &World) -> bool {
    std::fs::symlink_metadata(world.config()).is_ok_and(|m| m.file_type().is_symlink())
}

/// That the config is replaced in one step and not rewritten shows in the
/// file's number on Linux and macOS, which changes. On Windows it shows to a
/// program that had the config open and lets others replace it: that program
/// still reads the old text. A write that is cut short is shown in
/// `src/config.rs`, where the write can be made to fail.
#[test]
fn given_a_config_when_add_then_it_is_replaced_in_one_step_and_no_other_file_is_left() {
    let world = World::enabled(&[]);
    #[cfg(unix)]
    let number_before = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(world.config()).unwrap().ino()
    };
    #[cfg(windows)]
    let before = world.config_text();
    #[cfg(windows)]
    let mut held = {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ_WRITE_AND_DELETE: u32 = 1 | 2 | 4;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_WRITE_AND_DELETE)
            .open(world.config())
            .unwrap()
    };

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    assert_eq!(beside_the_config(&world), ["config.toml"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_ne!(
            std::fs::metadata(world.config()).unwrap().ino(),
            number_before
        );
    }
    #[cfg(windows)]
    {
        let mut seen_by_the_holder = String::new();
        std::io::Read::read_to_string(&mut held, &mut seen_by_the_holder).unwrap();
        assert_eq!(seen_by_the_holder, before);
    }
}

#[test]
fn given_a_config_with_a_second_name_when_add_then_both_names_show_the_new_list() {
    let world = World::enabled(&[]);
    let second_name = world.at("config.second-name");
    std::fs::hard_link(world.config(), &second_name).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    assert_eq!(
        std::fs::read_to_string(second_name).unwrap(),
        world.config_text()
    );
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

#[test]
fn given_a_config_reached_through_a_link_when_add_then_the_link_stays_and_its_file_is_updated() {
    let world = World::enabled(&[]);
    let kept = config_kept_elsewhere(&world, "kept-config.toml");

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(config_is_a_link(&world));
    assert!(std::fs::read_to_string(&kept).unwrap().contains("\"foo\""));
    assert_eq!(beside_the_config(&world), ["config.toml"]);
    let beside_kept: Vec<_> = std::fs::read_dir(world.home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("kept-config"))
        .collect();
    assert_eq!(beside_kept, ["kept-config.toml"]);
}

#[test]
fn given_a_config_that_is_read_only_when_add_then_error_and_the_config_is_kept() {
    let world = World::enabled(&[]);
    let before = world.config_text();
    let mut permissions = std::fs::metadata(world.config()).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(world.config(), permissions).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("writing"), "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert_eq!(world.config_text(), before);
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

#[cfg(unix)]
#[test]
fn given_a_config_only_its_owner_may_read_when_add_then_it_stays_so() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::enabled(&[]);
    std::fs::set_permissions(world.config(), std::fs::Permissions::from_mode(0o600)).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    let mode = std::fs::metadata(world.config())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn given_a_config_its_group_may_write_when_add_then_it_stays_so() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::enabled(&[]);
    std::fs::set_permissions(world.config(), std::fs::Permissions::from_mode(0o664)).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    let mode = std::fs::metadata(world.config())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o664);
}

#[cfg(unix)]
#[test]
fn given_a_config_folder_that_takes_no_new_file_when_add_then_the_config_is_written_as_before() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::enabled(&[]);
    use std::os::unix::fs::MetadataExt;
    let folder = world.config().parent().unwrap().to_path_buf();
    let number_before = std::fs::metadata(world.config()).unwrap().ino();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    let ran = world.run(&["add", "foo"]);

    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    assert_eq!(
        std::fs::metadata(world.config()).unwrap().ino(),
        number_before
    );
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

#[test]
fn given_a_config_reached_through_a_relative_link_when_add_then_the_link_stays_and_its_file_is_updated()
 {
    let world = World::enabled(&[]);
    let kept = world.at("kept-config.toml");
    std::fs::rename(world.config(), &kept).unwrap();
    link_by_hand(
        &Path::new("..").join("..").join("kept-config.toml"),
        &world.config(),
    );

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(config_is_a_link(&world));
    assert!(std::fs::read_to_string(&kept).unwrap().contains("\"foo\""));
}

/// The config is a link to a second link in another folder, and the second
/// link names the file by a path that climbs out of that folder.
#[test]
fn given_a_config_reached_through_two_links_when_add_then_both_stay_and_the_file_is_updated() {
    let world = World::enabled(&[]);
    std::fs::create_dir_all(world.at("links")).unwrap();
    std::fs::create_dir_all(world.at("kept")).unwrap();
    let kept = world.at("kept/config.toml");
    let second = world.at("links/second");
    std::fs::rename(world.config(), &kept).unwrap();
    link_by_hand(&Path::new("..").join("kept").join("config.toml"), &second);
    link_by_hand(&second, &world.config());

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(config_is_a_link(&world));
    assert!(
        std::fs::symlink_metadata(&second)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(std::fs::read_to_string(&kept).unwrap().contains("\"foo\""));
}

/// Another program (an editor, a sync client) has the config open and lets
/// others read and write it, but not delete or replace it.
#[cfg(windows)]
#[test]
fn given_another_program_holds_the_config_open_when_add_then_the_tool_is_enabled() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE: u32 = 1 | 2;
    let world = World::enabled(&[]);
    let mut held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_AND_WRITE)
        .open(world.config())
        .unwrap();

    let ran = world.run(&["add", "foo"]);

    let mut seen_by_the_holder = String::new();
    std::io::Read::read_to_string(&mut held, &mut seen_by_the_holder).unwrap();
    drop(held);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        seen_by_the_holder.contains("\"foo\""),
        "{seen_by_the_holder}"
    );
    assert!(world.config_text().contains("\"foo\""));
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

/// The user may write the config but cannot give a new file its owner, so
/// the config is written in place. Runs only where `sudo` asks for no
/// password, as on the CI machines.
#[cfg(unix)]
#[test]
fn given_a_config_of_another_owner_that_the_user_may_write_when_add_then_the_owner_stays() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let world = World::enabled(&[]);
    std::fs::set_permissions(world.config(), std::fs::Permissions::from_mode(0o666)).unwrap();
    let given_to_root = std::process::Command::new("sudo")
        .args(["-n", "chown", "0:0"])
        .arg(world.config())
        .status()
        .is_ok_and(|status| status.success());
    if !given_to_root {
        return;
    }
    let before = std::fs::metadata(world.config()).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    let after = std::fs::metadata(world.config()).unwrap();
    assert_eq!(
        (after.uid(), after.gid(), after.ino()),
        (0, 0, before.ino())
    );
    assert_eq!(beside_the_config(&world), ["config.toml"]);
}

/// Runs only where `sudo` asks for no password, as on the CI machines.
#[cfg(unix)]
#[test]
fn given_the_users_config_when_add_runs_as_root_then_the_user_still_owns_it() {
    use std::os::unix::fs::MetadataExt;
    let sudo_without_password = std::process::Command::new("sudo")
        .args(["-n", "true"])
        .status()
        .is_ok_and(|status| status.success());
    if !sudo_without_password {
        return;
    }
    let world = World::enabled(&[]);
    let before = std::fs::metadata(world.config()).unwrap();

    let as_root = std::process::Command::new("sudo")
        .arg("-n")
        .arg("env")
        .arg(format!("DOTFM_CONFIG={}", world.config().display()))
        .arg(format!("HOME={}", world.home.path().display()))
        .arg(assert_cmd::cargo::cargo_bin("dotfm"))
        .args(["add", "foo"])
        .current_dir(world.home.path())
        .output()
        .unwrap();

    assert!(as_root.status.success(), "{as_root:?}");
    assert!(world.config_text().contains("\"foo\""));
    let after = std::fs::metadata(world.config()).unwrap();
    assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
}

// ---- apply ----

#[test]
fn given_a_fresh_config_when_apply_then_it_says_nothing_is_enabled_and_how_to_enable() {
    let world = World::enabled(&[]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("no tools enabled"), "{ran:?}");
    assert!(ran.out.contains("dotfm add"), "{ran:?}");
}

#[test]
fn given_a_tool_that_is_not_enabled_when_apply_names_it_then_error_and_no_link() {
    let world = World::enabled(&["foo"]);
    let before = world.config_text();

    for args in [&["apply", "bar"][..], &["apply", "bar", "nosuch"]] {
        let ran = world.run(args);

        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(ran.err.contains("`bar` is not enabled"), "{ran:?}");
        assert!(!world.is_link("a") && !world.is_link("locked/c"));
        assert_eq!(world.config_text(), before);
    }
}

#[test]
fn given_an_unknown_name_when_apply_names_it_then_error_lists_the_tools_and_no_link() {
    for names in [
        &["nosuch"][..],
        &["foo", "nosuch"],
        &["foo", "nosuch", "bar"],
    ] {
        let world = World::enabled(&["foo"]);

        let ran = world.run(&[&["apply"], names].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        let listed = "unknown tool `nosuch`. available: bar, checked";
        assert!(ran.err.contains(listed), "{ran:?}");
        assert!(!world.is_link("a") && !world.is_link("locked/c"), "{ran:?}");
    }
}

#[test]
fn given_a_file_at_a_destination_when_apply_then_the_file_and_force_are_named_and_the_file_kept() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.err.contains("/a exists and is not a symlink"),
        "{ran:?}"
    );
    assert!(ran.err.contains("--force"), "{ran:?}");
    assert_eq!(std::fs::read_to_string(world.at("a")).unwrap(), "mine");
}

#[test]
fn given_a_directory_at_a_destination_when_apply_force_then_it_moves_to_bak_with_its_contents() {
    let world = World::enabled(&["foo"]);
    std::fs::create_dir(world.at("a")).unwrap();
    std::fs::write(world.at("a/inner"), "mine").unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("a.bak/inner")).unwrap(),
        "mine"
    );
    assert!(world.is_link("a"));
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "a from dotfiles"
    );
}

#[test]
fn given_a_source_that_is_gone_when_apply_then_the_source_is_named_and_exit_is_1() {
    let world = World::enabled(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("src does not exist"), "{ran:?}");
    assert!(ran.err.contains("foo/a"), "{ran:?}");
}

#[test]
fn given_applied_links_when_apply_relink_then_each_link_is_made_again_and_still_correct() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["apply", "--relink"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 2, "{ran:?}");
    assert_eq!(world.target("a"), world.root.path().join("foo/a"));
    assert_eq!(world.target("sub/b"), world.root.path().join("foo/b"));
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_an_enabled_tool_not_for_this_os_when_apply_then_it_is_skipped_with_the_reason() {
    let world = World::enabled(&["elsewhere"]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("skip elsewhere (no support for"),
        "{ran:?}"
    );
    assert!(!world.is_link("e"));
}

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_apply_then_it_is_named_and_others_applied() {
    let world = World::enabled(&["bar", "gone"]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("`gone` not found in registry"), "{ran:?}");
    assert!(world.is_link("locked/c"));
}

#[test]
fn given_a_registry_that_does_not_parse_when_apply_then_the_file_and_line_are_shown() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.root.path().join("dotfm.toml"), "[tools.foo\n").unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("dotfm.toml"), "{ran:?}");
    assert!(ran.err.contains("TOML parse error at line"), "{ran:?}");
}

#[test]
fn given_no_registry_or_no_root_folder_when_apply_then_the_root_is_named() {
    let world = World::enabled(&["foo"]);
    let root = world.root_arg();

    std::fs::remove_file(world.root.path().join("dotfm.toml")).unwrap();
    let without_registry = world.run(&["apply"]);
    std::fs::remove_dir_all(world.root.path()).unwrap();
    let without_root = world.run(&["apply"]);

    for ran in [without_registry, without_root] {
        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(ran.err.contains(&root), "{ran:?}");
        assert!(ran.err.contains("does not contain dotfm.toml"), "{ran:?}");
    }
}

#[test]
fn given_no_config_or_one_that_does_not_parse_when_apply_then_init_or_the_line_is_named() {
    let world = World::no_config();

    let without_config = world.run(&["apply"]);
    world.write_config("enabled = [\n");
    let with_damaged_config = world.run(&["apply"]);

    assert_eq!(without_config.code, 1, "{without_config:?}");
    assert!(
        without_config.err.contains("run `dotfm init` first"),
        "{without_config:?}"
    );
    assert_eq!(with_damaged_config.code, 1, "{with_damaged_config:?}");
    assert!(
        with_damaged_config.err.contains("TOML parse error at line"),
        "{with_damaged_config:?}"
    );
}

#[test]
fn given_two_tools_and_one_blocked_when_apply_then_the_other_is_applied_and_exit_is_1() {
    let world = World::enabled(&["bar", "foo"]);
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(world.is_link("locked/c"));
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
}

/// The state an interrupted `apply` leaves behind: one link of a tool made,
/// the next one not. The interruption itself is not sent.
#[test]
fn given_one_link_of_two_made_when_apply_then_the_made_one_stays_and_the_rest_is_made() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("sub/b")).unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "link"), 1, "{ran:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

// ---- remove ----

#[test]
fn given_applied_links_when_dry_run_remove_then_it_says_the_tool_would_be_disabled() {
    let world = World::applied(&["foo"]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "rm"), 2, "{ran:?}");
    assert_eq!(ran.out.lines().last(), Some("would disable foo"), "{ran:?}");
    assert!(!ran.out.contains("disabled foo"), "{ran:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_an_enabled_tool_never_linked_when_remove_then_it_is_disabled_and_each_link_named_absent() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    let absent = lines_marked(&ran.out, "skip");
    assert_eq!(absent.len(), 2, "{ran:?}");
    assert!(absent[0].contains("/a ") && absent[0].contains("does not exist"));
    assert!(absent[1].contains("/sub/b ") && absent[1].contains("does not exist"));
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_a_destination_replaced_by_the_users_file_when_remove_then_the_file_is_kept_and_named() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    let kept = lines_marked(&ran.out, "skip");
    assert_eq!(kept.len(), 1, "{ran:?}");
    assert!(kept[0].contains("/a ") && kept[0].contains("is not a symlink"));
    assert_eq!(std::fs::read_to_string(world.at("a")).unwrap(), "mine");
    assert!(std::fs::symlink_metadata(world.at("sub/b")).is_err());
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_a_name_that_is_not_enabled_or_unknown_when_remove_then_it_says_so_and_changes_nothing() {
    let world = World::applied(&["foo"]);
    let before = world.config_text();

    let ran = world.run(&["remove", "bar", "nosuch"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("not enabled: bar"), "{ran:?}");
    assert!(ran.out.contains("not enabled: nosuch"), "{ran:?}");
    assert_eq!(world.config_text(), before);
    assert!(world.is_link("a"));
}

/// The path of the dotfiles root goes through a symlink on Linux and macOS;
/// on Windows the system's own spelling of a path differs from the one in
/// the link, which is the same trap.
#[test]
fn given_a_source_that_is_gone_when_remove_then_the_dangling_link_is_deleted() {
    let world = World::no_config();
    let root = root_behind_a_symlink(&world);
    world.write_config(&format!(
        "dotfiles_root = '{}'\nenabled = [\"foo\"]\n",
        root.display()
    ));
    let applied = world.run(&["apply"]);
    assert_eq!(applied.code, 0, "{applied:?}");
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(std::fs::symlink_metadata(world.at("a")).is_err());
    assert!(!world.is_link("sub/b"));
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_a_source_that_is_gone_and_a_plain_root_path_when_remove_then_the_link_is_deleted() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(std::fs::symlink_metadata(world.at("a")).is_err());
    assert!(!world.config_text().contains("\"foo\""));
}

/// The user pointed the destination at a file of their own, outside the
/// dotfiles folder, and that file is gone too. The link is still theirs.
#[test]
fn given_a_dangling_link_to_outside_the_dotfiles_folder_when_remove_then_it_is_kept_and_named() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    link_by_hand(&world.at("elsewhere-gone"), &world.at("a"));

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("points outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("a"));
    assert!(!world.is_link("sub/b"));
}

/// The path in the link begins with the dotfiles folder and leaves it again
/// through a folder that does not exist, so it cannot be followed. Windows
/// takes the `..` out of the path without looking at the disk, so there the
/// link simply points outside; Linux and macOS hold the row.
#[test]
fn given_a_dangling_link_that_leaves_the_dotfiles_folder_again_when_remove_then_it_is_kept() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    let out_again = std::fs::canonicalize(world.root.path())
        .unwrap()
        .join("nosuch")
        .join("..")
        .join("..")
        .join("outside-gone");
    link_by_hand(&out_again, &world.at("a"));

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("points outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("a"));
}

/// A relative path in a link is counted from the folder the link is in, not
/// from the folder `dotfm` was started in. Started inside the dotfiles
/// folder, which has a folder `foo`, the path would seem to lead into it.
#[test]
fn given_a_dangling_relative_link_of_the_users_when_remove_inside_the_dotfiles_folder_then_it_is_kept()
 {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    link_by_hand(Path::new("foo/gone-of-mine"), &world.at("a"));

    let ran = world.run_in(world.root.path(), &["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("points outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("a"));
}

/// The user's relative link leads from its own folder into the dotfiles
/// folder, to a file that is gone. Counted from the folder `dotfm` is
/// started in here, the path would lead elsewhere.
#[test]
fn given_a_dangling_relative_link_into_the_dotfiles_folder_when_remove_then_it_is_deleted() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    let dotfiles_folder = world.root.path().file_name().unwrap();
    let home_folder = world.home.path().file_name().unwrap();
    assert_eq!(world.root.path().parent(), world.home.path().parent());
    assert_ne!(dotfiles_folder, home_folder);
    let into_the_dotfiles = Path::new("..")
        .join(dotfiles_folder)
        .join("foo")
        .join("gone");
    link_by_hand(&into_the_dotfiles, &world.at("a"));

    let ran = world.run_in(&world.at("sub"), &["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(std::fs::symlink_metadata(world.at("a")).is_err());
}

fn world_where_bar_left_the_registry() -> World {
    let world = World::applied(&["bar", "foo"]);
    let only_foo = REGISTRY.split("[tools.bar]").next().unwrap();
    std::fs::write(world.root.path().join("dotfm.toml"), only_foo).unwrap();
    world
}

const LINKS_OF_BAR_STAY: [&str; 2] = [
    "No link is deleted; links made for bar earlier stay on disk.",
    "To have dotfm delete them, put bar's entry back in the registry with the same destinations, run `dotfm add bar`, then `dotfm remove bar`.",
];
const LINKS_OF_BAR_WOULD_STAY: [&str; 2] = [
    "No link would be deleted; links made for bar earlier would stay on disk.",
    "To have dotfm delete them, put bar's entry back in the registry with the same destinations first, then run `dotfm remove bar`.",
];

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_remove_then_it_is_disabled_and_told_its_links_stay()
 {
    let world = world_where_bar_left_the_registry();

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        [
            "not in registry anymore: bar",
            LINKS_OF_BAR_STAY[0],
            LINKS_OF_BAR_STAY[1],
            "disabled bar"
        ],
    );
    assert_eq!(ran.err, "");
    assert!(world.is_link("locked/c"));
    assert!(!world.config_text().contains("\"bar\""));
    assert!(world.config_text().contains("\"foo\""));
    assert!(world.is_link("a") && world.is_link("sub/b"));

    std::fs::write(world.root.path().join("dotfm.toml"), REGISTRY).unwrap();
    let before_add = world.run(&["remove", "bar"]);
    assert_eq!(before_add.out.trim(), "not enabled: bar", "{before_add:?}");
    assert!(world.is_link("locked/c"));

    let added = world.run(&["add", "bar"]);
    let removed = world.run(&["remove", "bar"]);

    assert_eq!((added.code, removed.code), (0, 0), "{added:?} {removed:?}");
    assert!(!world.is_link("locked/c"), "{removed:?}");
}

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_dry_run_remove_then_it_would_be_disabled_and_nothing_changes()
 {
    let world = world_where_bar_left_the_registry();
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "remove", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        [
            "not in registry anymore: bar",
            LINKS_OF_BAR_WOULD_STAY[0],
            LINKS_OF_BAR_WOULD_STAY[1],
            "would disable bar"
        ],
    );
    assert_eq!(ran.err, "");
    assert!(world.is_link("locked/c"));
    assert_eq!(world.config_text(), before);
    assert!(world.is_link("a") && world.is_link("sub/b"));

    std::fs::write(world.root.path().join("dotfm.toml"), REGISTRY).unwrap();
    let removed = world.run(&["remove", "bar"]);

    assert_eq!(removed.code, 0, "{removed:?}");
    assert!(!world.is_link("locked/c"), "{removed:?}");
}

#[test]
fn given_one_of_two_tools_gone_from_the_registry_when_remove_both_then_the_other_is_removed_as_usual()
 {
    let world = world_where_bar_left_the_registry();

    let ran = world.run(&["remove", "bar", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains(LINKS_OF_BAR_STAY[0]), "{ran:?}");
    assert!(ran.out.contains(LINKS_OF_BAR_STAY[1]), "{ran:?}");
    assert!(ran.out.contains("not in registry anymore: bar"), "{ran:?}");
    assert!(ran.out.contains("disabled bar"), "{ran:?}");
    assert!(ran.out.contains("disabled foo"), "{ran:?}");
    assert!(world.is_link("locked/c"));
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
    assert!(!world.config_text().contains("\"bar\""));
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_a_tool_removed_without_registry_entry_and_put_back_elsewhere_when_remove_then_today_the_old_link_stays()
 {
    let world = world_where_bar_left_the_registry();
    world.run(&["remove", "bar"]);
    let moved = REGISTRY.replace("$HOME/locked/c", "$HOME/moved/c");
    std::fs::write(world.root.path().join("dotfm.toml"), moved).unwrap();
    world.run(&["add", "bar"]);

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    let absent = lines_marked(&ran.out, "skip");
    assert_eq!(absent.len(), 1, "{ran:?}");
    assert!(absent[0].contains("/moved/c ") && absent[0].contains("does not exist"));
    assert!(world.is_link("locked/c"));
    assert!(!world.config_text().contains("\"bar\""));
    for command in ["status", "diff", "doctor", "apply"] {
        let report = world.run(&[command]);
        assert!(
            !report.out.contains("locked") && !report.err.contains("locked"),
            "{command}: {report:?}"
        );
    }
}

#[test]
fn given_no_registry_when_remove_then_error_and_the_config_is_kept() {
    let world = World::applied(&["foo"]);
    let before = world.config_text();
    std::fs::remove_file(world.root.path().join("dotfm.toml")).unwrap();

    let ran = world.run(&["remove", "foo"]);
    std::fs::write(world.root.path().join("dotfm.toml"), "[tools.foo\n").unwrap();
    let damaged = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("does not contain dotfm.toml"), "{ran:?}");
    assert_eq!(damaged.code, 1, "{damaged:?}");
    assert!(damaged.err.contains("TOML parse error"), "{damaged:?}");
    assert_eq!(world.config_text(), before);
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_a_tool_with_script_and_no_unscript_when_remove_then_manual_cleanup_is_warned() {
    let world = World::enabled(&["scripted"]);

    let ran = world.run(&["remove", "scripted"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains("manual cleanup may be required"),
        "{ran:?}"
    );
    let plain = World::applied(&["foo"]).run(&["remove", "foo"]);
    assert_eq!(plain.err, "", "{plain:?}");
}

/// The second tool's link cannot be deleted: on Linux and macOS its folder
/// refuses deletions, on Windows another program holds the link open.
#[test]
fn given_the_second_tool_fails_when_remove_two_then_only_the_first_is_disabled() {
    let world = World::applied(&["bar", "foo"]);

    let ran = while_the_link_cannot_be_deleted(&world, "locked/c", || {
        world.run(&["remove", "foo", "bar"])
    });

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
    assert!(world.is_link("locked/c"));
    let config = world.config_text();
    assert!(!config.contains("\"foo\""), "{config}");
    assert!(config.contains("\"bar\""), "{config}");
}

/// Two failures in one run: the second tool's link cannot be deleted, and
/// the config cannot be written.
#[test]
fn given_the_second_tool_fails_and_the_config_is_read_only_when_remove_two_then_both_are_told() {
    let world = World::applied(&["bar", "foo"]);
    let mut permissions = std::fs::metadata(world.config()).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(world.config(), permissions).unwrap();

    let ran = while_the_link_cannot_be_deleted(&world, "locked/c", || {
        world.run(&["remove", "foo", "bar"])
    });

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("removing"), "{ran:?}");
    assert!(ran.err.contains("locked"), "{ran:?}");
    assert!(ran.err.contains("the config was not saved"), "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
}

/// Nothing was removed, so there is nothing to save: the config, which
/// cannot be written here, is not written and no warning is due.
#[test]
fn given_the_first_tool_fails_when_remove_two_then_the_config_is_not_written() {
    let world = World::applied(&["bar", "foo"]);
    let before = world.config_text();
    let mut permissions = std::fs::metadata(world.config()).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(world.config(), permissions).unwrap();

    let ran = while_the_link_cannot_be_deleted(&world, "locked/c", || {
        world.run(&["remove", "bar", "foo"])
    });

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("removing"), "{ran:?}");
    assert!(!ran.err.contains("the config was not saved"), "{ran:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
    assert_eq!(world.config_text(), before);
}

#[cfg(unix)]
fn while_the_link_cannot_be_deleted<T>(world: &World, name: &str, act: impl FnOnce() -> T) -> T {
    use std::os::unix::fs::PermissionsExt;
    let link = world.at(name);
    let folder = link.parent().unwrap();
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let done = act();
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    done
}

#[cfg(windows)]
fn while_the_link_cannot_be_deleted<T>(world: &World, name: &str, act: impl FnOnce() -> T) -> T {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE: u32 = 1 | 2;
    const THE_LINK_ITSELF: u32 = 0x0020_0000;
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_AND_WRITE)
        .custom_flags(THE_LINK_ITSELF)
        .open(world.at(name))
        .unwrap();
    let done = act();
    drop(held);
    done
}

#[test]
fn given_enabled_is_a_string_when_remove_then_the_key_and_its_type_are_named() {
    let world = world_where_enabled_is("\"foo\"");
    let before = world.config_text();

    let ran = world.run(&["remove", "foo"]);

    assert_enabled_is_refused(&ran, "it is a string");
    assert_eq!(world.config_text(), before);
}

// ---- status, list, diff, doctor ----

#[test]
fn given_a_fresh_config_when_status_then_it_says_no_tools_are_enabled() {
    let world = World::enabled(&[]);

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("no tools enabled"), "{ran:?}");
}

#[test]
fn given_a_missing_link_and_an_occupied_one_when_status_then_each_is_marked_and_exit_is_1() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "!!"), 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "missing"), 1, "{ran:?}");
}

/// The line that says a source is gone, as (the destination, the source).
fn gone(out: &str) -> Vec<(&str, &str)> {
    lines_marked(out, "gone")
        .into_iter()
        .map(|line| {
            line.trim_end_matches(')')
                .split_once(" (source is missing: ")
                .unwrap_or_else(|| panic!("no source named in {line:?}"))
        })
        .collect()
}

#[test]
fn given_a_source_that_is_gone_when_status_then_the_link_is_marked_gone_and_exit_is_1() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let gone = gone(&ran.out);
    assert_eq!(gone.len(), 1, "{ran:?}");
    assert!(gone[0].0.ends_with("/a"), "{ran:?}");
    assert!(gone[0].1.ends_with("foo/a"), "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
}

#[test]
fn given_a_source_that_is_gone_when_diff_then_the_link_is_named_and_nothing_is_called_in_sync() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let gone = gone(&ran.out);
    assert_eq!(gone.len(), 1, "{ran:?}");
    assert!(gone[0].0.ends_with("/a"), "{ran:?}");
    assert!(gone[0].1.ends_with("foo/a"), "{ran:?}");
    assert!(!ran.out.contains("in sync"), "{ran:?}");
}

#[test]
fn given_a_source_that_is_gone_when_doctor_then_the_link_is_named_with_its_tool() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["doctor"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let gone = gone(&ran.out);
    assert_eq!(gone.len(), 1, "{ran:?}");
    assert!(gone[0].0.contains("foo:"), "{ran:?}");
    assert!(gone[0].0.ends_with("/a"), "{ran:?}");
    assert!(gone[0].1.ends_with("foo/a"), "{ran:?}");
}

#[test]
fn given_a_source_that_is_gone_and_no_link_when_status_or_diff_then_it_is_gone_not_missing() {
    let world = World::enabled(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);

    for ran in [&status, &diff] {
        assert_eq!(ran.code, 1, "{ran:?}");
        assert_eq!(gone(&ran.out).len(), 1, "{ran:?}");
        let missing = lines_marked(&ran.out, "missing");
        assert_eq!(missing.len(), 1, "{ran:?}");
        assert!(missing[0].ends_with("/sub/b"), "{ran:?}");
    }
}

#[test]
fn given_a_source_that_is_gone_and_a_file_in_the_way_when_diff_content_then_no_diff_is_tried() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine\n").unwrap();
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["diff", "--content"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(gone(&ran.out).len(), 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "!!"), 0, "{ran:?}");
    assert!(ran.out.contains("no file conflicts to diff"), "{ran:?}");
    assert_eq!(ran.err, "", "{ran:?}");
}

fn world_where_elsewhere_was_applied_and_is_no_longer_for_this_os() -> World {
    let world = World::enabled(&["elsewhere"]);
    let registry = world.root.path().join("dotfm.toml");
    let for_every_os = REGISTRY.replace("platforms = [\"nowhere\"]\n", "");
    assert_ne!(for_every_os, REGISTRY);
    std::fs::write(&registry, for_every_os).unwrap();
    let ran = world.run(&["apply"]);
    assert!(world.is_link("e"), "{ran:?}");
    std::fs::write(&registry, REGISTRY).unwrap();
    world
}

fn worlds_where_elsewhere_is_enabled() -> [World; 4] {
    let never_linked = World::enabled(&["elsewhere"]);

    let no_destination_here = World::enabled(&["elsewhere"]);
    let registry = REGISTRY.replace(
        "dst.windows = \"$HOME/e\"\ndst.linux = \"$HOME/e\"",
        "dst = {}",
    );
    assert_ne!(registry, REGISTRY);
    std::fs::write(no_destination_here.root.path().join("dotfm.toml"), registry).unwrap();

    let file_in_the_way = World::enabled(&["elsewhere"]);
    std::fs::write(file_in_the_way.at("e"), "mine").unwrap();

    let link_on_disk = world_where_elsewhere_was_applied_and_is_no_longer_for_this_os();

    [
        never_linked,
        no_destination_here,
        file_in_the_way,
        link_on_disk,
    ]
}

#[test]
fn given_an_enabled_tool_not_for_this_os_when_status_then_it_says_so_and_exit_is_0() {
    for world in worlds_where_elsewhere_is_enabled() {
        let ran = world.run(&["status"]);

        assert_eq!(ran.code, 0, "{ran:?}");
        let lines: Vec<&str> = ran.out.lines().collect();
        assert_eq!(lines.len(), 2, "{ran:?}");
        assert_eq!(lines[0], "elsewhere:");
        assert_eq!(marked(lines[1], "skip"), 1, "{ran:?}");
        assert!(lines[1].ends_with("  not for this OS"), "{ran:?}");
    }
}

#[test]
fn given_a_tool_not_for_this_os_and_a_missing_link_when_status_then_only_the_link_counts() {
    let world = World::enabled(&["bar", "elsewhere"]);

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let missing = lines_marked(&ran.out, "missing");
    assert_eq!(missing.len(), 1, "{ran:?}");
    assert!(missing[0].ends_with("/locked/c"), "{ran:?}");
    assert_eq!(marked(&ran.out, "skip"), 1, "{ran:?}");
}

#[test]
fn given_an_enabled_tool_not_for_this_os_when_doctor_then_it_says_so_and_it_is_no_fault() {
    let healthy = match developer_mode_of_this_machine() {
        Some(false) => 1,
        Some(true) | None => 0,
    };
    for world in worlds_where_elsewhere_is_enabled() {
        let ran = world.run(&["doctor"]);

        assert_eq!(ran.code, healthy, "{ran:?}");
        let skipped = lines_marked(&ran.out, "skip");
        assert_eq!(skipped.len(), 1, "{ran:?}");
        assert!(
            skipped[0].ends_with("  elsewhere: not for this OS"),
            "{ran:?}"
        );
        assert_eq!(marked(&ran.out, "missing"), 0, "{ran:?}");
        assert_eq!(marked(&ran.out, "!!"), 0, "{ran:?}");
    }
}

#[test]
fn given_an_applied_tool_no_longer_for_this_os_when_remove_then_its_link_is_deleted() {
    let world = world_where_elsewhere_was_applied_and_is_no_longer_for_this_os();

    let ran = world.run(&["remove", "elsewhere"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!world.is_link("e"));
    assert!(!world.config_text().contains("\"elsewhere\""));
}

#[test]
fn given_a_tool_not_for_this_os_when_doctor_all_or_named_then_it_says_so_and_its_script_does_not_run()
 {
    let world = World::enabled(&["sick"]);
    let scripts = world.root.path().join("scripts");
    for (failing, marking) in [("fail.ps1", "mark.ps1"), ("fail.sh", "mark.sh")] {
        let marks = std::fs::read_to_string(scripts.join(marking)).unwrap();
        std::fs::write(scripts.join(failing), format!("{marks}exit 1\n")).unwrap();
    }
    let supported = world.run(&["doctor", "sick"]);
    assert_eq!(supported.code, 2, "{supported:?}");
    std::fs::remove_file(world.at("script-ran")).unwrap();
    let registry = REGISTRY.replace(
        "[tools.sick]\n",
        "[tools.sick]\nplatforms = [\"nowhere\"]\n",
    );
    assert_ne!(registry, REGISTRY);
    std::fs::write(world.root.path().join("dotfm.toml"), registry).unwrap();
    let plain = world.run(&["doctor"]);
    let plain_without_generic = world.run(&["doctor", "--no-generic"]);
    assert!(plain.out.contains("sick: not for this OS"), "{plain:?}");

    for (args, without, lines_added) in [
        (&["doctor", "--all"][..], &plain, 0),
        (&["doctor", "sick"], &plain, 1),
        (
            &["doctor", "--all", "--no-generic"],
            &plain_without_generic,
            0,
        ),
        (
            &["doctor", "--no-generic", "sick"],
            &plain_without_generic,
            1,
        ),
    ] {
        let ran = world.run(args);

        assert!(!world.at("script-ran").exists(), "{args:?}: {ran:?}");
        assert_eq!(ran.code, without.code, "{ran:?}");
        let added: Vec<&str> = ran
            .out
            .strip_prefix(without.out.as_str())
            .unwrap_or_else(|| panic!("{args:?}: {ran:?}"))
            .lines()
            .collect();
        assert_eq!(added.len(), lines_added, "{args:?}: {ran:?}");
        for line in added {
            assert!(line.contains("sick"), "{ran:?}");
            assert!(line.ends_with("not for this OS"), "{ran:?}");
        }
        assert!(ran.err.is_empty(), "{ran:?}");
    }
}

#[test]
fn given_only_a_tool_not_for_this_os_when_diff_then_it_says_so_and_nothing_is_called_in_sync() {
    let world = World::enabled(&["elsewhere"]);

    for args in [&["diff"][..], &["diff", "elsewhere"]] {
        let ran = world.run(args);

        assert_eq!(ran.code, 0, "{ran:?}");
        let (_, link_drift) = ran.out.split_once("link drift\n").unwrap();
        let lines: Vec<&str> = link_drift.lines().collect();
        assert_eq!(lines.len(), 2, "{ran:?}");
        assert_eq!(lines[0], "elsewhere:", "{ran:?}");
        assert!(lines[1].ends_with("  not for this OS"), "{ran:?}");
    }
}

#[test]
fn given_a_tool_not_for_this_os_and_an_applied_one_when_diff_then_the_checked_links_are_in_sync() {
    let world = World::applied(&["elsewhere", "foo"]);

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let named = "elsewhere:\n  skip   not for this OS\n";
    assert!(ran.out.contains(named), "{ran:?}");
    assert!(ran.out.contains("all enabled links in sync"), "{ran:?}");
}

#[test]
fn given_enabled_is_a_string_when_status_then_the_key_and_its_type_are_named() {
    let world = world_where_enabled_is("\"foo\"");

    let ran = world.run(&["status"]);

    assert_enabled_is_refused(&ran, "it is a string");
}

#[test]
fn given_enabled_is_a_string_when_diff_then_the_key_and_its_type_are_named() {
    let world = world_where_enabled_is("\"foo\"");

    let ran = world.run(&["diff"]);

    assert_enabled_is_refused(&ran, "it is a string");
}

#[test]
fn given_enabled_is_a_string_when_doctor_then_the_key_and_its_type_are_named() {
    let world = world_where_enabled_is("\"foo\"");

    let ran = world.run(&["doctor"]);

    assert_enabled_is_refused(&ran, "it is a string");
}

#[test]
fn given_enabled_is_a_string_when_list_then_the_key_and_its_type_are_named() {
    let world = world_where_enabled_is("\"foo\"");

    let ran = world.run(&["list"]);

    assert_enabled_is_refused(&ran, "it is a string");
}

#[test]
fn given_enabled_holds_a_number_when_status_then_the_entry_is_named() {
    let world = world_where_enabled_is("[\"foo\", 1]");

    let ran = world.run(&["status"]);

    assert_enabled_is_refused(&ran, "entry 2 is an integer");
}

#[test]
fn given_a_config_that_names_no_dotfiles_folder_when_any_command_then_error_names_the_key_and_file()
{
    const COMMANDS: [&[&str]; 7] = [
        &["status"],
        &["apply"],
        &["diff"],
        &["doctor"],
        &["list"],
        &["add", "foo"],
        &["remove", "foo"],
    ];
    for text in ["enabled = []\n", "dotfiles_root = 3\nenabled = []\n"] {
        let world = World::no_config();
        world.write_config(text);

        for args in COMMANDS {
            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{args:?}: {ran:?}");
            let config = world.config();
            for named in [
                config.to_str().unwrap(),
                "`dotfiles_root`",
                "--dotfiles <path>",
            ] {
                assert!(ran.err.contains(named), "{args:?}, {named}: {ran:?}");
            }
            assert!(!ran.err.contains("dotfm init"), "{args:?}: {ran:?}");
            assert_eq!(world.config_text(), text, "{args:?}");
        }

        let root = world.root.path().to_str().unwrap();
        for args in COMMANDS {
            let with_the_flag = world.run(&[&["--dotfiles", root], args].concat());
            assert!(
                !with_the_flag.err.contains("error:"),
                "{args:?}: {with_the_flag:?}"
            );
            assert!(!with_the_flag.out.is_empty(), "{args:?}: {with_the_flag:?}");
        }
    }
}

#[test]
fn given_a_config_when_list_then_each_tool_has_its_mark_description_and_os_note() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let lines: Vec<String> = ran
        .out
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        lines,
        [
            "bar second",
            "checked",
            "elsewhere (not on this OS)",
            "* foo first",
            "marker",
            "scripted",
            "sick",
            "stuck",
        ],
        "{ran:?}"
    );
    assert!(
        ran.out.lines().all(|l| l.starts_with(['*', ' '])),
        "{ran:?}"
    );
}

#[test]
fn given_no_config_in_the_dotfiles_folder_when_list_then_the_tools_are_shown_unmarked() {
    let world = World::no_config();

    let ran = world.run_in(world.root.path(), &["list"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("foo") && ran.out.contains("bar"),
        "{ran:?}"
    );
    assert!(!ran.out.contains('*'), "{ran:?}");
}

#[test]
fn given_no_config_outside_a_dotfiles_folder_when_list_then_the_error_names_the_dotfiles_flag() {
    let world = World::no_config();

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("pass --dotfiles <path>"), "{ran:?}");
}

#[test]
fn given_a_config_that_does_not_parse_when_list_then_the_file_and_line_are_shown() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert!(ran.err.contains("line 1"), "{ran:?}");
    assert!(!ran.err.contains("no config found"), "{ran:?}");
}

#[test]
fn given_a_config_that_does_not_parse_when_list_in_the_dotfiles_folder_then_no_tool_is_listed() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run_in(world.root.path(), &["list"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert!(ran.err.contains("line 1"), "{ran:?}");
}

#[test]
fn given_a_config_that_does_not_parse_when_list_with_a_dotfiles_flag_then_no_tool_is_listed() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run(&["list", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.out, "", "{ran:?}");
    assert!(ran.err.contains("config.toml"), "{ran:?}");
    assert!(ran.err.contains("line 1"), "{ran:?}");
}

#[test]
fn given_applied_links_when_diff_names_an_unknown_tool_then_error_and_nothing_is_compared() {
    let world = World::applied(&["foo"]);

    for args in [&["diff", "nosuch"][..], &["diff", "foo", "nosuch"]] {
        let ran = world.run(args);

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_eq!(ran.out, "", "{ran:?}");
        assert!(ran.err.contains("unknown tool `nosuch`"), "{ran:?}");
        assert!(ran.err.contains("bar, "), "{ran:?}");
    }
}

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_diff_names_it_then_it_is_named_as_missing() {
    let world = World::enabled(&["foo", "retired"]);

    let ran = world.run(&["diff", "retired"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(ran.err, "", "{ran:?}");
    assert!(
        ran.out
            .contains("retired: enabled but missing from registry"),
        "{ran:?}"
    );
}

#[test]
fn given_a_tool_that_is_not_enabled_when_diff_names_it_then_the_links_it_would_need_are_shown() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["diff", "bar"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let missing = lines_marked(&ran.out, "missing");
    assert_eq!(missing.len(), 1, "{ran:?}");
    assert!(missing[0].ends_with("/locked/c"), "{ran:?}");
}

#[test]
fn given_applied_links_when_doctor_then_the_environment_and_the_root_are_reported() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["doctor"]);

    assert!(ran.out.contains("generic checks"), "{ran:?}");
    for label in ["HOME/USERPROFILE:", "XDG_CONFIG_HOME:", "dotfiles_root:"] {
        let lines: Vec<&str> = ran.out.lines().filter(|l| l.contains(label)).collect();
        assert_eq!(lines.len(), 1, "{ran:?}");
        assert!(lines[0].trim_start().starts_with("ok"), "{ran:?}");
    }
    let developer_mode: Vec<&str> = ran
        .out
        .lines()
        .filter(|l| l.contains("Windows Developer Mode:"))
        .collect();
    match developer_mode_of_this_machine() {
        None => {
            assert!(developer_mode.is_empty(), "{ran:?}");
            assert_eq!(ran.code, 0, "{ran:?}");
        }
        Some(true) => {
            assert_eq!(developer_mode.len(), 1, "{ran:?}");
            assert!(developer_mode[0].contains("enabled"), "{ran:?}");
            assert_eq!(ran.code, 0, "{ran:?}");
        }
        Some(false) => {
            assert_eq!(developer_mode.len(), 1, "{ran:?}");
            assert!(developer_mode[0].contains("disabled"), "{ran:?}");
            assert_eq!(ran.code, 1, "{ran:?}");
        }
    }
}

#[test]
fn given_a_tool_without_doctor_script_when_doctor_names_it_then_it_says_so_and_it_is_no_fault() {
    let world = World::applied(&["foo"]);
    let other_os = if cfg!(windows) { "linux" } else { "windows" };
    let registry =
        format!("{REGISTRY}\n[tools.other_os]\ndoctor.{other_os} = \"scripts/fail.sh\"\n");
    std::fs::write(world.root.path().join("dotfm.toml"), registry).unwrap();

    let plain = world.run(&["doctor"]);
    for name in ["foo", "other_os"] {
        let named = world.run(&["doctor", name]);

        let added: Vec<&str> = named.out.lines().skip(plain.out.lines().count()).collect();
        assert!(named.out.starts_with(&plain.out), "{named:?}");
        assert_eq!(added.len(), 1, "{named:?}");
        assert!(added[0].contains(name), "{named:?}");
        assert!(added[0].contains("no doctor script"), "{named:?}");
        assert_eq!(named.code, plain.code, "{named:?}");
    }
    let alone = world.run(&["doctor", "--no-generic", "foo"]);
    assert_eq!(alone.code, 0, "{alone:?}");
    assert_eq!(alone.out.lines().count(), 1, "{alone:?}");
    assert!(alone.out.contains("no doctor script"), "{alone:?}");
}

#[test]
fn given_tools_without_doctor_script_when_doctor_all_then_they_are_not_listed() {
    let world = World::applied(&["foo", "checked"]);

    let ran = world.run(&["doctor", "--all", "--no-generic"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("checked doctor passed"), "{ran:?}");
    assert!(!ran.out.contains("foo"), "{ran:?}");
}

#[test]
fn given_an_unknown_tool_when_doctor_names_it_then_it_says_not_in_registry_and_exit_is_1() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["doctor", "nosuch"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains("nosuch") && ran.out.contains("not in registry"),
        "{ran:?}"
    );
}

#[test]
fn given_a_doctor_script_that_fails_when_doctor_names_the_tool_then_it_says_so_and_exit_is_2() {
    let world = World::enabled(&[]);

    let ran = world.run(&["doctor", "sick"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("sick doctor reported issues"), "{ran:?}");
}

#[test]
fn given_a_tool_with_doctor_script_when_doctor_no_generic_then_only_the_script_runs() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();

    let ran = world.run(&["doctor", "--no-generic", "checked"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.out.lines().map(str::trim).collect::<Vec<_>>(),
        ["==> checked doctor", "ok       checked doctor passed"],
        "{ran:?}"
    );
}

// ---- command line ----

#[test]
fn given_no_or_an_unknown_subcommand_or_flag_then_the_mistake_is_named_and_exit_is_2() {
    let world = World::enabled(&[]);

    let nothing = world.run(&[]);
    let unknown_subcommand = world.run(&["frobnicate"]);
    let unknown_flag = world.run(&["status", "--bogus"]);

    assert_eq!(nothing.code, 2, "{nothing:?}");
    assert!(nothing.err.contains("Usage"), "{nothing:?}");
    assert_eq!(unknown_subcommand.code, 2, "{unknown_subcommand:?}");
    assert!(
        unknown_subcommand.err.contains("frobnicate"),
        "{unknown_subcommand:?}"
    );
    assert_eq!(unknown_flag.code, 2, "{unknown_flag:?}");
    assert!(unknown_flag.err.contains("--bogus"), "{unknown_flag:?}");
}

#[test]
fn given_doctor_all_with_a_tool_name_then_the_error_says_they_cannot_be_combined() {
    let world = World::enabled(&[]);

    let ran = world.run(&["doctor", "--all", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("cannot be used with"), "{ran:?}");
}

#[test]
fn given_a_config_for_one_root_when_dotfiles_names_another_then_that_one_is_used_for_this_run() {
    let world = World::enabled(&[]);
    let before = world.config_text();
    let other = TempDir::new().unwrap();
    std::fs::write(other.path().join("dotfm.toml"), "[tools.other]\n").unwrap();

    let ran = world.run(&["--dotfiles", other.path().to_str().unwrap(), "list"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let tools: Vec<&str> = ran.out.lines().map(str::trim).collect();
    assert_eq!(tools, ["other"], "{ran:?}");
    assert_eq!(world.config_text(), before);
}

fn verbose_lines_and_the_rest(err: &str) -> (Vec<String>, String) {
    let (added, rest): (Vec<&str>, Vec<&str>) =
        err.lines().partition(|line| line.starts_with("DEBUG "));
    let added = added.iter().map(|line| line.replace('\\', "/")).collect();
    (added, rest.iter().map(|line| format!("{line}\n")).collect())
}

impl World {
    fn verbose_line(&self, dst: &str, state: &str, src: &str) -> String {
        let (home, root) = (self.home.path().display(), self.root.path().display());
        format!("DEBUG {home}/{dst}: {state} (source: {root}/{src})").replace('\\', "/")
    }
}

#[test]
fn given_links_in_each_state_when_verbose_then_each_is_told_once_on_stderr_and_nothing_else_changes()
 {
    let world = World::applied(&["foo", "bar"]);
    let other = world.at("other");
    std::fs::write(&other, "other").unwrap();
    let to_other = format!("a link to {}, not to the source", other.display());
    let clear = || {
        std::fs::remove_file(world.at("a")).unwrap();
        std::fs::remove_file(world.at("sub/b")).unwrap();
        std::fs::remove_file(world.at("locked/c")).unwrap();
    };
    let occupy = || {
        clear();
        link_by_hand(&other, &world.at("a"));
        std::fs::write(world.at("sub/b"), "mine").unwrap();
        std::fs::create_dir(world.at("locked/c")).unwrap();
    };
    let vacate = || {
        std::fs::remove_dir(world.at("locked/c")).unwrap();
        std::fs::write(world.at("locked/c"), "").unwrap();
        clear();
    };
    let correct = ["leads to the source"; 3];
    let occupied = [&to_other, "a file is in the way", "a folder is in the way"];
    let absent = ["nothing is there"; 3];

    for (prepare, [a, b, c]) in [
        (&(|| {}) as &dyn Fn(), correct),
        (&occupy, occupied),
        (&vacate, absent),
    ] {
        prepare();
        let foo = [
            world.verbose_line("a", a, "foo/a"),
            world.verbose_line("sub/b", b, "foo/b"),
        ];
        let both = [&foo[..], &[world.verbose_line("locked/c", c, "bar/c")]].concat();
        for (command, expected) in [
            (vec!["status"], &both[..]),
            (vec!["diff", "foo"], &foo),
            (vec!["diff"], &both),
            (vec!["doctor"], &both),
            (vec!["--dry-run", "apply"], &both),
            (vec!["--dry-run", "apply", "--force"], &both),
            (vec!["--dry-run", "add", "foo", "--apply"], &foo),
            (vec!["--dry-run", "remove", "foo"], &foo),
        ] {
            let plain = world.run(&command);
            let verbose = world.run(&[&["--verbose"], command.as_slice()].concat());

            let (added, rest) = verbose_lines_and_the_rest(&verbose.err);
            assert_eq!(added, expected, "{command:?}: {verbose:?}");
            assert_eq!(rest, plain.err.replace("\r\n", "\n"), "{command:?}");
            assert_eq!(verbose.out, plain.out, "{command:?}");
            assert_eq!(verbose.code, plain.code, "{command:?}");
        }
    }
}

#[test]
fn given_a_command_that_changes_links_when_verbose_then_what_was_there_before_is_told() {
    let world = World::enabled(&["foo"]);
    let told = |state: &str| {
        [("a", "foo/a"), ("sub/b", "foo/b")].map(|(dst, src)| world.verbose_line(dst, state, src))
    };

    let applied = world.run(&["--verbose", "apply"]);
    assert_eq!(
        verbose_lines_and_the_rest(&applied.err).0,
        told("nothing is there")
    );
    assert!(world.is_link("a") && world.is_link("sub/b"), "{applied:?}");

    let removed = world.run(&["--verbose", "remove", "foo"]);
    assert_eq!(
        verbose_lines_and_the_rest(&removed.err).0,
        told("leads to the source")
    );
    assert!(
        !world.is_link("a") && !world.is_link("sub/b"),
        "{removed:?}"
    );
}

#[test]
fn given_a_command_that_looks_at_no_link_when_verbose_then_nothing_more_is_printed() {
    let world = World::applied(&["foo"]);

    for command in [vec!["list"], vec!["--dry-run", "add", "bar"], vec!["init"]] {
        let plain = world.run(&command);
        let verbose = world.run(&[&["--verbose"], command.as_slice()].concat());

        assert_eq!(verbose.err, plain.err, "{command:?}");
        assert_eq!(verbose.out, plain.out, "{command:?}");
        assert_eq!(verbose.code, plain.code, "{command:?}");
    }
}

#[test]
fn given_rust_log_when_verbose_or_not_then_verbose_always_tells_and_rust_log_alone_can() {
    let world = World::applied(&["foo"]);
    let told = world.run(&["--verbose", "status"]).err;
    assert_eq!(told.lines().count(), 2, "{told}");

    for value in ["", "off", "info", "dotfm=warn", "not a=filter="] {
        let ran = world.run_env(&["--verbose", "status"], &[("RUST_LOG", Some(value))]);
        let (added, _) = verbose_lines_and_the_rest(&ran.err);
        assert_eq!(
            added,
            verbose_lines_and_the_rest(&told).0,
            "{value}: {ran:?}"
        );
    }

    let by_variable = world.run_env(&["status"], &[("RUST_LOG", Some("dotfm=debug"))]);
    assert_eq!(by_variable.err, told);
    assert_eq!(world.run(&["status"]).err, "");
}

// ---- rows that older tests hold on Unix only, held here on every system ----

#[test]
fn given_no_config_when_init_dotfiles_then_the_config_names_that_root() {
    let world = World::no_config();

    let ran = world.run(&["init", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        world.config_root(),
        std::fs::canonicalize(world.root.path()).unwrap()
    );
}

#[test]
fn given_a_fresh_config_when_add_then_the_tool_is_enabled_and_apply_is_named() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"foo\""));
    assert!(ran.out.contains("run `dotfm apply`"), "{ran:?}");
}

#[test]
fn given_a_fresh_config_when_add_names_an_unknown_tool_and_a_known_one_then_neither_is_enabled() {
    let world = World::enabled(&[]);
    let before = world.config_text();

    let ran = world.run(&["add", "nosuch", "bar"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.err
            .contains("unknown tool `nosuch`. available: bar, checked"),
        "{ran:?}"
    );
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_a_fresh_config_when_dry_run_add_then_it_says_the_tool_would_be_enabled() {
    let world = World::enabled(&[]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out, "would enable foo\n", "{ran:?}");
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_a_fresh_config_when_dry_run_add_apply_then_would_enable_comes_before_the_preview() {
    let world = World::enabled(&[]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "add", "foo", "--apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out.lines().next(), Some("would enable foo"), "{ran:?}");
    assert_eq!(marked(&ran.out, "link"), 2, "{ran:?}");
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_an_enabled_tool_when_dry_run_add_it_and_another_then_only_the_other_would_be_enabled() {
    let world = World::enabled(&["foo"]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "add", "foo", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        ran.out, "would enable bar\nalready enabled: foo\n",
        "{ran:?}"
    );
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_a_config_with_a_comment_and_an_unknown_key_when_add_then_both_survive() {
    let world = World::no_config();
    world.write_config(&format!(
        "# mine\ndotfiles_root = '{}'\ncolour = \"blue\"\nenabled = []\n",
        world.root_arg()
    ));

    let ran = world.run(&["add", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let config = world.config_text();
    assert!(
        config.contains("# mine") && config.contains("colour = \"blue\""),
        "{config}"
    );
    assert!(config.contains("\"bar\""), "{config}");
}

#[test]
fn given_an_enabled_tool_when_apply_then_each_link_is_made_and_named() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let made = lines_marked(&ran.out, "link");
    assert_eq!(made.len(), 2, "{ran:?}");
    assert!(
        made[0].ends_with("/a") && made[1].ends_with("/sub/b"),
        "{ran:?}"
    );
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "a from dotfiles"
    );
    assert_eq!(
        std::fs::read_to_string(world.at("sub/b")).unwrap(),
        "b from dotfiles"
    );
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_applied_links_when_apply_again_then_each_is_reported_correct_and_nothing_changes() {
    let world = World::applied(&["foo"]);
    let before = (
        world.target("a"),
        world.target("sub/b"),
        world.config_text(),
    );

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 2, "{ran:?}");
    assert_eq!(
        marked(&ran.out, "link") + marked(&ran.out, "upd"),
        0,
        "{ran:?}"
    );
    assert_eq!(
        (
            world.target("a"),
            world.target("sub/b"),
            world.config_text()
        ),
        before
    );
}

/// The registry is changed under an applied tool, so its first link points at
/// the old source.
#[test]
fn given_a_link_that_points_somewhere_else_when_apply_then_it_is_pointed_at_the_source() {
    let world = World::applied(&["foo"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(
        &registry,
        REGISTRY.replace("src = \"foo/a\"", "src = \"bar/c\""),
    )
    .unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert!(world.is_link("a"));
    assert_eq!(world.target("a"), world.root.path().join("bar/c"));
}

#[test]
fn given_an_enabled_tool_when_dry_run_apply_then_the_links_are_named_and_none_is_made() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["--dry-run", "apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "link"), 2, "{ran:?}");
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
}

/// A registry whose tool `foo` has one hook: this program run with `argument`.
fn registry_with_hook(argument: &str, os: &str) -> String {
    let program = assert_cmd::cargo::cargo_bin("dotfm");
    format!(
        "{REGISTRY}\n[[tools.foo.post_apply]]\nrun = ['{}', '{argument}']\n{os}\n",
        program.display()
    )
}

#[test]
fn given_a_tool_with_a_hook_when_apply_then_it_runs_and_when_dry_run_apply_it_is_only_named() {
    let world = World::enabled(&["foo"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(&registry, registry_with_hook("--version", "")).unwrap();

    let preview = world.run(&["--dry-run", "apply"]);
    let preview_made_a_link = world.is_link("a");
    let real = world.run(&["apply"]);

    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(preview.out.contains("would run:"), "{preview:?}");
    assert!(
        !preview
            .out
            .contains(concat!("dotfm ", env!("CARGO_PKG_VERSION"))),
        "{preview:?}"
    );
    assert!(!preview_made_a_link);
    assert_eq!(real.code, 0, "{real:?}");
    let last_link = real.out.rfind("\n  link ").unwrap();
    let hook_output = real
        .out
        .find(concat!("dotfm ", env!("CARGO_PKG_VERSION")))
        .unwrap();
    assert!(last_link < hook_output, "{real:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_a_hook_that_fails_when_apply_then_the_hook_is_named_exit_is_1_and_the_links_stay() {
    let world = World::enabled(&["foo"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(&registry, registry_with_hook("frobnicate", "")).unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let named = ran
        .err
        .lines()
        .find(|l| l.contains("hook failed:"))
        .unwrap();
    assert!(
        named.contains("dotfm") && named.ends_with("frobnicate"),
        "{ran:?}"
    );
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_a_hook_for_another_os_when_apply_then_the_hook_is_skipped() {
    let world = World::enabled(&["foo"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(
        &registry,
        registry_with_hook("frobnicate", "os = [\"nowhere\"]"),
    )
    .unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "hook:"), 0, "{ran:?}");
}

#[test]
fn given_applied_links_when_remove_then_the_links_are_deleted_and_the_tool_is_disabled() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(std::fs::symlink_metadata(world.at("a")).is_err());
    assert!(std::fs::symlink_metadata(world.at("sub/b")).is_err());
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_applied_links_when_status_then_every_link_is_ok_and_exit_is_0() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 2, "{ran:?}");
}

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_status_or_diff_then_it_is_named_and_exit_is_1()
{
    let world = World::enabled(&["gone"]);

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);

    assert_eq!(status.code, 1, "{status:?}");
    assert!(
        status.out.contains("[missing from registry] gone"),
        "{status:?}"
    );
    assert_eq!(diff.code, 1, "{diff:?}");
    assert!(
        diff.out.contains("gone: enabled but missing from registry"),
        "{diff:?}"
    );
}

#[test]
fn given_applied_links_when_diff_then_both_layers_are_shown_in_sync_and_exit_is_0() {
    let world = World::applied(&["foo"]);
    let only_foo = REGISTRY.split("[tools.bar]").next().unwrap();
    std::fs::write(world.root.path().join("dotfm.toml"), only_foo).unwrap();

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let lines: Vec<&str> = ran.out.lines().map(str::trim).collect();
    assert_eq!(
        lines,
        [
            "==> registry drift",
            "ok       enabled list matches registry",
            "",
            "==> link drift",
            "ok       all enabled links in sync",
        ],
        "{ran:?}"
    );
}

#[test]
fn given_a_file_at_a_destination_when_diff_content_then_the_difference_to_the_source_is_shown() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine\n").unwrap();

    let ran = world.run(&["diff", "--content"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("-a from dotfiles"), "{ran:?}");
    assert!(ran.out.contains("+mine"), "{ran:?}");
}

// ---- rows added for behaviour that no test noticed when it was broken ----

#[test]
fn given_an_enabled_tool_when_add_another_then_the_enabled_list_is_in_alphabetical_order() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["add", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        world.config_text().contains("enabled = [\"bar\", \"foo\"]"),
        "{}",
        world.config_text()
    );
}

#[test]
fn given_a_file_at_a_destination_when_apply_force_then_it_moves_to_bak_and_the_link_is_made() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(std::fs::read_to_string(world.at("a.bak")).unwrap(), "mine");
    assert!(world.is_link("a"));
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "a from dotfiles"
    );
}

/// `sub` is a file, and the second link of `foo` needs it to be a folder.
#[test]
fn given_a_file_where_a_folder_is_needed_when_apply_or_dry_run_apply_then_that_file_is_named() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("sub"), "mine").unwrap();

    let real = world.run(&["apply"]);
    let preview = world.run(&["--dry-run", "apply"]);

    for ran in [real, preview] {
        assert_eq!(ran.code, 1, "{ran:?}");
        let blocked = ran
            .err
            .lines()
            .find(|l| l.contains("cannot create"))
            .unwrap();
        assert!(blocked.contains("sub is not a directory"), "{ran:?}");
        assert!(!world.is_link("a"));
    }
    assert_eq!(std::fs::read_to_string(world.at("sub")).unwrap(), "mine");
}

#[test]
fn given_a_file_where_a_folder_is_needed_when_the_links_are_checked_then_they_are_as_if_it_were_absent()
 {
    for args in [&["status"][..], &["diff"], &["doctor"], &["remove", "foo"]] {
        let [blocked, absent] = ["sub", "elsewhere"].map(|file| {
            let world = World::applied(&["foo", "marker"]);
            std::fs::remove_dir_all(world.at("sub")).unwrap();
            std::fs::write(world.at(file), "mine").unwrap();
            let ran = world.run(args);
            assert_eq!(std::fs::read_to_string(world.at(file)).unwrap(), "mine");
            let anywhere = |text: &str| {
                text.replace(world.home.path().to_str().unwrap(), "~")
                    .replace(world.root.path().to_str().unwrap(), "<root>")
            };
            let seen = [&ran.out, &ran.err, &world.config_text()].map(|text| anywhere(text));
            (ran.code, seen, world.is_link("a"))
        });

        assert_eq!(blocked, absent, "{args:?}");
    }
}

#[test]
fn given_a_tool_with_a_script_when_apply_then_it_runs_and_when_dry_run_apply_it_is_only_named() {
    let world = World::enabled(&["marker"]);

    let preview = world.run(&["--dry-run", "apply"]);
    let ran_in_the_preview = world.at("script-ran").exists();
    let real = world.run(&["apply"]);

    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(preview.out.contains("would run script:"), "{preview:?}");
    assert!(preview.out.contains("mark."), "{preview:?}");
    assert!(!ran_in_the_preview);
    assert_eq!(real.code, 0, "{real:?}");
    assert!(world.at("script-ran").exists());
}

#[test]
fn given_a_script_that_fails_when_apply_then_the_script_is_named_and_exit_is_1() {
    let world = World::enabled(&["stuck"]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let named = ran.err.lines().find(|l| l.contains("script ")).unwrap();
    assert!(
        named.contains("fail.") && named.contains("exited"),
        "{ran:?}"
    );
}

/// The name this program gives the system the test runs on.
fn this_os() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

#[test]
fn given_a_tool_and_a_hook_that_name_this_os_when_apply_then_the_tool_is_linked_and_the_hook_runs()
{
    let world = World::enabled(&["foo"]);
    let registry = registry_with_hook("--version", &format!("os = [\"{}\"]", this_os())).replace(
        "[tools.foo]",
        &format!("[tools.foo]\nplatforms = [\"{}\"]", this_os()),
    );
    std::fs::write(world.root.path().join("dotfm.toml"), registry).unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
    assert_eq!(marked(&ran.out, "hook:"), 1, "{ran:?}");
    let list = world.run(&["list"]);
    let foo = list.out.lines().find(|l| l.starts_with("* foo")).unwrap();
    assert!(!foo.contains("(not on this OS)"), "{list:?}");
}

#[test]
fn given_only_one_of_home_and_userprofile_is_set_when_apply_then_the_other_name_means_the_same() {
    let world = World::enabled(&["foo"]);
    let registry = REGISTRY
        .replace(
            "dst.windows = \"$HOME/sub/b\"",
            "dst.windows = \"$USERPROFILE/sub/b\"",
        )
        .replace(
            "dst.linux = \"$HOME/sub/b\"",
            "dst.linux = \"$USERPROFILE/sub/b\"",
        );
    std::fs::write(world.root.path().join("dotfm.toml"), registry).unwrap();

    let only_userprofile = world.run_env(&["apply"], &[("HOME", None)]);
    let made_a = world.is_link("a");
    let only_home = world.run_env(
        &["--dry-run", "apply", "--relink"],
        &[("USERPROFILE", None)],
    );

    assert_eq!(only_userprofile.code, 0, "{only_userprofile:?}");
    assert!(made_a && world.is_link("sub/b"));
    assert_eq!(only_home.code, 0, "{only_home:?}");
    let again = lines_marked(&only_home.out, "upd");
    assert_eq!(again.len(), 2, "{only_home:?}");
    assert!(again[1].contains(world.home.path().file_name().unwrap().to_str().unwrap()));
    assert!(again[1].ends_with("/sub/b"), "{only_home:?}");
}

#[test]
fn given_a_link_made_by_hand_through_another_spelling_of_the_source_when_status_then_it_is_ok() {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    // Windows resolves `..` when it stores a link, so the other spelling
    // there is one in other letter case.
    let another_spelling = if cfg!(windows) {
        world.root.path().join("BAR").join("c")
    } else {
        world.root.path().join("bar/../bar/c")
    };
    link_by_hand(&another_spelling, &world.at("locked/c"));
    assert_ne!(world.target("locked/c"), world.root.path().join("bar/c"));

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
}

#[test]
fn given_a_tool_that_is_not_enabled_when_diff_then_it_is_named_as_available_and_exit_is_0() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let available: Vec<&str> = ran
        .out
        .lines()
        .filter(|l| l.ends_with(": available, not enabled"))
        .map(|l| l.split_whitespace().nth(1).unwrap())
        .collect();
    assert_eq!(
        available,
        [
            "bar:",
            "checked:",
            "marker:",
            "scripted:",
            "sick:",
            "stuck:"
        ],
        "{ran:?}"
    );
    assert!(
        !ran.out.contains("enabled list matches registry"),
        "{ran:?}"
    );
    assert!(ran.out.contains("all enabled links in sync"), "{ran:?}");
}

#[test]
fn given_links_never_made_when_diff_then_each_is_named_missing_and_nothing_is_called_in_sync() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let missing = lines_marked(&ran.out, "missing");
    assert_eq!(missing.len(), 2, "{ran:?}");
    assert!(
        missing[0].ends_with("/a") && missing[1].ends_with("/sub/b"),
        "{ran:?}"
    );
    assert!(!ran.out.contains("in sync"), "{ran:?}");
}

#[test]
fn given_a_fresh_config_when_diff_then_it_says_there_is_nothing_to_check_and_exit_is_0() {
    let world = World::enabled(&[]);

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("no tools to check"), "{ran:?}");
    assert!(!ran.out.contains("in sync"), "{ran:?}");
}

#[test]
fn given_a_file_at_a_destination_when_diff_then_the_conflict_is_named_and_content_is_offered() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine\n").unwrap();

    let ran = world.run(&["diff"]);
    let in_sync = World::applied(&["foo"]).run(&["diff"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let conflict = lines_marked(&ran.out, "!!");
    assert_eq!(conflict.len(), 1, "{ran:?}");
    assert!(conflict[0].contains("/a (file, not a symlink)"), "{ran:?}");
    assert!(
        ran.out
            .contains("note: 1 file conflict(s) have content diffs; pass --content to see them."),
        "{ran:?}"
    );
    assert!(!ran.out.contains("-a from dotfiles"), "{ran:?}");
    assert!(!in_sync.out.contains("--content"), "{in_sync:?}");
}

#[test]
fn given_a_binary_file_at_a_destination_when_diff_content_then_it_says_the_diff_is_suppressed() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), b"mine\0\n").unwrap();

    let ran = world.run(&["diff", "--content"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains("(binary files, diff suppressed)"),
        "{ran:?}"
    );
    assert!(!ran.out.contains("-a from dotfiles"), "{ran:?}");
}

#[test]
fn given_text_files_when_diff_content_then_nothing_is_called_binary_and_no_conflict_means_no_diff()
{
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine\n").unwrap();

    let ran = world.run(&["diff", "--content"]);
    let in_sync = World::applied(&["foo"]).run(&["diff", "--content"]);

    assert!(!ran.out.contains("binary"), "{ran:?}");
    assert!(ran.out.contains("content drift"), "{ran:?}");
    assert_eq!(in_sync.code, 0, "{in_sync:?}");
    assert!(
        in_sync.out.contains("no file conflicts to diff"),
        "{in_sync:?}"
    );
}

#[test]
fn given_a_link_missing_and_a_file_in_the_way_when_doctor_then_each_is_named_and_exit_is_1() {
    let world = World::enabled(&["foo"]);
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["doctor"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let conflict = lines_marked(&ran.out, "!!");
    let missing = lines_marked(&ran.out, "missing");
    assert_eq!((conflict.len(), missing.len()), (1, 1), "{ran:?}");
    assert!(
        conflict[0].contains("foo:") && conflict[0].ends_with("/a"),
        "{ran:?}"
    );
    assert!(
        missing[0].contains("foo:") && missing[0].ends_with("/sub/b"),
        "{ran:?}"
    );
}

#[test]
fn given_a_fresh_config_when_doctor_then_it_says_no_tools_are_enabled() {
    let world = World::enabled(&[]);

    let ran = world.run(&["doctor"]);

    assert_eq!(marked(&ran.out, "skip"), 1, "{ran:?}");
    assert!(ran.out.contains("no tools enabled"), "{ran:?}");
}

#[test]
fn given_a_config_folder_that_does_not_exist_when_doctor_then_it_is_marked_and_exit_is_1() {
    let world = World::applied(&["foo"]);
    let nowhere = world.at("nowhere");

    let ran = world.run_env(&["doctor"], &[("XDG_CONFIG_HOME", nowhere.to_str())]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let wrong = lines_marked(&ran.out, "wrong");
    assert!(
        wrong
            .iter()
            .any(|l| l.contains("XDG_CONFIG_HOME:") && l.ends_with("nowhere")),
        "{ran:?}"
    );
    for label in ["HOME/USERPROFILE:", "dotfiles_root:"] {
        let line = ran.out.lines().find(|l| l.contains(label)).unwrap();
        assert!(line.trim_start().starts_with("ok"), "{ran:?}");
    }
}

#[test]
fn given_any_config_when_help_then_every_subcommand_has_a_line() {
    let world = World::enabled(&[]);

    let ran = world.run(&["--help"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    for subcommand in [
        "init", "add", "remove", "apply", "status", "list", "diff", "doctor",
    ] {
        assert_eq!(marked(&ran.out, subcommand), 1, "{subcommand}: {ran:?}");
    }
}

#[test]
fn given_any_config_when_help_then_remove_says_which_symlinks_it_deletes() {
    let world = World::enabled(&[]);

    let all = world.run(&["--help"]);
    let one = world.run(&["remove", "--help"]);

    assert_eq!((all.code, one.code), (0, 0), "{all:?} {one:?}");
    assert!(
        all.out
            .contains("removes the tool's registry-declared symlinks"),
        "{all:?}"
    );
    assert!(
        one.out
            .contains("removes the tool's registry-declared symlinks"),
        "{one:?}"
    );
}

#[test]
fn given_nerd_font_says_otherwise_when_icons_plain_or_nerd_then_the_flag_decides_the_marks() {
    let world = World::applied(&["foo"]);

    let plain = world.run_env(&["--icons", "plain", "status"], &[("NERD_FONT", Some("1"))]);
    let nerd = world.run_env(&["--icons", "nerd", "status"], &[("NERD_FONT", Some("0"))]);

    assert_eq!(plain.code, 0, "{plain:?}");
    assert_eq!(marked(&plain.out, "ok"), 2, "{plain:?}");
    assert_eq!(nerd.code, 0, "{nerd:?}");
    assert_eq!(marked(&nerd.out, "ok"), 0, "{nerd:?}");
    assert_eq!(marked(&nerd.out, "\u{f058}"), 2, "{nerd:?}");
}

/// The two temporary folders sit side by side, so the source is reached from
/// the link's folder by going up two levels.
fn world_where_bar_is_linked_by_hand_with_a_relative_target() -> World {
    let world = World::enabled(&["bar"]);
    assert_eq!(world.root.path().parent(), world.home.path().parent());
    std::fs::create_dir(world.at("locked")).unwrap();
    let relative = Path::new("..")
        .join("..")
        .join(world.root.path().file_name().unwrap())
        .join("bar")
        .join("c");
    link_by_hand(&relative, &world.at("locked/c"));
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
    world
}

fn world_where_the_relative_target_of_bar_leads_to_the_source_only_from_the_root() -> World {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    link_by_hand(&Path::new("bar").join("c"), &world.at("locked/c"));
    assert!(world.root.path().join(world.target("locked/c")).exists());
    assert!(!world.at("locked/c").exists());
    world
}

#[test]
fn given_a_link_made_by_hand_with_a_relative_target_when_status_or_diff_then_it_is_ok() {
    let world = world_where_bar_is_linked_by_hand_with_a_relative_target();

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);

    assert_eq!((status.code, diff.code), (0, 0), "{status:?} {diff:?}");
    assert_eq!(marked(&status.out, "ok"), 1, "{status:?}");
    assert!(diff.out.contains("all enabled links in sync"), "{diff:?}");
}

#[test]
fn given_a_link_made_by_hand_with_a_relative_target_when_apply_then_it_is_left_as_it_is() {
    let world = world_where_bar_is_linked_by_hand_with_a_relative_target();
    let before = world.target("locked/c");

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    assert_eq!(world.target("locked/c"), before);
}

#[test]
fn given_a_broken_relative_link_when_status_in_the_dotfiles_folder_then_it_is_wrong() {
    let world = world_where_the_relative_target_of_bar_leads_to_the_source_only_from_the_root();

    let ran = world.run_in(world.root.path(), &["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "wrong"), 1, "{ran:?}");
}

#[test]
fn given_a_broken_relative_link_when_apply_in_the_dotfiles_folder_then_it_is_pointed_at_the_source()
{
    let world = world_where_the_relative_target_of_bar_leads_to_the_source_only_from_the_root();

    let ran = world.run_in(world.root.path(), &["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_a_link_made_by_hand_with_a_relative_target_when_doctor_then_it_is_not_reported() {
    let world = world_where_bar_is_linked_by_hand_with_a_relative_target();

    let ran = world.run(&["doctor"]);

    assert!(!ran.out.contains("bar: "), "{ran:?}");
}

fn world_with_a_deep_folder() -> World {
    let world = World::enabled(&["bar"]);
    assert_eq!(world.root.path().parent(), world.home.path().parent());
    std::fs::create_dir_all(world.at("real/deep")).unwrap();
    world
}

fn source_of_bar_from(world: &World, levels_up: usize) -> PathBuf {
    std::iter::repeat_n("..", levels_up)
        .collect::<PathBuf>()
        .join(world.root.path().file_name().unwrap())
        .join("bar")
        .join("c")
}

fn world_where_the_folder_of_the_link_is_itself_a_link(levels_up: usize) -> World {
    let world = world_with_a_deep_folder();
    link_folder_by_hand(&world.at("real/deep"), &world.at("locked"));
    link_by_hand(
        &source_of_bar_from(&world, levels_up),
        &world.at("locked/c"),
    );
    world
}

#[test]
fn given_a_relative_link_in_a_folder_that_is_a_link_when_status_diff_or_apply_then_it_is_ok() {
    let world = world_where_the_folder_of_the_link_is_itself_a_link(3);
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
    let before = world.target("locked/c");

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);
    let apply = world.run(&["apply"]);

    assert_eq!((status.code, apply.code), (0, 0), "{status:?} {apply:?}");
    assert_eq!(diff.code, 0, "{diff:?}");
    assert!(diff.out.contains("all enabled links in sync"), "{diff:?}");
    assert_eq!(marked(&status.out, "ok"), 1, "{status:?}");
    assert_eq!(marked(&apply.out, "ok"), 1, "{apply:?}");
    assert_eq!(world.target("locked/c"), before);
}

#[test]
fn given_a_broken_relative_link_in_a_folder_that_is_a_link_when_status_then_it_is_wrong() {
    let world = world_where_the_folder_of_the_link_is_itself_a_link(2);
    assert!(!world.at("locked/c").exists());

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "wrong"), 1, "{ran:?}");
}

#[test]
fn given_a_broken_relative_link_in_a_folder_that_is_a_link_when_remove_then_it_is_kept() {
    let world = world_where_the_folder_of_the_link_is_itself_a_link(2);
    assert!(!world.at("locked/c").exists());

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("locked/c"));
}

#[test]
fn given_a_working_relative_link_to_the_users_file_in_a_folder_that_is_a_link_when_remove_then_it_is_kept()
 {
    let world = world_where_the_folder_of_the_link_is_itself_a_link(2);
    let folder = world
        .home
        .path()
        .join(world.root.path().file_name().unwrap())
        .join("bar");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("c"), "the user's own").unwrap();
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "the user's own"
    );

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("points outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("locked/c"));
}

#[cfg(windows)]
fn junction(target: &Path, at: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([at, target])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(windows)]
fn world_where_the_folder_of_the_link_is_a_junction(levels_up: usize) -> World {
    let world = world_with_a_deep_folder();
    let home = world.home.path();
    junction(&home.join("real").join("deep"), &home.join("locked"));
    link_by_hand(
        &source_of_bar_from(&world, levels_up),
        &world.at("locked/c"),
    );
    world
}

#[cfg(windows)]
#[test]
fn given_a_relative_link_in_a_junction_when_status_or_remove_then_it_is_ok_and_deleted() {
    let world = world_where_the_folder_of_the_link_is_a_junction(2);
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );

    let status = world.run(&["status"]);
    let remove = world.run(&["remove", "bar"]);

    assert_eq!((status.code, remove.code), (0, 0), "{status:?} {remove:?}");
    assert_eq!(marked(&status.out, "ok"), 1, "{status:?}");
    assert!(std::fs::symlink_metadata(world.at("locked/c")).is_err());
}

#[cfg(windows)]
#[test]
fn given_a_broken_relative_link_in_a_junction_when_status_or_remove_then_it_is_wrong_and_kept() {
    let world = world_where_the_folder_of_the_link_is_a_junction(3);
    assert!(!world.at("locked/c").exists());

    let status = world.run(&["status"]);
    let remove = world.run(&["remove", "bar"]);

    assert_eq!((status.code, remove.code), (1, 2), "{status:?} {remove:?}");
    assert_eq!(marked(&status.out, "wrong"), 1, "{status:?}");
    assert!(
        remove.out.contains("may point outside dotfiles_root"),
        "{remove:?}"
    );
    assert!(world.is_link("locked/c"));
}

#[cfg(windows)]
#[test]
fn given_a_relative_link_written_with_forward_slashes_when_status_or_apply_then_wrong_and_repaired()
{
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    let written = source_of_bar_from(&world, 2)
        .to_string_lossy()
        .replace('\\', "/");
    link_by_hand(Path::new(&written), &world.at("locked/c"));
    assert!(!world.at("locked/c").exists());

    let status = world.run(&["status"]);
    let apply = world.run(&["apply"]);

    assert_eq!((status.code, apply.code), (1, 0), "{status:?} {apply:?}");
    assert_eq!(marked(&status.out, "wrong"), 1, "{status:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

fn world_where_the_destination_is_the_source_itself() -> World {
    let world = World::enabled(&["bar"]);
    let bar = world.root.path().join("bar");
    std::fs::create_dir(world.root.path().join("store")).unwrap();
    std::fs::rename(bar.join("c"), world.root.path().join("store/c")).unwrap();
    link_by_hand(&Path::new("..").join("store").join("c"), &bar.join("c"));
    link_folder_by_hand(&bar, &world.at("locked"));
    world
}

fn assert_the_source_is_kept(world: &World, ran: &Ran) {
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("is the source itself"), "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.root.path().join("bar").join("c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_a_relative_link_that_is_the_source_itself_when_remove_then_the_source_is_kept() {
    let world = world_where_the_destination_is_the_source_itself();

    let ran = world.run(&["remove", "bar"]);

    assert_the_source_is_kept(&world, &ran);
}

fn change_the_destination_of_bar(world: &World, to: &str) {
    let registry = world.root.path().join("dotfm.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    std::fs::write(&registry, text.replace("$HOME/locked/c", to)).unwrap();
}

/// Windows drops a dot at the end of a name, so `c.` is `c`.
#[cfg(windows)]
#[test]
fn given_a_relative_link_that_is_the_source_under_another_name_when_remove_then_the_source_is_kept()
{
    let world = world_where_the_destination_is_the_source_itself();
    change_the_destination_of_bar(&world, "$HOME/locked/c.");

    let ran = world.run(&["remove", "bar"]);

    assert_the_source_is_kept(&world, &ran);
}

#[cfg(windows)]
#[test]
fn given_a_relative_link_in_a_junction_whose_source_is_gone_when_remove_then_it_is_kept() {
    let world = world_where_the_folder_of_the_link_is_a_junction(2);
    std::fs::remove_file(world.root.path().join("bar").join("c")).unwrap();

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(
        ran.out.contains("may point outside dotfiles_root"),
        "{ran:?}"
    );
    assert!(world.is_link("locked/c"));
}

#[cfg(windows)]
#[test]
fn given_a_broken_relative_link_in_a_junction_behind_a_linked_folder_when_remove_then_it_is_kept() {
    let world = world_with_a_deep_folder();
    let home = world.home.path();
    let two = home.join("one").join("two");
    std::fs::create_dir_all(&two).unwrap();
    link_folder_by_hand(&two, &home.join("s"));
    junction(&home.join("real").join("deep"), &two.join("j"));
    change_the_destination_of_bar(&world, "$HOME/s/j/c");
    link_by_hand(&source_of_bar_from(&world, 3), &world.at("s/j/c"));
    assert!(!world.at("s/j/c").exists());

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(
        ran.out.contains("may point outside dotfiles_root"),
        "{ran:?}"
    );
    assert!(world.is_link("s/j/c"), "{ran:?}");
}

#[cfg(windows)]
#[test]
fn given_a_broken_relative_link_in_a_folder_linked_to_a_junction_when_remove_then_it_is_kept() {
    let world = world_with_a_deep_folder();
    let home = world.home.path();
    std::fs::create_dir(home.join("w")).unwrap();
    std::fs::create_dir(home.join("x")).unwrap();
    junction(home, &home.join("x").join("j"));
    link_folder_by_hand(&home.join("x").join("j").join("w"), &home.join("locked"));
    link_by_hand(&source_of_bar_from(&world, 2), &world.at("locked/c"));
    assert!(!world.at("locked/c").exists());

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(
        ran.out.contains("may point outside dotfiles_root"),
        "{ran:?}"
    );
    assert!(world.is_link("locked/c"), "{ran:?}");
}

fn source_of_bar(world: &World) -> PathBuf {
    world.root.path().join("bar").join("c")
}

fn assert_the_source_of_bar_is_whole(world: &World, ran: &Ran) {
    assert_eq!(
        std::fs::read_to_string(source_of_bar(world))
            .ok()
            .as_deref(),
        Some("c from dotfiles"),
        "{ran:?}"
    );
    assert!(!world.at("locked/c.bak").exists(), "{ran:?}");
}

fn world_whose_destination_folder_leads_into_the_dotfiles() -> World {
    let world = World::enabled(&["bar"]);
    link_folder_by_hand(&world.root.path().join("bar"), &world.at("locked"));
    world
}

#[test]
fn given_the_destination_is_the_source_file_itself_when_status_diff_or_doctor_then_it_is_ok() {
    let world = world_whose_destination_folder_leads_into_the_dotfiles();

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);
    let doctor = world.run(&["doctor"]);

    assert_eq!((status.code, diff.code), (0, 0), "{status:?} {diff:?}");
    assert_eq!(marked(&status.out, "ok"), 1, "{status:?}");
    assert!(diff.out.contains("all enabled links in sync"), "{diff:?}");
    assert!(!doctor.out.contains("locked/c"), "{doctor:?}");
}

#[test]
fn given_the_destination_is_the_source_file_itself_when_apply_then_it_is_ok_and_kept() {
    for args in [
        &["apply"][..],
        &["apply", "--force"],
        &["apply", "--relink"],
        &["--dry-run", "apply", "--force"],
    ] {
        let world = world_whose_destination_folder_leads_into_the_dotfiles();

        let ran = world.run(args);

        assert_the_source_of_bar_is_whole(&world, &ran);
        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    }
}

#[test]
fn given_the_destination_is_the_source_folder_itself_when_apply_then_it_is_ok_and_kept() {
    for args in [
        &["apply"][..],
        &["apply", "--force"],
        &["apply", "--relink"],
        &["--dry-run", "apply", "--force"],
    ] {
        let world = World::enabled(&["bar"]);
        std::fs::remove_file(source_of_bar(&world)).unwrap();
        std::fs::create_dir(source_of_bar(&world)).unwrap();
        std::fs::write(source_of_bar(&world).join("inner"), "inner").unwrap();
        link_folder_by_hand(&world.root.path().join("bar"), &world.at("locked"));

        let ran = world.run(args);

        assert_eq!(
            std::fs::read_to_string(source_of_bar(&world).join("inner")).unwrap(),
            "inner"
        );
        assert!(!world.at("locked/c.bak").exists());
        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    }
}

#[test]
fn given_the_destination_is_the_source_and_a_link_when_apply_relink_then_it_is_ok_and_kept() {
    let world = world_where_the_destination_is_the_source_itself();
    let written = std::fs::read_link(source_of_bar(&world)).unwrap();

    let ran = world.run(&["apply", "--relink"]);

    assert_the_source_of_bar_is_whole(&world, &ran);
    assert_eq!(std::fs::read_link(source_of_bar(&world)).unwrap(), written);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
}

/// Through the junction the relative path in the source leads nowhere.
#[cfg(windows)]
#[test]
fn given_the_destination_is_the_source_link_behind_a_junction_when_apply_then_error_and_it_is_kept()
{
    let world = World::enabled(&["bar"]);
    let bar = world.root.path().join("bar");
    std::fs::create_dir(world.root.path().join("store")).unwrap();
    std::fs::rename(bar.join("c"), world.root.path().join("store/c")).unwrap();
    let written = Path::new("..").join("store").join("c");
    link_by_hand(&written, &bar.join("c"));
    junction(&bar, &world.at("locked"));

    let ran = world.run(&["apply"]);

    assert_the_source_of_bar_is_whole(&world, &ran);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_the_error_names(&ran, "locked/c", &world.root.path().join("bar/c"));
    assert_eq!(std::fs::read_link(source_of_bar(&world)).unwrap(), written);
}

#[test]
fn given_the_source_is_a_link_to_the_file_at_the_destination_when_apply_force_then_it_is_kept() {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::rename(source_of_bar(&world), world.at("locked/c")).unwrap();
    link_by_hand(&world.at("locked/c"), &source_of_bar(&world));

    let ran = world.run(&["apply", "--force"]);

    assert_the_source_of_bar_is_whole(&world, &ran);
    assert!(!world.is_link("locked/c"));
    assert_eq!(
        std::fs::read_link(source_of_bar(&world)).unwrap(),
        world.at("locked/c")
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
}

#[test]
fn given_the_source_is_a_link_to_the_link_at_the_destination_when_apply_relink_then_it_is_kept() {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::rename(source_of_bar(&world), world.at("real")).unwrap();
    link_by_hand(&world.at("real"), &world.at("locked/c"));
    link_by_hand(&world.at("locked/c"), &source_of_bar(&world));

    let ran = world.run(&["apply", "--relink"]);

    assert_the_source_of_bar_is_whole(&world, &ran);
    assert_eq!(world.target("locked/c"), world.at("real"));
    assert_eq!(
        std::fs::read_link(source_of_bar(&world)).unwrap(),
        world.at("locked/c")
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
}

#[test]
fn given_the_destination_folder_holds_the_dotfiles_when_apply_force_then_error_and_it_is_kept() {
    let world = World::enabled(&["bar"]);
    let inside = world.at("locked/c");
    std::fs::create_dir_all(inside.join("bar")).unwrap();
    std::fs::write(inside.join("dotfm.toml"), REGISTRY).unwrap();
    std::fs::write(inside.join("bar/c"), "c from dotfiles").unwrap();
    let root = inside.display().to_string();

    for args in [
        &["--dry-run", "apply", "--force"][..],
        &["apply", "--force"],
    ] {
        let ran = world.run(&[&["--dotfiles", &root], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_the_error_names(&ran, "locked/c", &inside.join("bar/c"));
        assert_eq!(
            std::fs::read_to_string(inside.join("bar/c")).unwrap(),
            "c from dotfiles"
        );
        assert!(!world.at("locked/c.bak").exists());
    }
}

#[test]
fn given_a_tool_that_links_a_folder_and_a_file_in_it_when_apply_then_both_are_ok() {
    let world = World::enabled(&["bar"]);
    let folder = "[[tools.bar.links]]\nsrc = \"bar\"\ndst.windows = \"$HOME/locked\"\ndst.linux = \"$HOME/locked\"\n";
    let registry = REGISTRY.replacen(
        "[[tools.bar.links]]",
        &format!("{folder}[[tools.bar.links]]"),
        1,
    );
    std::fs::write(world.root.path().join("dotfm.toml"), registry).unwrap();

    let ran = world.run(&["apply"]);

    assert_the_source_of_bar_is_whole(&world, &ran);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::canonicalize(world.target("locked")).unwrap(),
        std::fs::canonicalize(world.root.path().join("bar")).unwrap()
    );
    assert_eq!(marked(&ran.out, "link"), 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    assert!(ran.out.find(" link ").unwrap() < ran.out.find(" ok ").unwrap());
}

/// `real` holds the dotfiles, and `dots` is a link to it.
fn world_whose_dotfiles_folder_is_reached_through_a_link(destination: &str) -> World {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir_all(world.at("real/bar")).unwrap();
    std::fs::write(world.at("real/bar/c"), "c from dotfiles").unwrap();
    std::fs::write(
        world.at("real/dotfm.toml"),
        REGISTRY.replace("$HOME/locked/c", destination),
    )
    .unwrap();
    link_folder_by_hand(&world.at("real"), &world.at("dots"));
    world
}

fn assert_the_error_names(ran: &Ran, destination: &str, source: &Path) {
    let message = ran
        .err
        .split("replacing destination")
        .nth(1)
        .unwrap_or_else(|| panic!("{ran:?}"));
    let (named, rest) = message.split_once("would take away the source").unwrap();
    assert!(named.trim_end().ends_with(destination), "{ran:?}");
    assert!(rest.contains(&source.display().to_string()), "{ran:?}");
}

fn assert_only_these_are_in_the_home_folder(world: &World, expected: &[&str]) {
    let mut names: Vec<String> = std::fs::read_dir(world.home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != ".config")
        .collect();
    names.sort();
    assert_eq!(names, expected);
}

#[test]
fn given_the_destination_is_a_link_the_dotfiles_are_reached_through_when_apply_then_it_is_kept() {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/dots");
    link_folder_by_hand(&world.at("dots"), &world.at("again"));
    let root = world.at("again").display().to_string();

    for args in [&["--dry-run", "apply"][..], &["apply"]] {
        let ran = world.run(&[&["--dotfiles", &root], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_the_error_names(&ran, "/dots", &world.at("again").join("bar/c"));
        assert_eq!(world.target("dots"), world.at("real"));
        assert_only_these_are_in_the_home_folder(&world, &["again", "dots", "real"]);
    }
}

#[test]
fn given_a_destination_folder_holding_the_dotfiles_through_a_link_when_apply_force_then_it_is_kept()
{
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/real");
    let root = world.at("dots").display().to_string();

    let ran = world.run(&["--dotfiles", &root, "apply", "--force"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_the_error_names(&ran, "/real", &world.at("dots").join("bar/c"));
    assert_only_these_are_in_the_home_folder(&world, &["dots", "real"]);
}

#[test]
fn given_a_second_link_to_the_dotfiles_at_the_destination_when_apply_then_it_is_pointed_at_the_source()
 {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/other");
    link_folder_by_hand(&world.at("real"), &world.at("other"));
    let root = world.at("dots").display().to_string();

    let ran = world.run(&["--dotfiles", &root, "apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("other")).unwrap(),
        "c from dotfiles"
    );
    assert_only_these_are_in_the_home_folder(&world, &["dots", "other", "real"]);
}

/// Windows counts the `..` in the source from the junction, not from the
/// folder the junction leads to.
#[cfg(windows)]
#[test]
fn given_a_source_link_in_a_junction_leads_to_the_destination_when_apply_relink_then_it_is_kept() {
    let world = World::enabled(&["bar"]);
    let dots = world.at("dots");
    let bar = world.at("deep").join("er").join("bar");
    std::fs::create_dir_all(&bar).unwrap();
    std::fs::create_dir_all(&dots).unwrap();
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::write(dots.join("dotfm.toml"), REGISTRY).unwrap();
    std::fs::write(world.at("real"), "c from dotfiles").unwrap();
    junction(&bar, &dots.join("bar"));
    link_by_hand(&world.at("real"), &world.at("locked/c"));
    link_by_hand(Path::new(r"..\..\locked\c"), &bar.join("c"));
    let root = dots.display().to_string();
    assert_eq!(
        std::fs::read_to_string(dots.join("bar/c")).unwrap(),
        "c from dotfiles"
    );

    let ran = world.run(&["--dotfiles", &root, "apply", "--relink"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    assert_eq!(world.target("locked/c"), world.at("real"));
    assert_eq!(std::fs::read_dir(world.at("locked")).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn given_a_destination_that_ends_in_a_slash_when_apply_then_the_old_link_is_replaced_and_gone() {
    for old_folder_exists in [true, false] {
        let world = World::enabled(&["bar"]);
        std::fs::remove_file(source_of_bar(&world)).unwrap();
        std::fs::create_dir(source_of_bar(&world)).unwrap();
        change_the_destination_of_bar(&world, "$HOME/locked/c/");
        std::fs::create_dir(world.at("locked")).unwrap();
        std::fs::create_dir(world.at("old")).unwrap();
        link_folder_by_hand(&world.at("old"), &world.at("locked/c"));
        if !old_folder_exists {
            std::fs::remove_dir(world.at("old")).unwrap();
        }

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(
            std::fs::canonicalize(world.at("locked/c")).unwrap(),
            std::fs::canonicalize(source_of_bar(&world)).unwrap()
        );
        assert_eq!(std::fs::read_dir(world.at("locked")).unwrap().count(), 1);
        if old_folder_exists {
            assert_eq!(std::fs::read_dir(world.at("old")).unwrap().count(), 0);
        }
    }
}

#[cfg(windows)]
#[test]
fn given_an_old_link_that_cannot_be_deleted_when_apply_then_error_and_the_old_link_is_back() {
    let world = World::enabled(&["bar"]);
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::create_dir(world.at("old")).unwrap();
    link_folder_by_hand(&world.at("old"), &world.at("locked/c"));
    let read_only = |sign: &str| {
        let changed = std::process::Command::new("attrib")
            .args([sign, "/l"])
            .arg(world.at("locked").join("c"))
            .status()
            .unwrap();
        assert!(changed.success());
    };
    read_only("+r");

    let ran = world.run(&["apply"]);

    read_only("-r");
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("removing stale symlink"), "{ran:?}");
    assert_eq!(world.target("locked/c"), world.at("old"));
    assert_eq!(std::fs::read_dir(world.at("locked")).unwrap().count(), 1);
}

/// Windows takes `lnk/..` out of a path before it opens anything.
#[cfg(windows)]
#[test]
fn given_a_dotfiles_path_that_names_a_link_and_leaves_it_when_apply_then_that_link_is_replaced() {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/lnk");
    std::fs::create_dir(world.at("old")).unwrap();
    link_folder_by_hand(&world.at("old"), &world.at("lnk"));
    let root = format!("{}/lnk/../real", world.home.path().display());

    let ran = world.run(&["--dotfiles", &root, "apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("lnk")).unwrap(),
        "c from dotfiles"
    );
}

#[cfg(windows)]
#[test]
fn given_a_destination_written_with_its_short_name_when_apply_then_error_and_the_link_is_kept() {
    for written in ["/DOTFIL~1", "/DOTFIL~1/"] {
        let destination = format!("$HOME{written}");
        let world = world_whose_dotfiles_folder_is_reached_through_a_link(&destination);
        link_folder_by_hand(&world.at("real"), &world.at("dotfiles-long"));
        assert!(world.is_link("DOTFIL~1"), "short names are off here");
        let root = world.at("dotfiles-long");

        for args in [&["--dry-run", "apply"][..], &["apply"]] {
            let ran = world.run(&[&["--dotfiles", root.to_str().unwrap()], args].concat());

            assert_eq!(ran.code, 1, "{ran:?}");
            assert_the_error_names(&ran, written, &root.join("bar/c"));
            assert_only_these_are_in_the_home_folder(&world, &["dotfiles-long", "dots", "real"]);
        }
    }
}

#[test]
fn given_a_destination_that_ends_in_two_dots_when_apply_then_error_and_nothing_is_moved() {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/dots/bar/..");
    let root = world.at("dots").display().to_string();

    for args in [
        &["--dry-run", "apply", "--force"][..],
        &["apply", "--force"],
        &["apply", "--relink"],
    ] {
        let ran = world.run(&[&["--dotfiles", &root], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_only_these_are_in_the_home_folder(&world, &["dots", "real"]);
        assert_eq!(world.target("dots"), world.at("real"));
        assert_eq!(std::fs::read_dir(world.at("real")).unwrap().count(), 2);
    }
}

#[cfg(windows)]
#[test]
fn given_a_link_in_front_of_two_dots_when_apply_then_that_link_is_pointed_at_the_source() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/old/x/..");
    std::fs::create_dir(world.at("other")).unwrap();
    link_folder_by_hand(&world.at("other"), &world.at("old"));

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("old")).unwrap(),
        "c from dotfiles"
    );
    assert_only_these_are_in_the_home_folder(&world, &["old", "other"]);
    assert_eq!(std::fs::read_dir(world.at("other")).unwrap().count(), 0);
}

#[test]
fn given_a_destination_folder_with_the_link_to_the_dotfiles_when_apply_force_then_it_is_kept() {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/box");
    std::fs::create_dir(world.at("box")).unwrap();
    link_folder_by_hand(&world.at("real"), &world.at("box/way"));
    let root = world.at("box").join("way").display().to_string();

    for args in [
        &["--dry-run", "apply", "--force"][..],
        &["apply", "--force"],
    ] {
        let ran = world.run(&[&["--dotfiles", &root], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_the_error_names(&ran, "/box", &world.at("box").join("way").join("bar/c"));
        assert_only_these_are_in_the_home_folder(&world, &["box", "dots", "real"]);
    }
}

#[test]
fn given_a_folder_at_a_destination_that_ends_in_a_slash_when_apply_force_then_it_is_backed_up() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/locked/c/");
    std::fs::create_dir_all(world.at("locked/c")).unwrap();
    std::fs::write(world.at("locked/c/mine"), "mine").unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c.bak/mine")).unwrap(),
        "mine"
    );
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[cfg(windows)]
#[test]
fn given_an_old_link_in_other_letter_case_that_cannot_be_deleted_when_apply_then_its_name_is_kept()
{
    for written in ["$HOME/locked/c", "$HOME/locked/c/"] {
        let world = World::enabled(&["bar"]);
        change_the_destination_of_bar(&world, written);
        std::fs::create_dir(world.at("locked")).unwrap();
        std::fs::create_dir(world.at("old")).unwrap();
        link_folder_by_hand(&world.at("old"), &world.at("locked/C"));
        let read_only = |sign: &str| {
            let changed = std::process::Command::new("attrib")
                .args([sign, "/l"])
                .arg(world.at("locked").join("c"))
                .status()
                .unwrap();
            assert!(changed.success());
        };
        read_only("+r");

        let ran = world.run(&["apply"]);

        read_only("-r");
        assert_eq!(ran.code, 1, "{ran:?}");
        assert_eq!(world.target("locked/C"), world.at("old"));
        let names: Vec<_> = std::fs::read_dir(world.at("locked"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["C"], "{written}");
    }
}

#[cfg(windows)]
#[test]
fn given_a_destination_name_with_a_colon_when_apply_force_then_no_file_elsewhere_is_touched() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/sub/c:s");
    std::fs::create_dir(world.at("sub")).unwrap();
    std::fs::write(world.at("s"), "mine").unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert!(!world.is_link("s"), "{ran:?}");
    assert_eq!(std::fs::read_to_string(world.at("s")).unwrap(), "mine");
    assert_only_these_are_in_the_home_folder(&world, &["s", "sub"]);
}

#[cfg(windows)]
#[test]
fn given_a_very_long_destination_with_a_short_name_when_apply_then_error_and_the_link_is_kept() {
    let deep = "d".repeat(230);
    let written = format!("/{deep}/DOTFIL~1");
    let world = world_whose_dotfiles_folder_is_reached_through_a_link(&format!("$HOME{written}"));
    std::fs::create_dir(world.at(&deep)).unwrap();
    let link = world.at(&deep).join("dotfiles-long");
    link_folder_by_hand(&world.at("real"), &link);

    for args in [&["--dry-run", "apply"][..], &["apply"]] {
        let ran = world.run(&[&["--dotfiles", link.to_str().unwrap()], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_the_error_names(&ran, &written, &link.join("bar/c"));
        let names: Vec<_> = std::fs::read_dir(world.at(&deep))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["dotfiles-long"]);
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn given_a_destination_in_other_letter_case_when_apply_then_error_and_the_link_is_kept() {
    let world = world_whose_dotfiles_folder_is_reached_through_a_link("$HOME/DOTS");
    let root = world.at("dots").display().to_string();

    for args in [&["--dry-run", "apply"][..], &["apply"]] {
        let ran = world.run(&[&["--dotfiles", &root], args].concat());

        assert_eq!(ran.code, 1, "{ran:?}");
        assert_the_error_names(&ran, "/DOTS", &world.at("dots").join("bar/c"));
        assert_only_these_are_in_the_home_folder(&world, &["dots", "real"]);
    }
}

#[test]
fn given_a_link_made_at_a_destination_that_ends_in_a_slash_when_remove_then_it_is_deleted() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/locked/c/");
    let applied = world.run(&["apply"]);
    assert_eq!(applied.code, 0, "{applied:?}");
    assert!(world.is_link("locked/c"));

    let status = world.run(&["status"]);
    let removed = world.run(&["remove", "bar"]);

    assert_eq!(status.code, 0, "{status:?}");
    assert_eq!(removed.code, 0, "{removed:?}");
    assert_eq!(marked(&removed.out, "rm"), 1, "{removed:?}");
    assert_eq!(std::fs::read_dir(world.at("locked")).unwrap().count(), 0);
    assert_eq!(
        std::fs::read_to_string(source_of_bar(&world)).unwrap(),
        "c from dotfiles"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn given_hard_links_and_other_letter_case_when_apply_force_then_only_the_named_file_is_moved() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/locked/C");
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::write(world.at("locked/c"), "mine").unwrap();
    let others = ["a", "b", "d", "e", "f", "x", "y", "z"];
    for other in others {
        std::fs::hard_link(world.at("locked/c"), world.at("locked").join(other)).unwrap();
    }

    let ran = world.run(&["apply", "--force"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.is_link("locked/c"), "{ran:?}");
    assert!(world.at("locked/c.bak").exists(), "{ran:?}");
    for other in others {
        assert!(!world.is_link(&format!("locked/{other}")), "{other}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn given_a_file_whose_name_differs_only_in_letter_case_when_apply_force_then_it_is_not_touched() {
    let world = World::enabled(&["bar"]);
    change_the_destination_of_bar(&world, "$HOME/locked/C");
    std::fs::create_dir(world.at("locked")).unwrap();
    std::fs::write(world.at("locked/c"), "mine").unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.is_link("locked/C"), "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "mine"
    );
}

fn world_whose_destination_folder_leads_to_another_dotfiles_folder() -> World {
    let world = World::enabled(&["bar"]);
    let other = world.root.path().join("other");
    std::fs::create_dir(&other).unwrap();
    link_folder_by_hand(&other, &world.at("locked"));
    world
}

fn assert_the_error_says_it_is_in_the_dotfiles_folder(ran: &Ran, destination: &str) {
    assert_eq!(ran.code, 1, "{ran:?}");
    let named = format!("{destination} is in the dotfiles folder");
    assert!(ran.err.contains(&named), "{ran:?}");
    assert!(!ran.err.contains("--force"), "{ran:?}");
}

#[test]
fn given_the_destination_is_another_dotfiles_file_when_apply_force_then_error_and_it_is_kept() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let other = world.root.path().join("other");
    std::fs::write(other.join("c"), "another file").unwrap();

    for args in [
        &["apply"][..],
        &["--dry-run", "apply", "--force"],
        &["apply", "--force"],
    ] {
        let ran = world.run(args);

        assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, "/locked/c");
        assert_eq!(
            std::fs::read_to_string(other.join("c")).unwrap(),
            "another file"
        );
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 1, "{ran:?}");
    }
}

#[test]
fn given_the_destination_is_another_dotfiles_link_when_apply_then_error_and_it_is_kept() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let other = world.root.path().join("other");
    std::fs::write(other.join("d"), "another file").unwrap();
    link_by_hand(Path::new("d"), &other.join("c"));

    for args in [
        &["--dry-run", "apply"][..],
        &["apply"],
        &["apply", "--force"],
    ] {
        let ran = world.run(args);

        assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, "/locked/c");
        assert_eq!(
            std::fs::read_link(other.join("c")).unwrap(),
            Path::new("d"),
            "{ran:?}"
        );
    }
}

#[test]
fn given_a_link_of_the_user_in_the_dotfiles_when_remove_then_it_is_kept_and_the_tool_disabled() {
    for written in [
        Path::new("d").to_path_buf(),
        Path::new("..").join("bar").join("c"),
    ] {
        let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
        let link = link_of_the_user_beside_another_file(&world, &written);

        let previewed = world.run(&["--dry-run", "remove", "bar"]);
        assert!(world.config_text().contains("bar"), "{previewed:?}");
        let removed = world.run(&["remove", "bar"]);

        assert_said_to_be_kept_in_the_dotfiles_folder(&previewed);
        assert_said_to_be_kept_in_the_dotfiles_folder(&removed);
        assert_eq!(std::fs::read_link(link).unwrap(), written);
        assert!(!world.config_text().contains("bar"), "{removed:?}");
    }
}

#[test]
fn given_an_absolute_link_through_the_linked_folder_when_remove_then_it_is_kept() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let written = world.at("locked").join("d");
    let link = link_of_the_user_beside_another_file(&world, &written);

    let previewed = world.run(&["--dry-run", "remove", "bar"]);
    assert!(world.config_text().contains("bar"), "{previewed:?}");
    let removed = world.run(&["remove", "bar"]);

    assert_said_to_be_kept_in_the_dotfiles_folder(&previewed);
    assert_said_to_be_kept_in_the_dotfiles_folder(&removed);
    assert_eq!(std::fs::read_link(link).unwrap(), written);
    assert!(!world.config_text().contains("bar"), "{removed:?}");
}

fn link_of_the_user_beside_another_file(world: &World, written: &Path) -> PathBuf {
    let other = world.root.path().join("other");
    std::fs::write(other.join("d"), "another file").unwrap();
    link_by_hand(written, &other.join("c"));
    other.join("c")
}

fn assert_said_to_be_kept_in_the_dotfiles_folder(ran: &Ran) {
    assert_eq!(ran.code, 2, "{ran:?}");
    assert_eq!(marked(&ran.out, "skip"), 1, "{ran:?}");
    assert!(
        ran.out.contains("/locked/c is in the dotfiles folder")
            && ran.out.contains("not treated as made by dotfm"),
        "{ran:?}"
    );
}

#[test]
fn given_the_home_folder_is_a_link_to_the_dotfiles_folder_when_remove_then_the_link_is_deleted() {
    let world = World::enabled(&["bar"]);
    let inside = world.root.path().join("locked");
    std::fs::create_dir(&inside).unwrap();
    link_by_hand(&Path::new("..").join("bar").join("c"), &inside.join("c"));
    let me = world.at("me");
    link_folder_by_hand(world.root.path(), &me);
    let me = me.display().to_string();

    let ran = world.run_env(
        &["remove", "bar"],
        &[("HOME", Some(&me)), ("USERPROFILE", Some(&me))],
    );

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        std::fs::symlink_metadata(inside.join("c")).is_err(),
        "{ran:?}"
    );
    assert!(world.root.path().join("bar/c").is_file(), "{ran:?}");
}

#[test]
fn given_a_link_made_by_apply_in_the_dotfiles_when_remove_then_it_is_deleted() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let applied = world.run(&["apply"]);
    assert_eq!(applied.code, 0, "{applied:?}");
    assert!(world.is_link("locked/c"), "{applied:?}");

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!world.is_link("locked/c"), "{ran:?}");
    assert!(world.root.path().join("bar/c").is_file(), "{ran:?}");
}

#[test]
fn given_another_dotfiles_link_that_leads_to_the_source_when_apply_relink_then_it_is_kept() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let link = world.root.path().join("other").join("c");
    let written = Path::new("..").join("bar").join("c");
    link_by_hand(&written, &link);

    let ran = world.run(&["apply", "--relink"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 1, "{ran:?}");
    assert_eq!(std::fs::read_link(&link).unwrap(), written);
}

#[test]
fn given_a_tool_that_links_a_folder_and_another_file_into_it_when_apply_force_then_it_is_kept() {
    let world = World::enabled(&["bar"]);
    let other = world.root.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("c"), "another file").unwrap();
    let folder_first = "[[tools.bar.links]]\nsrc = \"other\"\ndst.windows = \"$HOME/locked\"\n\
                        dst.linux = \"$HOME/locked\"\n[[tools.bar.links]]\nsrc = \"bar/c\"";
    std::fs::write(
        world.root.path().join("dotfm.toml"),
        REGISTRY.replace("[[tools.bar.links]]\nsrc = \"bar/c\"", folder_first),
    )
    .unwrap();

    let ran = world.run(&["apply", "--force"]);

    assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, "/locked/c");
    assert!(world.is_link("locked"), "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(other.join("c")).unwrap(),
        "another file"
    );
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 1, "{ran:?}");
}

/// Everything in the home folder is then in the dotfiles folder.
#[test]
fn given_the_home_folder_is_the_dotfiles_folder_when_apply_force_then_the_file_is_backed_up() {
    let world = World::enabled(&["bar"]);
    for (file, text) in [
        ("dotfm.toml", REGISTRY),
        ("bar/c", "c from dotfiles"),
        ("locked/c", "old"),
    ] {
        std::fs::create_dir_all(world.at(file).parent().unwrap()).unwrap();
        std::fs::write(world.at(file), text).unwrap();
    }
    let elsewhere = TempDir::new().unwrap();
    let through_a_link = elsewhere.path().join("me");
    link_folder_by_hand(world.home.path(), &through_a_link);
    let me = through_a_link.display().to_string();

    let ran = world.run_env(
        &["--dotfiles", &me, "apply", "--force"],
        &[("HOME", Some(&me)), ("USERPROFILE", Some(&me))],
    );

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "bak"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_the_home_folder_is_a_link_to_the_dotfiles_folder_when_apply_force_then_it_is_backed_up() {
    let world = World::enabled(&["bar"]);
    let old = world.root.path().join("locked");
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("c"), "old").unwrap();
    let me = world.at("me");
    link_folder_by_hand(world.root.path(), &me);
    let me = me.display().to_string();

    let ran = world.run_env(
        &["apply", "--force"],
        &[("HOME", Some(&me)), ("USERPROFILE", Some(&me))],
    );

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "bak"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(old.join("c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_a_link_apply_made_in_a_linked_dotfiles_folder_when_its_source_moves_then_it_is_updated() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let first = world.run(&["apply"]);
    assert_eq!(first.code, 0, "{first:?}");
    let bar = world.root.path().join("bar");
    std::fs::rename(bar.join("c"), bar.join("d")).unwrap();
    std::fs::write(
        world.root.path().join("dotfm.toml"),
        REGISTRY.replace("bar/c", "bar/d"),
    )
    .unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

/// Windows counts the `..` in a link from the junction as written, not from
/// the folder the junction leads to.
#[cfg(windows)]
#[test]
fn given_a_link_in_a_junction_leads_to_another_dotfiles_file_when_apply_force_then_it_is_kept() {
    let world = World::enabled(&["bar"]);
    let dots = world.at("dots");
    let deep = world.at("deep").join("er").join("bar");
    for folder in [&deep, &dots.join("other"), &dots.join("bar")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(dots.join("other/c"), "another file").unwrap();
    std::fs::write(dots.join("bar/c"), "c from dotfiles").unwrap();
    std::fs::write(
        dots.join("dotfm.toml"),
        REGISTRY.replace("$HOME/locked/c", "$HOME/j/x/c"),
    )
    .unwrap();
    junction(&deep, &world.at("j"));
    link_folder_by_hand(Path::new(r"..\dots\other"), &deep.join("x"));
    assert_eq!(
        std::fs::read_to_string(world.at("j/x/c")).unwrap(),
        "another file"
    );
    let root = dots.display().to_string();

    let ran = world.run(&["--dotfiles", &root, "apply", "--force"]);

    assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, "/j/x/c");
    assert_eq!(std::fs::read_dir(dots.join("other")).unwrap().count(), 1);
}

#[test]
fn given_a_link_apply_made_in_a_linked_dotfiles_folder_when_apply_relink_then_it_is_made_again() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let first = world.run(&["apply"]);
    assert_eq!(first.code, 0, "{first:?}");

    let ran = world.run(&["apply", "--relink"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_the_dotfiles_folder_got_another_name_when_apply_then_its_own_link_in_it_is_updated() {
    let world = World::enabled(&["bar"]);
    for (file, text) in [("dotfm.toml", REGISTRY), ("bar/c", "c from dotfiles")] {
        let path = world.at("before").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir(world.at("before/other")).unwrap();
    link_folder_by_hand(&world.at("before/other"), &world.at("locked"));
    let before = world.at("before").display().to_string();
    let first = world.run(&["--dotfiles", &before, "apply"]);
    assert_eq!(first.code, 0, "{first:?}");
    std::fs::rename(world.at("before"), world.at("after")).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(world.at("locked")).unwrap();
    #[cfg(unix)]
    std::fs::remove_file(world.at("locked")).unwrap();
    link_folder_by_hand(&world.at("after/other"), &world.at("locked"));
    let after = world.at("after").display().to_string();

    let ran = world.run(&["--dotfiles", &after, "apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[test]
fn given_userprofile_is_a_link_to_the_dotfiles_folder_when_apply_force_then_it_is_backed_up() {
    let world = World::enabled(&["bar"]);
    std::fs::write(
        world.root.path().join("dotfm.toml"),
        REGISTRY.replace("$HOME/locked/c", "$USERPROFILE/locked/c"),
    )
    .unwrap();
    let old = world.root.path().join("locked");
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("c"), "old").unwrap();
    let me = world.at("me");
    link_folder_by_hand(world.root.path(), &me);
    let me = me.display().to_string();

    let ran = world.run_env(&["apply", "--force"], &[("USERPROFILE", Some(&me))]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "bak"), 1, "{ran:?}");
}

#[test]
fn given_a_second_link_to_the_dotfiles_beside_the_first_when_apply_force_then_its_file_is_kept() {
    for second in ["again", "sub/dots"] {
        let destination = format!("/{second}/c");
        let world =
            world_whose_dotfiles_folder_is_reached_through_a_link(&format!("$HOME{destination}"));
        std::fs::create_dir(world.at("sub")).unwrap();
        link_folder_by_hand(&world.at("real"), &world.at(second));
        std::fs::write(world.at("real/c"), "another file").unwrap();
        let root = world.at("dots").display().to_string();

        let ran = world.run(&["--dotfiles", &root, "apply", "--force"]);

        assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, &destination);
        assert_eq!(
            std::fs::read_to_string(world.at("real/c")).unwrap(),
            "another file"
        );
        assert!(!world.at("real/c.bak").exists(), "{ran:?}");
    }
}

#[test]
fn given_a_source_that_is_a_link_to_outside_when_it_moves_in_dotfm_toml_then_its_link_is_updated() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let bar = world.root.path().join("bar");
    std::fs::remove_file(bar.join("c")).unwrap();
    for name in ["c", "d"] {
        std::fs::write(world.at(name), format!("{name} from outside")).unwrap();
        link_by_hand(&world.at(name), &bar.join(name));
    }
    let first = world.run(&["apply"]);
    assert_eq!(first.code, 0, "{first:?}");
    std::fs::write(
        world.root.path().join("dotfm.toml"),
        REGISTRY.replace("bar/c", "bar/d"),
    )
    .unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "d from outside"
    );
}

#[test]
fn given_a_copy_of_the_dotfiles_folder_when_apply_then_the_link_copied_with_it_is_updated() {
    let world = World::enabled(&["bar"]);
    for folder in ["old", "new"] {
        for (file, text) in [("dotfm.toml", REGISTRY), ("bar/c", folder)] {
            let path = world.at(folder).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir(world.at(folder).join("other")).unwrap();
        link_by_hand(&world.at("old/bar/c"), &world.at(folder).join("other/c"));
    }
    link_folder_by_hand(&world.at("new/other"), &world.at("locked"));
    let root = world.at("new").display().to_string();

    let ran = world.run(&["--dotfiles", &root, "apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "new"
    );
}

#[test]
fn given_a_link_of_the_user_to_outside_or_broken_when_apply_force_then_error_and_it_is_kept() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    std::fs::write(world.at("outside"), "outside").unwrap();
    for target in [world.at("outside"), "gone".into()] {
        let link = world.root.path().join("other/c");
        link_by_hand(&target, &link);

        for args in [&["apply"][..], &["apply", "--force"]] {
            let ran = world.run(args);

            assert_the_error_says_it_is_in_the_dotfiles_folder(&ran, "/locked/c");
            assert_eq!(std::fs::read_link(&link).unwrap(), target, "{ran:?}");
        }
        std::fs::remove_file(&link).unwrap();
    }
}

#[test]
fn given_an_absolute_link_of_the_user_into_the_dotfiles_or_broken_when_apply_then_it_is_replaced() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let other = world.root.path().join("other");
    std::fs::write(other.join("real"), "the user's").unwrap();
    for target in [other.join("real"), world.at("gone")] {
        link_by_hand(&target, &other.join("c"));

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(marked(&ran.out, "upd"), 1, "{ran:?}");
        assert_eq!(
            std::fs::read_to_string(other.join("c")).unwrap(),
            "c from dotfiles"
        );
        assert!(!other.join("c.bak").exists(), "{ran:?}");
        std::fs::remove_file(other.join("c")).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(other.join("real")).unwrap(),
        "the user's"
    );
}

#[test]
fn given_a_link_apply_made_that_it_cannot_tell_when_apply_then_the_error_says_how_to_go_on() {
    let world = world_whose_destination_folder_leads_to_another_dotfiles_folder();
    let link = world.root.path().join("other/c");
    std::fs::write(world.at("outside"), "outside").unwrap();
    link_by_hand(&world.at("outside"), &link);

    let refused = world.run(&["apply"]);

    assert_the_error_says_it_is_in_the_dotfiles_folder(&refused, "/locked/c");
    assert!(refused.err.contains("delete the link"), "{refused:?}");
    std::fs::remove_file(&link).unwrap();
    let again = world.run(&["apply"]);
    assert_eq!(again.code, 0, "{again:?}");

    std::fs::remove_file(&link).unwrap();
    std::fs::write(&link, "a file").unwrap();
    let file = world.run(&["apply"]);
    assert_the_error_says_it_is_in_the_dotfiles_folder(&file, "/locked/c");
    assert!(!file.err.contains("delete"), "{file:?}");
}

/// A world whose dotfiles are in the folder `dots` of the home directory, with
/// `dotfiles_root` written as `value` and `bar` enabled.
fn world_with_dotfiles_root_written_as(value: &str) -> World {
    let world = World::no_config();
    for (file, text) in [("dotfm.toml", REGISTRY), ("bar/c", "c from dotfiles")] {
        let path = world.at("dots").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    world.write_config(&format!("dotfiles_root = '{value}'\nenabled = [\"bar\"]\n"));
    world
}

#[test]
fn given_dotfiles_root_begins_with_the_home_folder_sign_when_any_command_then_it_is_expanded() {
    for value in ["~/dots", "$HOME/dots", "${HOME}/dots"] {
        let world = world_with_dotfiles_root_written_as(value);
        let elsewhere = world.root.path();

        for args in [&["list"][..], &["apply"], &["status"]] {
            let ran = world.run_in(elsewhere, args);
            assert_eq!(ran.code, 0, "{value}: {ran:?}");
        }
        assert_eq!(
            std::fs::read_to_string(world.at("locked/c")).unwrap(),
            "c from dotfiles"
        );
        let ran = world.run_in(elsewhere, &["remove", "bar"]);
        assert_eq!(ran.code, 0, "{value}: {ran:?}");
        assert!(!world.is_link("locked/c"), "{value}: {ran:?}");
    }
}

#[test]
fn given_a_relative_dotfiles_root_when_any_command_then_error_names_it_and_nothing_changes() {
    for value in ["dots", "./dots", "$DOTFM_NOT_SET/dots"] {
        let world = world_with_dotfiles_root_written_as(value);
        let before = world.config_text();
        for args in [
            &["apply"][..],
            &["--dry-run", "apply"],
            &["status"],
            &["diff"],
            &["list"],
            &["doctor"],
            &["add", "foo"],
            &["remove", "bar"],
        ] {
            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{args:?}: {ran:?}");
            for named in [
                "dotfiles_root",
                value,
                &world.config().display().to_string(),
            ] {
                assert!(ran.err.contains(named), "{args:?}: {named}: {ran:?}");
            }
            assert!(!world.at("locked").exists(), "{args:?}: {ran:?}");
            assert_eq!(world.config_text(), before, "{args:?}: {ran:?}");
        }

        let ran = world.run(&["--dotfiles", "dots", "apply"]);

        assert_eq!(ran.code, 0, "{ran:?}");
        assert_eq!(
            std::fs::read_to_string(world.at("locked/c")).unwrap(),
            "c from dotfiles"
        );
    }
}

#[test]
fn given_a_full_dotfiles_root_with_a_variable_name_in_it_when_apply_then_it_is_used_as_written() {
    let world = world_with_dotfiles_root_written_as("unused");
    std::fs::rename(world.at("dots"), world.at("$HOME")).unwrap();
    let root = world.at("$HOME").display().to_string();
    world.write_config(&format!("dotfiles_root = '{root}'\nenabled = [\"bar\"]\n"));

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("locked/c")).unwrap(),
        "c from dotfiles"
    );
}

#[cfg(windows)]
#[test]
fn given_a_file_where_no_link_can_be_made_when_apply_force_then_the_file_is_back_and_no_bak_is_left()
 {
    let world = World::enabled(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/b")).unwrap();
    std::fs::create_dir(world.root.path().join("foo/b")).unwrap();
    std::fs::create_dir(world.at("sub")).unwrap();
    std::fs::write(world.at("sub/b"), "mine").unwrap();

    let ran =
        while_no_folder_can_be_added_to(&world.at("sub"), || world.run(&["apply", "--force"]));

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("creating symlink"), "{ran:?}");
    assert_eq!(std::fs::read_to_string(world.at("sub/b")).unwrap(), "mine");
    assert!(!world.at("sub/b.bak").exists(), "{ran:?}");
}

#[cfg(windows)]
fn while_no_folder_can_be_added_to<T>(folder: &Path, act: impl FnOnce() -> T) -> T {
    let everyone = "*S-1-1-0";
    let icacls = |rule: [&str; 2]| {
        let done = Command::new("icacls")
            .arg(folder)
            .args(rule)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    icacls(["/deny", &format!("{everyone}:(AD)")]);
    let done = act();
    icacls(["/remove:d", everyone]);
    done
}

/// Destinations that are still not a full path when `~` and the variables in
/// them are expanded, for a run whose environment is `A_RELATIVE_VALUE`.
fn destinations_that_are_not_full_paths() -> Vec<&'static str> {
    let mut all = vec![
        "apps/c",
        "./apps/c",
        "$DOTFM_NOT_SET/c",
        "$DOTFM_RELATIVE/c",
    ];
    if cfg!(windows) {
        all.push("C:apps/c");
    }
    all
}

const A_RELATIVE_VALUE: &[(&str, Option<&str>)] =
    &[("DOTFM_RELATIVE", Some("apps")), ("DOTFM_NOT_SET", None)];

/// `foo` and `bar` are enabled. `bar` has two links: the first to `first` in
/// the home folder, the second to `destination`.
fn world_whose_second_link_of_bar_goes_to(destination: &str) -> World {
    let world = World::enabled(&["foo", "bar"]);
    change_the_destination_of_bar(&world, "$HOME/first");
    let registry = world.root.path().join("dotfm.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    let second = format!(
        "\n[[tools.bar.links]]\nsrc = \"elsewhere/e\"\ndst.windows = '{destination}'\ndst.linux = '{destination}'\n"
    );
    std::fs::write(&registry, text + &second).unwrap();
    world
}

fn assert_the_destination_is_refused(world: &World, destination: &str, told: &str) {
    let registry = world.root.path().join("dotfm.toml");
    for named in ["bar", destination, &registry.display().to_string()] {
        assert!(told.contains(named), "{destination}: {named}: {told}");
    }
}

#[test]
fn given_a_destination_that_is_not_a_full_path_when_apply_then_that_tool_fails_and_nothing_is_made()
{
    for destination in destinations_that_are_not_full_paths() {
        for args in [
            &["--dry-run", "apply"][..],
            &["apply"],
            &["apply", "--force"],
        ] {
            let world = world_whose_second_link_of_bar_goes_to(destination);
            let started_in = TempDir::new().unwrap();

            let ran = world.run_with(started_in.path(), args, A_RELATIVE_VALUE);

            assert_eq!(ran.code, 1, "{destination}: {args:?}: {ran:?}");
            assert_the_destination_is_refused(&world, destination, &ran.err);
            assert_eq!(
                std::fs::read_dir(started_in.path()).unwrap().count(),
                0,
                "{destination}: {args:?}: {ran:?}"
            );
            assert!(!world.is_link("first"), "{destination}: {args:?}: {ran:?}");
            assert_eq!(
                world.is_link("a"),
                !args.contains(&"--dry-run"),
                "{destination}: {args:?}: {ran:?}"
            );
        }
    }
}

/// Both links of `bar` and those of `foo` are made, and then the second
/// destination of `bar` is changed to `destination`.
fn world_whose_second_destination_of_bar_was_changed_to(destination: &str) -> World {
    let world = world_whose_second_link_of_bar_goes_to("$HOME/second");
    let ran = world.run(&["apply"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let registry = world.root.path().join("dotfm.toml");
    let text = std::fs::read_to_string(&registry).unwrap();
    std::fs::write(&registry, text.replace("$HOME/second", destination)).unwrap();
    world
}

#[test]
fn given_a_destination_that_is_not_a_full_path_when_checked_then_it_is_named_and_the_rest_is_shown()
{
    for destination in destinations_that_are_not_full_paths() {
        let nothing_linked = world_whose_second_link_of_bar_goes_to(destination);
        let all_else_linked = world_whose_second_destination_of_bar_was_changed_to(destination);
        for args in [&["status"][..], &["diff"], &["doctor"]] {
            for world in [&nothing_linked, &all_else_linked] {
                let ran = world.run_with(world.home.path(), args, A_RELATIVE_VALUE);

                assert_eq!(ran.code, 1, "{destination}: {args:?}: {ran:?}");
                assert_the_destination_is_refused(world, destination, &ran.out);
            }

            let ran = nothing_linked.run_with(nothing_linked.home.path(), args, A_RELATIVE_VALUE);

            for other in ["first", "a"] {
                let shown = format!("{}/{other}", nothing_linked.home.path().display());
                assert!(ran.out.contains(&shown), "{destination}: {args:?}: {ran:?}");
            }
        }
    }
}

#[test]
fn given_a_destination_that_is_not_a_full_path_when_remove_then_it_is_named_and_the_tool_disabled()
{
    let not_deleted = "a link made there earlier is not deleted";
    for destination in destinations_that_are_not_full_paths() {
        let world = world_whose_second_destination_of_bar_was_changed_to(destination);
        let started_in = TempDir::new().unwrap();
        let counted_from_there = destination
            .replace("$DOTFM_RELATIVE", "apps")
            .replace("C:", "");
        let made_earlier = started_in.path().join(counted_from_there);
        std::fs::create_dir(made_earlier.parent().unwrap()).unwrap();
        link_by_hand(&world.root.path().join("elsewhere/e"), &made_earlier);
        let config_before = world.config_text();

        let ran = world.run_with(
            started_in.path(),
            &["--dry-run", "remove", "bar"],
            A_RELATIVE_VALUE,
        );

        assert_eq!(ran.code, 2, "{destination}: {ran:?}");
        assert_the_destination_is_refused(&world, destination, &ran.out);
        assert!(ran.out.contains(not_deleted), "{destination}: {ran:?}");
        assert!(world.is_link("first"), "{destination}: {ran:?}");
        assert_eq!(world.config_text(), config_before, "{ran:?}");

        let ran = world.run_with(started_in.path(), &["remove", "bar"], A_RELATIVE_VALUE);

        assert_eq!(ran.code, 2, "{destination}: {ran:?}");
        assert_the_destination_is_refused(&world, destination, &ran.out);
        assert!(ran.out.contains(not_deleted), "{destination}: {ran:?}");
        assert!(!world.is_link("first"), "{destination}: {ran:?}");
        assert!(made_earlier.is_symlink(), "{destination}: {ran:?}");
        assert!(!world.config_text().contains("bar"), "{ran:?}");
    }
}

/// Values that begin with `~` and are not in the home folder of this user.
fn values_with_a_tilde_and_no_slash() -> [&'static str; 2] {
    ["~.apps/c", "~someone/c"]
}

#[test]
fn given_a_destination_with_a_tilde_and_no_slash_when_apply_then_it_is_refused() {
    for destination in values_with_a_tilde_and_no_slash() {
        for args in [&["--dry-run", "apply"][..], &["apply"]] {
            let world = world_whose_second_link_of_bar_goes_to(destination);
            let started_in = TempDir::new().unwrap();
            let mut beside_home = world.home.path().as_os_str().to_owned();
            beside_home.push(&destination[1..]);

            let ran = world.run_in(started_in.path(), args);

            let folder_beside_home = Path::new(&beside_home).parent().unwrap();
            let made = folder_beside_home.exists();
            if made {
                std::fs::remove_dir_all(folder_beside_home).unwrap();
            }
            assert!(!made, "{destination}: {args:?}: {ran:?}");
            assert_eq!(ran.code, 1, "{destination}: {args:?}: {ran:?}");
            assert_the_destination_is_refused(&world, destination, &ran.err);
            assert!(!world.is_link("first"), "{destination}: {args:?}: {ran:?}");
        }
    }
}

#[test]
fn given_a_destination_that_begins_with_a_tilde_and_a_slash_when_apply_then_it_is_in_the_home_folder()
 {
    let mut destinations = vec!["~/apps/c"];
    if cfg!(windows) {
        destinations.push("~\\apps\\c");
    }
    for destination in destinations {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(world.is_link("apps/c"), "{destination}: {ran:?}");
    }
}

#[test]
fn given_a_dotfiles_root_with_a_tilde_and_no_slash_when_any_command_then_it_is_refused() {
    for value in values_with_a_tilde_and_no_slash() {
        let world = world_with_dotfiles_root_written_as(value);
        for args in [&["apply"][..], &["status"], &["list"]] {
            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{value}: {args:?}: {ran:?}");
            for named in [
                "dotfiles_root",
                value,
                &world.config().display().to_string(),
            ] {
                assert!(ran.err.contains(named), "{value}: {named}: {ran:?}");
            }
            assert!(ran.err.contains("not a full path"), "{value}: {ran:?}");
        }
    }
}

/// Destinations with a variable that is not set after their first folder, and
/// the folder each one named while such a variable stayed as written.
const DESTINATIONS_WITH_AN_UNSET_VARIABLE_INSIDE: [(&str, &str); 3] = [
    ("$HOME/$DOTFM_NOT_SET/c", "$DOTFM_NOT_SET"),
    (
        "$HOME/${DOTFM_ALSO_NOT:-$DOTFM_NOT_SET}/c",
        "$DOTFM_NOT_SET",
    ),
    ("$HOME/${DOTFM_NOT_SET}-x/c", "${DOTFM_NOT_SET}-x"),
];

fn assert_the_unset_variable_is_named(world: &World, destination: &str, told: &str) {
    assert_the_destination_is_refused(world, destination, told);
    assert!(
        told.contains("the variable DOTFM_NOT_SET is not set"),
        "{destination}: {told}"
    );
}

#[test]
fn given_an_unset_variable_inside_a_destination_when_apply_then_that_tool_fails_and_names_it() {
    for (destination, folder) in DESTINATIONS_WITH_AN_UNSET_VARIABLE_INSIDE {
        for args in [&["--dry-run", "apply"][..], &["apply"]] {
            let world = world_whose_second_link_of_bar_goes_to(destination);

            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{destination}: {args:?}: {ran:?}");
            assert_the_unset_variable_is_named(&world, destination, &ran.err);
            assert!(!world.at(folder).exists(), "{destination}: {ran:?}");
            assert!(!world.is_link("first"), "{destination}: {args:?}: {ran:?}");
            assert_eq!(world.is_link("a"), args == ["apply"], "{ran:?}");
        }
    }
}

#[test]
fn given_an_unset_variable_inside_a_destination_when_checked_then_it_is_named() {
    for (destination, _) in DESTINATIONS_WITH_AN_UNSET_VARIABLE_INSIDE {
        let world = world_whose_second_destination_of_bar_was_changed_to(destination);
        for args in [&["status"][..], &["diff"], &["doctor"]] {
            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{destination}: {args:?}: {ran:?}");
            assert_the_unset_variable_is_named(&world, destination, &ran.out);
        }
    }
}

#[test]
fn given_an_unset_variable_inside_a_destination_when_remove_then_the_link_made_earlier_stays() {
    for (destination, folder) in DESTINATIONS_WITH_AN_UNSET_VARIABLE_INSIDE {
        let world = world_whose_second_destination_of_bar_was_changed_to(destination);
        let made_earlier = world.at(folder).join("c");
        std::fs::create_dir(world.at(folder)).unwrap();
        link_by_hand(&world.root.path().join("elsewhere/e"), &made_earlier);

        let ran = world.run(&["remove", "bar"]);

        assert_eq!(ran.code, 2, "{destination}: {ran:?}");
        assert_the_unset_variable_is_named(&world, destination, &ran.out);
        assert!(
            ran.out.contains("a link made there earlier is not deleted"),
            "{ran:?}"
        );
        assert!(made_earlier.is_symlink(), "{destination}: {ran:?}");
        assert!(!world.is_link("first"), "{destination}: {ran:?}");
        assert!(!world.config_text().contains("bar"), "{ran:?}");
    }
}

#[test]
fn given_a_default_or_a_doubled_dollar_sign_in_a_destination_when_apply_then_the_link_is_made() {
    for (destination, made) in [
        ("$HOME/${DOTFM_NOT_SET:-apps}/c", "apps/c"),
        ("$HOME/$$DOTFM_NOT_SET/c", "$DOTFM_NOT_SET/c"),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(world.is_link(made), "{destination}: {ran:?}");
    }
}

#[test]
fn given_an_unset_variable_inside_dotfiles_root_when_any_command_then_error_names_it() {
    let value = "$HOME/$DOTFM_NOT_SET/dots";
    let world = world_with_dotfiles_root_written_as(value);
    for args in [&["apply"][..], &["status"], &["list"]] {
        let ran = world.run(args);

        assert_eq!(ran.code, 1, "{args:?}: {ran:?}");
        for named in [
            "dotfiles_root",
            value,
            "the variable DOTFM_NOT_SET is not set",
            &world.config().display().to_string(),
        ] {
            assert!(ran.err.contains(named), "{args:?}: {named}: {ran:?}");
        }
    }
}

#[test]
fn given_a_default_with_a_variable_in_it_when_apply_then_the_default_is_expanded() {
    for (destination, made) in [
        ("${DOTFM_NOT_SET:-$HOME/.local/share}/c", ".local/share/c"),
        ("${DOTFM_NOT_SET:-${HOME}/.local/share}/c", ".local/share/c"),
        ("$HOME/${DOTFM_NOT_SET:-$DOTFM_RELATIVE}/c", "apps/c"),
        ("$HOME/${DOTFM_NOT_SET:-${DOTFM_NOT_SET:-in}-x}/c", "in-x/c"),
        ("$HOME/${DOTFM_NOT_SET:-$$in}/c", "$in/c"),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_with(world.home.path(), &["apply"], A_RELATIVE_VALUE);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(world.is_link(made), "{destination}: {ran:?}");
    }
}

#[test]
fn given_a_default_that_is_not_needed_when_apply_then_nothing_of_it_is_in_the_path() {
    for destination in [
        "$HOME/${DOTFM_RELATIVE:-$DOTFM_NOT_SET}/c",
        "$HOME/${DOTFM_RELATIVE:-${DOTFM_NOT_SET}}/c",
        "$HOME/${DOTFM_RELATIVE:-${DOTFM_NOT_SET:-${HOME}}}/c",
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_with(world.home.path(), &["apply"], A_RELATIVE_VALUE);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(world.is_link("apps/c"), "{destination}: {ran:?}");
    }
}

#[test]
fn given_a_dollar_sign_that_begins_no_variable_when_apply_then_it_stays_as_written() {
    for (destination, made) in [("$HOME/a$/c", "a$/c"), ("$HOME/$-x/c", "$-x/c")] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_with(world.home.path(), &["apply"], A_RELATIVE_VALUE);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(world.is_link(made), "{destination}: {ran:?}");
    }
}

#[test]
fn given_a_brace_that_is_not_complete_when_apply_then_that_tool_fails_and_the_rest_is_shown() {
    for (destination, incomplete) in [
        ("$HOME/${DOTFM_RELATIVE/c", "${DOTFM_RELATIVE/c"),
        (
            "$HOME/${DOTFM_RELATIVE:-${DOTFM_NOT_SET}/c",
            "${DOTFM_RELATIVE:-${DOTFM_NOT_SET}/c",
        ),
        ("$HOME/${}/c", "${}/c"),
        ("$HOME/${:-apps}/c", "${:-apps}/c"),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_with(world.home.path(), &["apply"], A_RELATIVE_VALUE);

        assert_eq!(ran.code, 1, "{destination}: {ran:?}");
        assert_the_destination_is_refused(&world, destination, &ran.err);
        assert!(
            ran.err.contains(&format!(
                "the `${{` in \"{incomplete}\" has no name or no closing"
            )),
            "{destination}: {ran:?}"
        );
        assert!(!world.is_link("first"), "{destination}: {ran:?}");
        assert!(world.is_link("a"), "{destination}: {ran:?}");
    }
}

const AN_EMPTY_VALUE: (&str, Option<&str>) = ("DOTFM_EMPTY", Some(""));

/// Whether a line of `told` ends with the path `below` the home folder, with
/// `/` and `\\` taken as the same.
fn names_a_path_in_the_home_folder(world: &World, told: &str, below: &str) -> bool {
    let wanted = format!("{}/{below}", world.home.path().display()).replace('\\', "/");
    told.replace('\\', "/")
        .lines()
        .any(|line| line.ends_with(&wanted))
}

#[test]
fn given_an_empty_variable_with_a_default_when_apply_then_the_default_is_used() {
    for (destination, below) in [
        ("$HOME/${DOTFM_EMPTY:-apps}/c", "apps/c"),
        ("${DOTFM_EMPTY:-$HOME/.local/share}/c", ".local/share/c"),
        ("$HOME/apps${DOTFM_EMPTY:-}/c", "apps/c"),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_env(&["--dry-run", "apply"], &[AN_EMPTY_VALUE]);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(
            names_a_path_in_the_home_folder(&world, &ran.out, below),
            "{destination}: {ran:?}"
        );
    }
}

#[test]
fn given_an_empty_variable_without_a_default_when_apply_then_that_tool_fails_and_names_it() {
    for destination in [
        "$DOTFM_EMPTY/c",
        "$HOME/$DOTFM_EMPTY/c",
        "$HOME/${DOTFM_EMPTY}x/c",
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_env(&["--dry-run", "apply"], &[AN_EMPTY_VALUE]);

        assert_eq!(ran.code, 1, "{destination}: {ran:?}");
        assert_the_destination_is_refused(&world, destination, &ran.err);
        assert!(
            ran.err
                .contains("the variable DOTFM_EMPTY is not set or is empty"),
            "{destination}: {ran:?}"
        );
    }
}

#[test]
fn given_an_empty_variable_that_has_a_fallback_when_apply_then_the_fallback_is_used() {
    for (destination, empty, below) in [
        ("$XDG_CONFIG_HOME/c", "XDG_CONFIG_HOME", ".config/c"),
        ("~/apps/c", "HOME", "apps/c"),
        ("$HOME/apps/c", "HOME", "apps/c"),
        ("$USERPROFILE/apps/c", "USERPROFILE", "apps/c"),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_env(&["--dry-run", "apply"], &[(empty, Some(""))]);

        assert_eq!(ran.code, 0, "{destination}: {ran:?}");
        assert!(
            names_a_path_in_the_home_folder(&world, &ran.out, below),
            "{destination}: {ran:?}"
        );
    }
}

#[test]
fn given_no_home_folder_but_empty_names_for_it_when_apply_then_that_tool_fails() {
    for (destination, other_name) in [
        ("~/c", Some("")),
        ("$HOME/c", Some("")),
        ("~/c", None),
        ("$HOME/c", None),
    ] {
        let world = world_whose_second_link_of_bar_goes_to(destination);

        let ran = world.run_env(
            &["--dry-run", "apply"],
            &[("HOME", Some("")), ("USERPROFILE", other_name)],
        );

        assert_eq!(ran.code, 1, "{destination}: {ran:?}");
        assert!(!ran.out.contains(" /c"), "{destination}: {ran:?}");
    }
}

#[test]
fn given_empty_names_for_the_config_when_any_command_then_the_one_in_the_home_folder_is_read() {
    let world = World::enabled(&["foo"]);
    for args in [&["list"][..], &["--dry-run", "apply"]] {
        let ran = world.run_env(
            args,
            &[("DOTFM_CONFIG", Some("")), ("XDG_CONFIG_HOME", Some(""))],
        );

        assert_eq!(ran.code, 0, "{args:?}: {ran:?}");
        assert!(ran.out.contains("foo"), "{args:?}: {ran:?}");
    }
}

#[test]
fn given_no_place_for_the_config_when_init_then_it_fails_and_makes_nothing_in_the_current_folder() {
    for other_name in [Some(""), None] {
        let world = World::no_config();

        let ran = world.run_with(
            world.root.path(),
            &["init"],
            &[
                ("DOTFM_CONFIG", None),
                ("XDG_CONFIG_HOME", None),
                ("HOME", Some("")),
                ("USERPROFILE", other_name),
            ],
        );

        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(ran.err.contains("XDG_CONFIG_HOME"), "{ran:?}");
        assert!(!world.root.path().join(".config").exists(), "{ran:?}");
    }
}

fn world_whose_registry_also_says(world: World, text: &str) -> World {
    let registry = world.root.path().join("dotfm.toml");
    let before = std::fs::read_to_string(&registry).unwrap();
    std::fs::write(&registry, format!("{before}\n{text}\n")).unwrap();
    world
}

/// The warnings on stderr that name `key` and the `dotfm.toml` of `world`.
fn warnings_about<'a>(world: &World, ran: &'a Ran, key: &str) -> Vec<&'a str> {
    let registry = world.root.path().join("dotfm.toml").display().to_string();
    ran.err
        .lines()
        .filter(|line| line.starts_with("warning: "))
        .filter(|line| line.contains(&format!("`{key}`")) && line.contains(&registry))
        .collect()
}

const A_DESTINATION: &str = "dst.windows = '$HOME/n'\ndst.linux = '$HOME/n'";

#[test]
fn given_a_misspelled_key_in_the_registry_when_apply_then_it_is_named_and_the_rest_is_applied() {
    let link = |rest: &str| format!("[[tools.n.links]]\n{rest}\n{A_DESTINATION}");
    for (text, key) in [
        ("[tool.n]".to_string(), "tool"),
        (
            "[tools.n]\nplatform = ['linux']".to_string(),
            "tools.n.platform",
        ),
        (
            "[[tools.n.link]]\nsrc = 'foo/a'".to_string(),
            "tools.n.link",
        ),
        (link("src = 'foo/a'\ndest = 'x'"), "tools.n.links.dest"),
        (
            link("src = 'foo/a'\ndst.window = 'x'"),
            "tools.n.links.dst.window",
        ),
        (
            link("src = { dir = 'foo', includes = ['a'] }"),
            "tools.n.links.src.includes",
        ),
        (
            "[[tools.n.post_apply]]\nrun = ['x']\nosx = ['linux']".to_string(),
            "tools.n.post_apply.osx",
        ),
        (
            "[tools.n.script]\nwin = 'x'".to_string(),
            "tools.n.script.win",
        ),
        (
            "[tools.n.unscript]\nwin = 'x'".to_string(),
            "tools.n.unscript.win",
        ),
        (
            "[tools.n.doctor]\nwin = 'x'".to_string(),
            "tools.n.doctor.win",
        ),
        (
            "[tools.\"a.b\"]\nnote = 'x'".to_string(),
            "tools.\"a.b\".note",
        ),
    ] {
        let world = world_whose_registry_also_says(World::enabled(&["foo"]), &text);

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{key}: {ran:?}");
        assert_eq!(warnings_about(&world, &ran, key).len(), 1, "{key}: {ran:?}");
        assert!(world.is_link("a"), "{key}: {ran:?}");
    }
}

#[test]
fn given_a_misspelled_key_written_twice_when_any_command_then_it_is_named_once_on_stderr() {
    let text = format!(
        "[[tools.n.links]]\nsrc = 'foo/a'\ndest = 'x'\n{A_DESTINATION}\n\
         [[tools.n.links]]\nsrc = 'foo/b'\ndest = 'y'\n{A_DESTINATION}"
    );
    for args in [
        &["apply"][..],
        &["--dry-run", "apply"],
        &["add", "bar"],
        &["add", "bar", "--apply"],
        &["add", "nosuch", "--apply"],
        &["remove", "foo"],
        &["status"],
        &["diff"],
        &["list"],
        &["doctor"],
        &["init", "--force", "--dotfiles", "<root>"],
    ] {
        let world = world_whose_registry_also_says(World::enabled(&["foo"]), &text);
        let root = world.root_arg();
        let args: Vec<&str> = args
            .iter()
            .map(|arg| if *arg == "<root>" { &root } else { *arg })
            .collect();

        let ran = world.run(&args);

        let named = warnings_about(&world, &ran, "tools.n.links.dest");
        assert_eq!(named.len(), 1, "{args:?}: {ran:?}");
        assert!(!ran.out.contains("tools.n"), "{args:?}: {ran:?}");
    }
}

#[test]
fn given_every_documented_key_in_the_registry_when_list_then_there_is_no_warning() {
    let text = format!(
        "[tools.n]\ndescription = 'n'\nplatforms = ['windows', 'linux']\n\
         script = {{ windows = 'x', linux = 'x' }}\n\
         unscript = {{ windows = 'x', linux = 'x' }}\n\
         doctor = {{ windows = 'x', linux = 'x' }}\n\
         [[tools.n.links]]\nsrc = {{ dir = 'foo', include = ['a'] }}\n{A_DESTINATION}\n\
         [[tools.n.post_apply]]\nrun = ['x']\nos = ['linux']"
    );
    let world = world_whose_registry_also_says(World::enabled(&["foo"]), &text);

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.err, "", "{ran:?}");
}

#[test]
fn given_a_misspelled_key_that_a_link_needs_when_apply_then_the_warning_comes_before_the_error() {
    let text = "[[tools.n.links]]\nsrc = 'foo/a'\ndest.windows = '$HOME/n'\ndest.linux = '$HOME/n'";
    let world = world_whose_registry_also_says(World::enabled(&["foo"]), text);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(
        warnings_about(&world, &ran, "tools.n.links.dest").len(),
        1,
        "{ran:?}"
    );
    assert!(ran.err.contains("missing field `dst`"), "{ran:?}");
    assert!(!world.is_link("a"), "{ran:?}");
}

/// A link of `tool` from `source` to `destination`, as `dotfm.toml` writes it.
fn a_link(tool: &str, source: &str, destination: &str) -> String {
    format!(
        "[[tools.{tool}.links]]\nsrc = '{source}'\n\
         dst.windows = '{destination}'\ndst.linux = '{destination}'\n"
    )
}

/// How many lines on stderr say that `destination` has another source in `tool`.
fn times_named(ran: &Ran, destination: &Path, sources: [&str; 2], tool: &str) -> usize {
    let with_slashes = |text: &str| text.replace('\\', "/");
    let destination = with_slashes(&destination.display().to_string());
    with_slashes(&ran.err)
        .lines()
        .filter(|line| {
            line.contains(&destination)
                && sources.iter().all(|source| line.contains(source))
                && line.contains(&format!("`{tool}`"))
        })
        .count()
}

#[test]
fn given_a_tool_with_two_sources_for_one_destination_when_apply_then_it_fails_and_names_both() {
    let other_case = if cfg!(any(windows, target_os = "macos")) {
        "$HOME/Locked/C"
    } else {
        "$HOME/locked/c"
    };
    for written in [
        "$HOME/locked/c",
        "~/locked/c",
        "$HOME/locked/c/",
        "$HOME/new/../locked/c",
        "$HOME/home/locked/c",
        "$HOME/new/../home/locked/c",
        other_case,
    ] {
        for args in [
            &["--dry-run", "apply"][..],
            &["apply"],
            &["apply", "--force"],
        ] {
            let world = world_whose_registry_also_says(
                World::enabled(&["foo", "bar"]),
                &a_link("bar", "elsewhere/e", written),
            );
            link_folder_by_hand(&world.at(""), &world.at("home"));

            let ran = world.run(args);

            assert_eq!(ran.code, 1, "{written}: {args:?}: {ran:?}");
            assert_eq!(
                times_named(&ran, &world.at("locked/c"), ["bar/c", "elsewhere/e"], "bar"),
                1,
                "{written}: {args:?}: {ran:?}"
            );
            assert!(!world.is_link("locked/c"), "{written}: {args:?}: {ran:?}");
            assert_eq!(world.is_link("a"), args[0] == "apply", "{ran:?}");
        }
    }
}

#[test]
fn given_two_tools_with_one_destination_when_apply_then_both_fail_and_the_link_stays() {
    for args in [
        &["apply"][..],
        &["apply", "foo"],
        &["apply", "bar"],
        &["apply", "--force"],
        &["apply", "--relink"],
    ] {
        let world = world_whose_registry_also_says(
            World::applied(&["foo", "bar"]),
            &a_link("bar", "elsewhere/e", "$HOME/a"),
        );
        let before = world.target("a");

        let ran = world.run(args);

        assert_eq!(ran.code, 1, "{args:?}: {ran:?}");
        for (tool, other) in [("foo", "bar"), ("bar", "foo")] {
            let applied = args
                .get(1)
                .is_none_or(|a| a.starts_with("--") || *a == tool);
            assert_eq!(
                times_named(&ran, &world.at("a"), ["foo/a", "elsewhere/e"], other),
                usize::from(applied),
                "{args:?}: {ran:?}"
            );
        }
        assert_eq!(world.target("a"), before, "{args:?}: {ran:?}");
    }
}

#[test]
fn given_one_destination_twice_without_a_contradiction_when_apply_then_it_is_linked() {
    let only_elsewhere = "[tools.other]\nplatforms = ['nowhere']\n".to_string();
    for (enabled, text) in [
        (&["foo", "bar"][..], a_link("bar", "foo/a", "$HOME/a")),
        (&["foo"], a_link("foo", "foo/a", "$HOME/a")),
        (&["foo"], a_link("bar", "elsewhere/e", "$HOME/a")),
        (&["foo"], a_link("foo", "elsewhere/e", "$HOME/new/a")),
        (
            &["foo", "other"],
            only_elsewhere + &a_link("other", "elsewhere/e", "$HOME/a"),
        ),
    ] {
        let world = world_whose_registry_also_says(World::enabled(enabled), &text);

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{text}: {ran:?}");
        assert!(world.target("a").ends_with("foo/a"), "{text}: {ran:?}");
    }
}

#[test]
#[cfg(unix)]
fn given_a_destination_that_leaves_a_linked_folder_when_apply_then_it_is_another_place() {
    for written in ["$HOME/way/../a", "$HOME/new/../way/../a"] {
        let world = world_whose_registry_also_says(
            World::enabled(&["foo", "bar"]),
            &a_link("bar", "elsewhere/e", written),
        );
        std::fs::create_dir_all(world.at("deep/inner")).unwrap();
        link_folder_by_hand(&world.at("deep/inner"), &world.at("way"));

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, 0, "{written}: {ran:?}");
        assert!(world.target("a").ends_with("foo/a"), "{written}: {ran:?}");
        assert!(
            world.target("deep/a").ends_with("elsewhere/e"),
            "{written}: {ran:?}"
        );
    }
}

#[test]
#[cfg(unix)]
fn given_a_destination_that_goes_through_a_file_when_apply_then_only_its_own_tool_fails() {
    let world = world_whose_registry_also_says(
        World::enabled(&["foo", "bar"]),
        &a_link("bar", "elsewhere/e", "$HOME/file/../a"),
    );
    std::fs::write(world.at("file"), "a file").unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(world.target("a").ends_with("foo/a"), "{ran:?}");
    assert!(!world.is_link("locked/c"), "{ran:?}");
}

#[test]
#[cfg(windows)]
fn given_a_relative_link_behind_a_junction_when_apply_then_the_place_is_where_windows_leads() {
    for (destination, exit) in [("$HOME/y/new/o", 1), ("$HOME/deep/y/new/o", 0)] {
        let world = world_whose_registry_also_says(
            World::enabled(&["bar"]),
            &(a_link("bar", "foo/a", destination)
                + &a_link("bar", "elsewhere/e", "$HOME/jn/rel/new/o")),
        );
        std::fs::create_dir_all(world.at("deep/x")).unwrap();
        std::fs::create_dir_all(world.at("deep/y")).unwrap();
        std::fs::create_dir_all(world.at("y")).unwrap();
        junction(&world.at("deep").join("x"), &world.at("jn"));
        link_folder_by_hand(Path::new("..\\y"), &world.at("deep/x/rel"));

        let ran = world.run(&["apply"]);

        assert_eq!(ran.code, exit, "{destination}: {ran:?}");
        assert_eq!(
            world.is_link("y/new/o"),
            exit == 0,
            "{destination}: {ran:?}"
        );
    }
}
