//! End-to-end tests for `dotfm`.
//!
//! Smoke tests (`help`, `version`) run on every platform.
//! The full init→add→apply→remove flow runs only on Unix where symlink creation
//! does not require elevation. The Windows path is exercised via the manual
//! smoke test documented in PRD.md / Step 9 of the implementation plan.

use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn help_lists_subcommands() {
    Command::cargo_bin("dotfm")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("init"))
        .stdout(predicate::str::contains("add"))
        .stdout(predicate::str::contains("remove"))
        .stdout(predicate::str::contains("apply"))
        .stdout(predicate::str::contains("status"))
        .stdout(predicate::str::contains("list"))
        .stdout(predicate::str::contains("doctor"))
        .stdout(predicate::str::contains("diff"));
}

#[test]
fn version_is_printed() {
    Command::cargo_bin("dotfm")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

/// `--dry-run` writes nothing, so `add --apply` must preview the apply from
/// the enabled list it would have saved, not from the one still on disk.
#[test]
fn dry_run_add_apply_previews_the_newly_enabled_tool() {
    let dotfiles = tempfile::TempDir::new().unwrap();
    let home = tempfile::TempDir::new().unwrap();
    std::fs::create_dir(dotfiles.path().join("foo")).unwrap();
    let dst = home
        .path()
        .join("foo")
        .display()
        .to_string()
        .replace('\\', "/");
    std::fs::write(
        dotfiles.path().join("dotfm.toml"),
        format!(
            "[tools.foo]\n[[tools.foo.links]]\nsrc = \"foo\"\ndst.windows = \"{dst}\"\ndst.linux = \"{dst}\"\n"
        ),
    )
    .unwrap();
    let config = home.path().join("config.toml");
    let dotfm = || {
        let mut c = Command::cargo_bin("dotfm").unwrap();
        c.env("DOTFM_CONFIG", &config);
        c
    };
    dotfm()
        .args(["init", "--dotfiles"])
        .arg(dotfiles.path())
        .assert()
        .success();
    let before = std::fs::read_to_string(&config).unwrap();

    dotfm()
        .args(["--icons", "plain", "--dry-run", "add", "foo", "--apply"])
        .assert()
        .stdout(predicate::str::contains("==> foo"))
        .stdout(predicate::str::contains(format!("link   {dst}")))
        .success();

    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    assert!(std::fs::symlink_metadata(home.path().join("foo")).is_err());
}

/// A dotfiles root holding one tool `foo`, and an empty home; returns both
/// and the path where the config file belongs.
fn root_and_home() -> (tempfile::TempDir, tempfile::TempDir, std::path::PathBuf) {
    let dotfiles = tempfile::TempDir::new().unwrap();
    let home = tempfile::TempDir::new().unwrap();
    std::fs::write(dotfiles.path().join("dotfm.toml"), "[tools.foo]\n").unwrap();
    let config = home.path().join("config.toml");
    (dotfiles, home, config)
}

fn dotfm_with(config: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("dotfm").unwrap();
    c.env("DOTFM_CONFIG", config);
    c
}

#[test]
fn given_no_config_when_dry_run_init_then_no_config_is_written() {
    let (dotfiles, _home, config) = root_and_home();

    dotfm_with(&config)
        .args(["--dry-run", "init", "--dotfiles"])
        .arg(dotfiles.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("would create"));

    assert!(!config.exists());
}

#[test]
fn given_enabled_tools_when_dry_run_init_force_then_the_enabled_list_is_kept() {
    let (dotfiles, _home, config) = root_and_home();
    dotfm_with(&config)
        .args(["init", "--dotfiles"])
        .arg(dotfiles.path())
        .assert()
        .success();
    dotfm_with(&config).args(["add", "foo"]).assert().success();
    let before = std::fs::read_to_string(&config).unwrap();

    dotfm_with(&config)
        .args(["--dry-run", "init", "--force", "--dotfiles"])
        .arg(dotfiles.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("would replace"));

    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
}

#[test]
fn given_a_config_when_dry_run_init_without_force_then_it_fails_as_the_real_run_would() {
    let (dotfiles, _home, config) = root_and_home();
    std::fs::write(&config, "enabled = []\n").unwrap();

    dotfm_with(&config)
        .args(["--dry-run", "init", "--dotfiles"])
        .arg(dotfiles.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("already exists"));
}

/// A tool `foo` with two links, `a` and `b`, both enabled; returns the dotfiles
/// root, the home directory and the path of the config file.
fn two_link_tool() -> (tempfile::TempDir, tempfile::TempDir, std::path::PathBuf) {
    two_link_tool_at("b")
}

/// Like `two_link_tool`, with the second link's destination at `b_dst`
/// under the home directory.
fn two_link_tool_at(b_dst: &str) -> (tempfile::TempDir, tempfile::TempDir, std::path::PathBuf) {
    let dotfiles = tempfile::TempDir::new().unwrap();
    let home = tempfile::TempDir::new().unwrap();
    let mut registry = String::from("[tools.foo]\n");
    for (name, dst) in [("a", "a"), ("b", b_dst)] {
        std::fs::write(dotfiles.path().join(name), name).unwrap();
        let dst = home
            .path()
            .join(dst)
            .display()
            .to_string()
            .replace('\\', "/");
        registry.push_str(&format!(
            "[[tools.foo.links]]\nsrc = \"{name}\"\ndst.windows = \"{dst}\"\ndst.linux = \"{dst}\"\n"
        ));
    }
    std::fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();
    let config = home.path().join("config.toml");
    for args in [vec!["init", "--dotfiles"], vec!["add", "foo"]] {
        let mut c = Command::cargo_bin("dotfm").unwrap();
        c.env("DOTFM_CONFIG", &config).args(&args);
        if args[0] == "init" {
            c.arg(dotfiles.path());
        }
        c.assert().success();
    }
    (dotfiles, home, config)
}

/// A blocked link must stop the tool before any of its links is changed:
/// a half-applied tool leaves the user to work out which links exist.
#[test]
fn apply_creates_no_link_when_a_later_destination_is_occupied() {
    let (_dotfiles, home, config) = two_link_tool();
    std::fs::write(home.path().join("b"), "mine").unwrap();

    Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "apply"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no link of this tool was changed"));

    assert!(std::fs::symlink_metadata(home.path().join("a")).is_err());
    assert_eq!(
        std::fs::read_to_string(home.path().join("b")).unwrap(),
        "mine"
    );
}

#[test]
fn apply_force_backs_up_nothing_when_a_later_backup_path_is_taken() {
    let (_dotfiles, home, config) = two_link_tool();
    for name in ["a", "b", "b.bak"] {
        std::fs::write(home.path().join(name), "mine").unwrap();
    }

    Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "apply", "--force"])
        .assert()
        .failure();

    let a = std::fs::symlink_metadata(home.path().join("a")).unwrap();
    assert!(a.is_file(), "a was replaced although b could not be");
    assert!(std::fs::symlink_metadata(home.path().join("a.bak")).is_err());
}

/// Every blocked link is named in one run, so one pass of fixes is enough.
#[test]
fn apply_names_every_blocked_link() {
    let (_dotfiles, home, config) = two_link_tool();
    for name in ["a", "b"] {
        std::fs::write(home.path().join(name), "mine").unwrap();
    }

    let out = Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "apply"])
        .assert()
        .failure()
        .get_output()
        .stderr
        .clone();
    let err = String::from_utf8_lossy(&out).replace('\\', "/");
    for name in ["a", "b"] {
        let dst = home
            .path()
            .join(name)
            .display()
            .to_string()
            .replace('\\', "/");
        assert!(err.contains(&dst), "{dst} is not named in: {err}");
    }
}

/// A parent that cannot be created blocks a link as surely as an occupied
/// destination, and must be seen before the first link is made.
#[test]
fn apply_creates_no_link_when_a_later_parent_cannot_be_created() {
    let (_dotfiles, home, config) = two_link_tool_at("f/b");
    std::fs::write(home.path().join("f"), "a file where a folder is needed").unwrap();

    Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "apply"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no link of this tool was changed"));

    assert!(std::fs::symlink_metadata(home.path().join("a")).is_err());
}

#[test]
fn dry_run_apply_reports_a_parent_that_cannot_be_created() {
    let (_dotfiles, home, config) = two_link_tool_at("f/b");
    std::fs::write(home.path().join("f"), "a file where a folder is needed").unwrap();

    Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "--dry-run", "apply"])
        .assert()
        .failure();
}

#[test]
fn apply_creates_no_link_when_a_later_source_is_missing() {
    let (dotfiles, home, config) = two_link_tool();
    std::fs::remove_file(dotfiles.path().join("b")).unwrap();

    Command::cargo_bin("dotfm")
        .unwrap()
        .env("DOTFM_CONFIG", &config)
        .args(["--icons", "plain", "apply"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("src does not exist"));

    assert!(std::fs::symlink_metadata(home.path().join("a")).is_err());
}

#[cfg(unix)]
mod unix_flow {
    use std::fs;
    use std::path::Path;

    use assert_cmd::Command;
    use predicates::prelude::*;
    use tempfile::TempDir;

    /// Set up a fake dotfiles repo in a tempdir with two tools registered.
    fn fixture() -> (TempDir, TempDir) {
        let dotfiles = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();

        let alacritty_dir = dotfiles.path().join("alacritty");
        fs::create_dir_all(&alacritty_dir).unwrap();
        fs::write(alacritty_dir.join("alacritty.toml"), "# alacritty\n").unwrap();

        let starship_src = dotfiles.path().join("starship/starship.toml");
        fs::create_dir_all(starship_src.parent().unwrap()).unwrap();
        fs::write(&starship_src, "# starship\n").unwrap();

        let registry = format!(
            r#"
[tools.alacritty]
description = "Alacritty"
[[tools.alacritty.links]]
src = "alacritty"
dst.linux   = "{home}/.config/alacritty"
dst.windows = "$APPDATA/alacritty"

[tools.starship]
description = "Starship prompt"
[[tools.starship.links]]
src = "starship/starship.toml"
dst.linux   = "{home}/.config/starship.toml"
dst.windows = "$APPDATA/starship.toml"
"#,
            home = home.path().display()
        );
        fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();

        (dotfiles, home)
    }

    fn dotfm(home: &Path, config: &Path) -> Command {
        let mut c = Command::cargo_bin("dotfm").unwrap();
        c.env("HOME", home)
            .env("USERPROFILE", home)
            .env("DOTFM_CONFIG", config)
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    #[test]
    fn init_add_apply_status_remove_flow() {
        let (dotfiles, home) = fixture();
        let config_path = home.path().join(".config/dotfm/config.toml");

        // init
        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success()
            .stdout(predicate::str::contains("created"));
        assert!(config_path.is_file());

        // list shows both tools.
        dotfm(home.path(), &config_path)
            .arg("list")
            .assert()
            .success()
            .stdout(predicate::str::contains("alacritty"))
            .stdout(predicate::str::contains("starship"));

        // add
        dotfm(home.path(), &config_path)
            .args(["add", "alacritty", "starship"])
            .assert()
            .success();

        // apply
        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .success();
        assert!(home.path().join(".config/alacritty").is_symlink());
        assert!(home.path().join(".config/starship.toml").is_symlink());

        // apply again — idempotent.
        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .success()
            .stdout(predicate::str::contains("ok"));

        // status should report ok.
        dotfm(home.path(), &config_path)
            .arg("status")
            .assert()
            .success()
            .stdout(predicate::str::contains("ok"));

        // remove one tool and its symlink should disappear.
        dotfm(home.path(), &config_path)
            .args(["remove", "starship"])
            .assert()
            .success();
        assert!(!home.path().join(".config/starship.toml").exists());
        // alacritty should still be linked.
        assert!(home.path().join(".config/alacritty").is_symlink());
    }

    #[test]
    fn dry_run_does_not_touch_filesystem() {
        let (dotfiles, home) = fixture();
        let config_path = home.path().join(".config/dotfm/config.toml");

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();

        dotfm(home.path(), &config_path)
            .args(["--dry-run", "add", "alacritty"])
            .assert()
            .success();
        // With --dry-run, config should remain empty.
        let cfg_text = fs::read_to_string(&config_path).unwrap();
        assert!(
            !cfg_text.contains("alacritty"),
            "config should not persist enable in dry-run mode: {cfg_text}"
        );
    }

    #[test]
    fn add_unknown_tool_errors() {
        let (dotfiles, home) = fixture();
        let config_path = home.path().join(".config/dotfm/config.toml");

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();

        dotfm(home.path(), &config_path)
            .args(["add", "nope"])
            .assert()
            .failure()
            .stderr(predicate::str::contains("unknown tool"));
    }

    /// post_apply hooks fire on `apply` and skip under `--dry-run`.
    #[test]
    fn post_apply_hook_runs_and_respects_dry_run() {
        let dotfiles = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let config_path = home.path().join(".config/dotfm/config.toml");

        let src = dotfiles.path().join("marker/marker.txt");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "m").unwrap();
        let marker = home.path().join("marker_touched");

        let registry = format!(
            r#"
[tools.marker]
[[tools.marker.links]]
src = "marker/marker.txt"
dst.linux   = "{home}/.config/marker.txt"
dst.windows = "$APPDATA/marker.txt"

[[tools.marker.post_apply]]
run = ["sh", "-c", "touch {marker}"]
"#,
            home = home.path().display(),
            marker = marker.display()
        );
        fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();
        dotfm(home.path(), &config_path)
            .args(["add", "marker"])
            .assert()
            .success();

        // dry-run: shows the intent but does not touch the marker file
        dotfm(home.path(), &config_path)
            .args(["--dry-run", "apply"])
            .assert()
            .success()
            .stdout(predicate::str::contains("would run"));
        assert!(!marker.exists(), "post_apply must not run under --dry-run");

        // real apply: hook runs
        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .success();
        assert!(marker.exists(), "post_apply did not create marker file");
    }

    /// A failing post_apply hook makes `apply` exit non-zero and stops that tool.
    #[test]
    fn failing_post_apply_hook_surfaces_error() {
        let dotfiles = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let config_path = home.path().join(".config/dotfm/config.toml");

        let src = dotfiles.path().join("a/file.txt");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "x").unwrap();

        let registry = format!(
            r#"
[tools.a]
[[tools.a.links]]
src = "a/file.txt"
dst.linux   = "{home}/.config/a.txt"
dst.windows = "$APPDATA/a.txt"

[[tools.a.post_apply]]
run = ["sh", "-c", "exit 3"]
"#,
            home = home.path().display()
        );
        fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();
        dotfm(home.path(), &config_path)
            .args(["add", "a"])
            .assert()
            .success();

        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .failure()
            .stderr(predicate::str::contains("hook failed"));
        // The link itself should still be created — ensure the tool did progress.
        assert!(home.path().join(".config/a.txt").is_symlink());
    }

    /// diff shows registry drift (available-but-disabled + orphan-enabled) and
    /// link drift (missing vs ok) with the expected exit codes.
    #[test]
    fn diff_reports_each_layer() {
        let (dotfiles, home) = fixture();
        let config_path = home.path().join(".config/dotfm/config.toml");

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();

        // Before add: layer 1 shows available-but-disabled entries (informational,
        // not drift), layer 2 has nothing to check. Exit 0.
        dotfm(home.path(), &config_path)
            .arg("diff")
            .assert()
            .success()
            .stdout(predicate::str::contains("available, not enabled"));

        dotfm(home.path(), &config_path)
            .args(["add", "alacritty"])
            .assert()
            .success();

        // After add but before apply: layer 2 reports a missing link → exit 1.
        dotfm(home.path(), &config_path)
            .arg("diff")
            .assert()
            .failure()
            .stdout(predicate::str::contains("alacritty"));

        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .success();

        // After apply: alacritty link is ok; starship is still "available, not
        // enabled" (informational). No drift, exit 0.
        dotfm(home.path(), &config_path)
            .arg("diff")
            .assert()
            .success()
            .stdout(predicate::str::contains("all enabled links in sync"));
    }

    /// `--content` prints a unified diff for a destination that is a plain file
    /// (not a symlink) and whose content differs from the source.
    #[test]
    fn diff_content_flag_shows_unified_diff() {
        let dotfiles = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let config_path = home.path().join(".config/dotfm/config.toml");

        let src = dotfiles.path().join("t/file.txt");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "hello\nworld\n").unwrap();

        let dst = home.path().join(".config/t.txt");
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(&dst, "hello\nthere\n").unwrap();

        let registry = format!(
            r#"
[tools.t]
[[tools.t.links]]
src = "t/file.txt"
dst.linux   = "{home}/.config/t.txt"
dst.windows = "$APPDATA/t.txt"
"#,
            home = home.path().display()
        );
        fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();
        dotfm(home.path(), &config_path)
            .args(["add", "t"])
            .assert()
            .success();

        dotfm(home.path(), &config_path)
            .args(["diff", "--content"])
            .assert()
            .failure()
            .stdout(predicate::str::contains("-world"))
            .stdout(predicate::str::contains("+there"));
    }

    /// `os = ["linux"]` filter on a hook is honored.
    #[test]
    fn post_apply_os_filter_is_respected() {
        let dotfiles = TempDir::new().unwrap();
        let home = TempDir::new().unwrap();
        let config_path = home.path().join(".config/dotfm/config.toml");

        let src = dotfiles.path().join("o/file.txt");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "x").unwrap();

        let marker_linux = home.path().join("linux_touched");
        let marker_win = home.path().join("windows_touched");

        let registry = format!(
            r#"
[tools.o]
[[tools.o.links]]
src = "o/file.txt"
dst.linux   = "{home}/.config/o.txt"
dst.windows = "$APPDATA/o.txt"

[[tools.o.post_apply]]
run = ["sh", "-c", "touch {linux_marker}"]
os = ["linux"]

[[tools.o.post_apply]]
run = ["sh", "-c", "touch {win_marker}"]
os = ["windows"]
"#,
            home = home.path().display(),
            linux_marker = marker_linux.display(),
            win_marker = marker_win.display()
        );
        fs::write(dotfiles.path().join("dotfm.toml"), registry).unwrap();

        dotfm(home.path(), &config_path)
            .args(["init", "--dotfiles"])
            .arg(dotfiles.path())
            .assert()
            .success();
        dotfm(home.path(), &config_path)
            .args(["add", "o"])
            .assert()
            .success();
        dotfm(home.path(), &config_path)
            .arg("apply")
            .assert()
            .success();

        // On unix-run tests Os::current() == Linux, so only the linux hook fires.
        assert!(marker_linux.exists());
        assert!(!marker_win.exists());
    }
}
