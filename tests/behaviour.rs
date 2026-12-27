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
        let output = Command::cargo_bin("dotfm")
            .unwrap()
            .current_dir(cwd)
            .env("DOTFM_CONFIG", self.config())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("XDG_CONFIG_HOME", self.home.path().join(".config"))
            .env_remove("NERD_FONT")
            .env_remove("RUST_LOG")
            .args(args)
            .output()
            .unwrap();
        Ran {
            code: output.status.code().unwrap(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn root_arg(&self) -> String {
        self.root.path().display().to_string()
    }
}

/// How many output lines begin with `mark`, the word a line opens with
/// (`ok`, `link`, `rm`, `missing`). Paths in the output are not searched: a
/// temporary folder's name may hold any short word.
fn marked(out: &str, mark: &str) -> usize {
    out.lines()
        .filter(|l| l.split_whitespace().next() == Some(mark))
        .count()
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
    let folder = world.root.path().file_name().unwrap().to_str().unwrap();
    assert!(config.contains(folder), "{config}");
    assert!(config.contains("enabled = []"), "{config}");
}

#[test]
fn given_no_config_outside_a_dotfiles_folder_when_init_then_today_the_error_says_to_run_init() {
    let world = World::no_config();

    let ran = world.run(&["init"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("run `dotfm init` first"), "{ran:?}");
    assert!(!world.config().exists());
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

    let ran = world.run(&["init", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("--force"), "{ran:?}");
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_an_applied_tool_when_init_force_then_today_the_list_is_emptied_and_nothing_is_said() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["init", "--force", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!world.config_text().contains("\"foo\""));
    assert!(world.is_link("a"));
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(lines.len(), 3, "{ran:?}");
    assert!(lines[0].starts_with("created "), "{ran:?}");
    assert!(lines[1].starts_with("  dotfiles_root = "), "{ran:?}");
    assert!(lines[2].starts_with("run `dotfm add"), "{ran:?}");
    assert_eq!(ran.err, "");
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

#[test]
fn given_a_tool_not_for_this_os_when_add_then_today_it_is_enabled_without_a_note() {
    let world = World::enabled(&[]);

    let ran = world.run(&["add", "elsewhere"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(world.config_text().contains("\"elsewhere\""));
    assert_eq!(
        ran.out.lines().collect::<Vec<_>>(),
        ["enabled elsewhere", "run `dotfm apply` to create symlinks."]
    );
}

#[test]
fn given_enabled_is_a_string_when_add_then_today_the_program_panics() {
    let world = World::enabled(&[]);
    world.write_config(&format!(
        "dotfiles_root = '{}'\nenabled = \"foo\"\n",
        world.root_arg()
    ));

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 101, "{ran:?}");
    assert!(ran.err.contains("enabled is array"), "{ran:?}");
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

/// A second name for the same file sees the new text only when the file was
/// written in place; a write to a temporary file moved over the config would
/// leave the second name with the old text.
#[test]
fn given_a_config_when_add_then_today_the_file_is_rewritten_in_place() {
    let world = World::enabled(&[]);
    let second_name = world.at("config.second-name");
    std::fs::hard_link(world.config(), &second_name).unwrap();

    let ran = world.run(&["add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        std::fs::read_to_string(second_name)
            .unwrap()
            .contains("\"foo\"")
    );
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

    let ran = world.run(&["apply", "bar"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("`bar` is not enabled"), "{ran:?}");
    assert!(!world.is_link("a") && !world.is_link("locked/c"));
}

#[test]
fn given_an_unknown_name_when_apply_names_it_then_today_the_error_says_not_enabled() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["apply", "nosuch"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("tool `nosuch` is not enabled"), "{ran:?}");
    assert!(!world.is_link("a"));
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
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "a from dotfiles"
    );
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
fn given_applied_links_when_dry_run_remove_then_today_it_says_disabled_as_if_done() {
    let world = World::applied(&["foo"]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "rm"), 2, "{ran:?}");
    assert!(ran.out.contains("disabled foo"), "{ran:?}");
    assert!(world.is_link("a") && world.is_link("sub/b"));
    assert_eq!(world.config_text(), before);
}

#[test]
fn given_an_enabled_tool_never_linked_when_remove_then_it_is_disabled_and_each_link_named_absent() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert_eq!(ran.out.matches("does not exist").count(), 2, "{ran:?}");
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_a_destination_replaced_by_the_users_file_when_remove_then_the_file_is_kept_and_named() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.at("a")).unwrap();
    std::fs::write(world.at("a"), "mine").unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("is not a symlink"), "{ran:?}");
    assert_eq!(std::fs::read_to_string(world.at("a")).unwrap(), "mine");
    assert!(!world.is_link("sub/b"));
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

#[test]
fn given_a_source_that_is_gone_when_remove_then_today_the_link_stays_with_a_false_reason() {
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

    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.out.contains("points outside dotfiles_root"), "{ran:?}");
    assert!(world.is_link("a"));
    assert!(!world.config_text().contains("\"foo\""));
}

#[cfg(target_os = "linux")]
#[test]
fn given_a_source_that_is_gone_and_a_plain_root_path_when_remove_on_linux_then_the_link_is_deleted()
{
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(std::fs::symlink_metadata(world.at("a")).is_err());
    assert!(!world.config_text().contains("\"foo\""));
}

#[test]
fn given_an_enabled_tool_gone_from_the_registry_when_remove_then_today_its_links_stay_unmentioned()
{
    let world = World::applied(&["bar"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(&registry, "[tools.foo]\n").unwrap();

    let ran = world.run(&["remove", "bar"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out.trim(), "not in registry anymore: bar");
    assert_eq!(ran.err, "");
    assert!(world.is_link("locked/c"));
    assert!(!world.config_text().contains("\"bar\""));
}

#[test]
fn given_no_registry_when_remove_then_error_and_the_config_is_kept() {
    let world = World::applied(&["foo"]);
    let before = world.config_text();
    std::fs::remove_file(world.root.path().join("dotfm.toml")).unwrap();

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("does not contain dotfm.toml"), "{ran:?}");
    assert_eq!(world.config_text(), before);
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
}

/// A folder that refuses deletions makes the second tool's link fail.
#[cfg(unix)]
#[test]
fn given_the_second_tool_fails_when_remove_two_then_today_the_first_stays_enabled_without_links() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::applied(&["bar", "foo"]);
    let locked = world.at("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    let ran = world.run(&["remove", "foo", "bar"]);

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(!world.is_link("a") && !world.is_link("sub/b"));
    assert!(world.config_text().contains("\"foo\""));
}

#[test]
fn given_enabled_is_a_string_when_remove_then_today_it_says_not_enabled() {
    let world = World::enabled(&[]);
    world.write_config(&format!(
        "dotfiles_root = '{}'\nenabled = \"foo\"\n",
        world.root_arg()
    ));

    let ran = world.run(&["remove", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.out.trim(), "not enabled: foo");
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

#[test]
fn given_a_source_that_is_gone_when_status_or_diff_then_today_the_link_is_called_ok() {
    let world = World::applied(&["foo"]);
    std::fs::remove_file(world.root.path().join("foo/a")).unwrap();

    let status = world.run(&["status"]);
    let diff = world.run(&["diff"]);

    assert_eq!(status.code, 0, "{status:?}");
    assert_eq!(marked(&status.out, "ok"), 2, "{status:?}");
    assert_eq!(diff.code, 0, "{diff:?}");
    assert!(diff.out.contains("all enabled links in sync"), "{diff:?}");
}

#[test]
fn given_an_enabled_tool_not_for_this_os_when_status_then_today_its_link_is_missing_and_exit_is_1()
{
    let world = World::enabled(&["elsewhere"]);

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(marked(&ran.out, "missing"), 1, "{ran:?}");
}

#[test]
fn given_enabled_is_a_string_when_status_then_today_it_says_no_tools_are_enabled() {
    let world = World::enabled(&[]);
    world.write_config(&format!(
        "dotfiles_root = '{}'\nenabled = \"foo\"\n",
        world.root_arg()
    ));

    let ran = world.run(&["status"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("no tools enabled"), "{ran:?}");
}

#[test]
fn given_a_config_without_dotfiles_root_when_status_then_today_the_error_says_to_run_init() {
    let world = World::no_config();
    world.write_config("enabled = []\n");

    let status = world.run(&["status"]);
    let init = world.run_in(world.root.path(), &["init"]);

    assert_eq!(status.code, 1, "{status:?}");
    assert!(
        status.err.contains("or run `dotfm init` first"),
        "{status:?}"
    );
    assert_eq!(init.code, 1, "{init:?}");
    assert!(init.err.contains("already exists"), "{init:?}");
}

#[test]
fn given_a_config_when_list_then_each_tool_has_its_mark_description_and_os_note() {
    let world = World::enabled(&["foo"]);

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let line = |tool: &str| {
        ran.out
            .lines()
            .find(|l| l.contains(tool))
            .unwrap()
            .to_string()
    };
    assert!(
        line("foo").starts_with("* foo") && line("foo").contains("first"),
        "{ran:?}"
    );
    assert!(
        line("bar").starts_with("  bar") && line("bar").contains("second"),
        "{ran:?}"
    );
    assert!(line("elsewhere").contains("(not on this OS)"), "{ran:?}");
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
fn given_a_config_that_does_not_parse_when_list_then_today_it_says_no_config_was_found() {
    let world = World::no_config();
    world.write_config("enabled = [\n");

    let ran = world.run(&["list"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.err.contains("no config found"), "{ran:?}");
}

#[test]
fn given_applied_links_when_diff_names_an_unknown_tool_then_today_nothing_is_said_about_it() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["diff", "nosuch"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("nosuch") && ran.err.is_empty(), "{ran:?}");
}

#[test]
fn given_a_tool_that_is_not_enabled_when_diff_names_it_then_the_links_it_would_need_are_shown() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["diff", "bar"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    let missing = ran.out.lines().find(|l| l.contains("missing")).unwrap();
    assert!(missing.contains("/locked/c"), "{ran:?}");
}

#[test]
fn given_applied_links_when_doctor_then_the_environment_and_the_root_are_reported() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["doctor"]);

    assert!(ran.out.contains("generic checks"), "{ran:?}");
    for label in ["HOME/USERPROFILE", "XDG_CONFIG_HOME", "dotfiles_root"] {
        let line = ran.out.lines().find(|l| l.contains(label)).unwrap();
        assert!(line.trim_start().starts_with("ok"), "{ran:?}");
    }
    assert_eq!(
        ran.out.contains("Windows Developer Mode"),
        cfg!(windows),
        "{ran:?}"
    );
}

#[test]
fn given_a_tool_without_doctor_script_when_doctor_names_it_then_today_nothing_is_said_about_it() {
    let world = World::applied(&["foo"]);

    let named = world.run(&["doctor", "foo"]);
    let plain = world.run(&["doctor"]);

    assert_eq!(named.out, plain.out);
    assert_eq!(named.err, plain.err);
    assert_eq!(named.code, plain.code);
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
    let world = World::enabled(&[]);

    let ran = world.run(&["doctor", "--no-generic", "checked"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("checked doctor passed"), "{ran:?}");
    assert!(!ran.out.contains("generic checks"), "{ran:?}");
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

#[test]
fn given_any_command_when_verbose_then_today_nothing_more_is_printed() {
    let world = World::applied(&["foo"]);

    let verbose = world.run(&["--verbose", "status"]);
    let plain = world.run(&["status"]);

    assert_eq!(verbose.out, plain.out);
    assert_eq!(verbose.err, plain.err);
    assert_eq!(verbose.code, plain.code);
}

// ---- rows that older tests hold on Unix only, held here on every system ----

#[test]
fn given_no_config_when_init_dotfiles_then_the_config_names_that_root() {
    let world = World::no_config();

    let ran = world.run(&["init", "--dotfiles", &world.root_arg()]);

    assert_eq!(ran.code, 0, "{ran:?}");
    let folder = world.root.path().file_name().unwrap().to_str().unwrap();
    assert!(
        world.config_text().contains(folder),
        "{}",
        world.config_text()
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
fn given_a_fresh_config_when_dry_run_add_then_today_it_says_enabled_as_if_done() {
    let world = World::enabled(&[]);
    let before = world.config_text();

    let ran = world.run(&["--dry-run", "add", "foo"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("enabled foo"), "{ran:?}");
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
    assert_eq!(marked(&ran.out, "link"), 2, "{ran:?}");
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "a from dotfiles"
    );
    assert!(world.is_link("a") && world.is_link("sub/b"));
}

#[test]
fn given_applied_links_when_apply_again_then_each_is_reported_correct_and_nothing_changes() {
    let world = World::applied(&["foo"]);

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(marked(&ran.out, "ok"), 2, "{ran:?}");
    assert_eq!(
        marked(&ran.out, "link") + marked(&ran.out, "upd"),
        0,
        "{ran:?}"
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
    assert_eq!(
        std::fs::read_to_string(world.at("a")).unwrap(),
        "c from dotfiles"
    );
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
    let real = world.run(&["apply"]);

    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(preview.out.contains("would run:"), "{preview:?}");
    assert!(
        !preview
            .out
            .contains(concat!("dotfm ", env!("CARGO_PKG_VERSION"))),
        "{preview:?}"
    );
    assert_eq!(real.code, 0, "{real:?}");
    assert!(
        real.out
            .contains(concat!("dotfm ", env!("CARGO_PKG_VERSION"))),
        "{real:?}"
    );
}

#[test]
fn given_a_hook_that_fails_when_apply_then_the_hook_is_named_exit_is_1_and_the_links_stay() {
    let world = World::enabled(&["foo"]);
    let registry = world.root.path().join("dotfm.toml");
    std::fs::write(&registry, registry_with_hook("frobnicate", "")).unwrap();

    let ran = world.run(&["apply"]);

    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.err.contains("hook failed:") && ran.err.contains("frobnicate"),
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

    let ran = world.run(&["diff"]);

    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("registry drift") && ran.out.contains("link drift"),
        "{ran:?}"
    );
    assert!(ran.out.contains("all enabled links in sync"), "{ran:?}");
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
