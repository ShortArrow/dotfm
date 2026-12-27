#!/usr/bin/env bash
# Runs a dotfm binary through the situations of docs/BEHAVIOUR.md in throwaway
# homes and prints each command with its output and exit code.
#
# usage: tools/observe-behaviour.sh <path-to-dotfm-binary>
#
# Nothing outside a fresh temporary directory is touched: every run sets
# DOTFM_CONFIG and uses destinations under that directory.
set -u
BIN="${1:?usage: observe-behaviour.sh <path-to-dotfm-binary>}"
BASE="$(mktemp -d)"
trap 'rm -rf "$BASE"' EXIT

# Path in the form the binary reads on this OS (forward slashes on Windows).
W() { if command -v cygpath >/dev/null; then cygpath -m "$1"; else printf '%s' "$1"; fi; }

# fresh <name>: a new dotfiles root D and home H, with DOTFM_CONFIG inside H.
fresh() {
  D="$BASE/$1/dot"; H="$BASE/$1/home"; mkdir -p "$D" "$H"
  export DOTFM_CONFIG="$(W "$H")/config.toml"
  echo a>"$D/a"; echo b>"$D/b"
  cat >"$D/dotfm.toml" <<EOF
[tools.foo]
description = "two links"
[[tools.foo.links]]
src = "a"
dst.windows = "$(W "$H")/a"
dst.linux = "$(W "$H")/a"
[[tools.foo.links]]
src = "b"
dst.windows = "$(W "$H")/b"
dst.linux = "$(W "$H")/b"

[tools.lin]
platforms = ["nosuchos"]
[[tools.lin.links]]
src = "a"
dst.linux = "$(W "$H")/lin"
dst.windows = "$(W "$H")/lin"

[tools.bar]
[[tools.bar.links]]
src = "a"
dst.windows = "$(W "$H")/bar"
dst.linux = "$(W "$H")/bar"
EOF
}
run() {
  echo "\$ dotfm $*"
  "$BIN" --icons plain "$@" 2>&1 | sed 's/^/    /'
  echo "    [exit ${PIPESTATUS[0]}]"
}
show() { echo "    config: $(tr '\n' '|' < "$H/config.toml" 2>/dev/null || echo '(none)')"; }
links() { ls -la "$H" | grep -- '->' | sed 's/^/    /'; }
initd() { "$BIN" init --dotfiles "$(W "$D")" >/dev/null; }
quiet() { "$BIN" "$@" >/dev/null 2>&1; }

echo "## E1 dry-run init, no config"
fresh e1; run --dry-run init --dotfiles "$(W "$D")"; show

echo "## E2 dry-run init --force over an enabled list"
fresh e2; initd; quiet add foo; show
run --dry-run init --force --dotfiles "$(W "$D")"; show

echo "## E3 enabled is a string, not a list"
fresh e3; printf 'dotfiles_root = "%s"\nenabled = "foo"\n' "$(W "$D")" > "$H/config.toml"
run status; run add foo; run remove foo; show

echo "## E4 comments and unknown keys in the config"
fresh e4
printf '# top\ndotfiles_root = "%s"\nenabled = [\n  "foo", # my main tool\n  # bar is off for now\n]\nextra = 1\n' "$(W "$D")" > "$H/config.toml"
run add bar; show; run remove bar; show

echo "## E5 config with a syntax error"
fresh e5; printf 'dotfiles_root = \n' > "$H/config.toml"
(cd "$H" && run list); run status; run apply; run add foo; run init --dotfiles "$(W "$D")"

echo "## E6 init without --dotfiles"
fresh e6; (cd "$H" && run init); (cd "$D" && run init); show; (cd "$D" && run init)

echo "## E7 names that are unknown or not enabled"
fresh e7; initd; quiet add foo; quiet apply
run diff nosuch; run diff bar; run doctor --no-generic foo; run doctor --no-generic nosuch
run apply nosuch; run apply bar

echo "## E8 remove"
fresh e8; initd; quiet add foo bar; quiet apply
run --dry-run remove foo; links; show
rm "$H/a"; echo mine>"$H/a"
run remove foo; ls "$H" | sed 's/^/    /'; echo "    a holds: $(cat "$H/a")"; show
run remove foo; run remove nosuch

echo "## E9 add"
fresh e9; initd
run add lin; run apply; run status
run add foo foo; run add foo; run add nosuch bar; show; run add

echo "## E10 init --force after apply"
fresh e10; initd; quiet add foo; quiet apply
run init --force --dotfiles "$(W "$D")"; run status; links

echo "## E11 apply repeated, and with nothing enabled"
fresh e11; initd; run apply; quiet add foo
run apply; run apply; run --dry-run apply --relink; run status; run diff

echo "## E12 registry damaged, then missing"
fresh e12; initd; quiet add foo; echo '[tools.foo' > "$D/dotfm.toml"
run apply; run status; run list
rm "$D/dotfm.toml"; run apply; run remove foo

echo "## E13 source deleted after apply"
fresh e13; initd; quiet add foo; quiet apply; rm "$D/a"
run status; run diff; run apply; run remove foo; links; show

echo "## E14 tool dropped from the registry while enabled"
fresh e14; initd; quiet add bar; quiet apply
sed -i '/tools.bar/,$d' "$D/dotfm.toml"
run status; run apply; run diff; run remove bar; links; show

echo "## E15 config lacking a key"
fresh e15; printf 'enabled = ["foo"]\n' > "$H/config.toml"
run status; run --dotfiles "$(W "$D")" status
printf 'dotfiles_root = "%s"\n' "$(W "$D")" > "$H/config.toml"
run status; run add foo; show

echo "## E16 no config at all"
fresh e16
for c in status apply list diff doctor "add foo" "remove foo"; do (cd "$H" && run $c); done
(cd "$D" && run list)

echo "## E17 a file and a directory at the destinations"
fresh e17; initd; quiet add foo; quiet apply
rm "$H/a"; echo mine>"$H/a"
rm "$H/b"; mkdir "$H/b"; echo keep>"$H/b/keep"
run status; run apply; run apply --force
ls "$H" "$H/b.bak" | sed 's/^/    /'
run remove foo; ls "$H" | sed 's/^/    /'

echo "## E18 dotfiles_root points to a folder that is gone"
fresh e18; initd; quiet add foo; mv "$D" "$D.moved"
run status; run apply; run doctor --no-generic; run list

echo "## E19 wrong input on the command line"
fresh e19; initd
run; run nosuchcmd; run apply --nosuch; run doctor --all foo
