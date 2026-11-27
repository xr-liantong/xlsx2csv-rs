#!/bin/sh
# One-command gate for xlsx2csv-rs.
#
#   tools/gates.sh            # clean clone + fixtures + fmt + clippy + test + parity + reverse
#   tools/gates.sh --no-fix   # skip regenerating the git-ignored fixtures
#
# Two lessons are baked in here.
#
# Issue #7: a case that silently stops running still reported green. The reverse
# tests below make a case unrunnable on purpose and fail unless parity.sh turns
# red, so the gate proves it can go red.
#
# Issue #13: the worktree had generated inputs and untracked goldens, so parity
# was green for files a clean clone would never see. The clean-clone stage below
# runs the same build and parity from the committed tree only, and it refuses to
# run at all while the worktree is dirty -- an uncommitted fix has not been
# gated. Push only after this script ends with `gates: all green`.
set -u
cd "$(dirname "$0")/.." || exit 2

BIN=target/release/xlsx2csv-rs
rc=0

say() { printf '\n== %s\n' "$1"; }

if [ "${1:-}" != "--no-fix" ]; then
    say "fixtures"
    python3 fixtures/gen_fixtures.py >/dev/null || { echo "gates: fixture generation failed" >&2; exit 2; }
fi

say "build"
cargo build --release --quiet || exit 2

say "fmt"
cargo fmt --check || rc=1

say "clippy"
cargo clippy --release --all-targets --quiet -- -D warnings || rc=1

say "tests"
cargo test --release --quiet || rc=1

say "parity"
sh tools/parity.sh "$BIN" || rc=1

say "cli args"
bash tools/cli-args.sh "$BIN" || rc=1

# Three counters guard the suites and they must stay consistent: parity.sh fixes
# the shell gate at 36 cases, tests/parity.rs fixes the library-level subset at
# 27. Adding a case means bumping both (or neither), and the tests may never
# claim more cases than the shell gate runs.
shell_total=$(sed -n 's/^EXPECTED_CASES=\([0-9][0-9]*\)$/\1/p' tools/parity.sh)
test_total=$(sed -n 's/^const EXPECTED_CASES: usize = \([0-9][0-9]*\);$/\1/p' tests/parity.rs)
say "counters"
echo "parity.sh EXPECTED_CASES=$shell_total  tests/parity.rs EXPECTED_CASES=$test_total"
args_total=$(sed -n 's/^EXPECTED_CASES=\([0-9][0-9]*\)$/\1/p' tools/cli-args.sh)
echo "cli-args.sh EXPECTED_CASES=$args_total"
if [ -z "$shell_total" ] || [ -z "$test_total" ] || [ "$test_total" -gt "$shell_total" ]; then
    echo "gates: counter mismatch -- tests claim $test_total cases, shell gate runs $shell_total" >&2
    rc=1
fi
if [ -z "$args_total" ]; then
    echo "gates: counter mismatch -- cli-args.sh has no EXPECTED_CASES" >&2
    rc=1
fi

# --- clean-clone gate: the committed tree must pass on its own --------------
#
# The clone sees only what git tracks: no generated `.xlsx`, no untracked
# golden, no build cache. That is what a stranger gets from `git clone`, and it
# is the configuration in which #13 failed while the worktree was green.

say "clean clone"
if [ -n "$(git status --porcelain)" ]; then
    echo "FAIL clean clone -- working tree is dirty; commit first, the clone only sees commits"
    rc=1
else
    clone_root=$(mktemp -d) || exit 2
    clone=$clone_root/repo
    if git clone --quiet --no-hardlinks "$PWD" "$clone"; then
        (
            cd "$clone" || exit 2
            unset CARGO_TARGET_DIR
            python3 fixtures/gen_fixtures.py >/dev/null || exit 2
            cargo build --release --quiet || exit 2
            sh tools/parity.sh target/release/xlsx2csv-rs
        ) >"$clone_root/out" 2>&1
        clone_rc=$?
        if [ "$clone_rc" -eq 0 ]; then
            echo "PASS clean clone ($(tail -n 1 "$clone_root/out"))"
        else
            echo "FAIL clean clone (rc=$clone_rc)"
            tail -n 20 "$clone_root/out"
            rc=1
        fi
    else
        echo "FAIL clean clone -- git clone failed"
        rc=1
    fi
    rm -rf "$clone_root"
fi

# --- reverse tests: the gate must go red when a case stops running ----------

tmp=$(mktemp -d) || exit 2
# Generated scripts live outside $tmp: restore() moves everything in $tmp back
# into fixtures/, so a script written there would end up committed.
scripts=$(mktemp -d) || exit 2
restore() {
    for f in "$tmp"/*; do
        [ -e "$f" ] && mv "$f" "fixtures/$(basename "$f")"
    done
    rm -rf "$tmp" "$scripts"
}
trap 'restore; exit 1' INT TERM
trap restore EXIT

expect_red() {
    label=$1
    shift
    if "$@" >"$tmp/out" 2>&1; then
        echo "FAIL reverse test: $label -- parity stayed green"
        rc=1
    else
        echo "PASS reverse test: $label (rc=$?)"
    fi
}

say "reverse tests"

# 1. The case that was swallowed before: f6-big.xlsx gone means f6-big never
#    runs, while `f6-big` is still on the allow-list by name.
mv fixtures/f6-big.xlsx "$tmp/f6-big.xlsx"
expect_red "f6-big.xlsx missing (allow-list must not match on a name alone)" \
    sh tools/parity.sh "$BIN"
mv "$tmp/f6-big.xlsx" fixtures/f6-big.xlsx

# 2. No environment variable may widen the allow-list: with f8-merged.xlsx
#    gone and ALLOW_SKIP naming it, parity must still fail.
mv fixtures/f8-merged.xlsx "$tmp/f8-merged.xlsx"
expect_red "ALLOW_SKIP cannot widen the allow-list" \
    env ALLOW_SKIP="f6-big f8-merged" sh tools/parity.sh "$BIN"

# 3. A plain missing fixture is a setup error, not a skip.
expect_red "f8-merged.xlsx missing" sh tools/parity.sh "$BIN"
mv "$tmp/f8-merged.xlsx" fixtures/f8-merged.xlsx

# 4. A case that is quietly dropped (commented out) must fall foul of the
#    hard-coded EXPECTED_CASES total in parity.sh.
sed 's/^check f1-basic f1-basic.golden.csv$/# &/' tools/parity.sh >"$scripts/parity-dropped.sh"
expect_red "one case commented out (total must be fixed at 36)" \
    sh "$scripts/parity-dropped.sh" "$BIN"

# 5. The argparse suite has the same failure mode as parity: a case that stops
#    running (or a total that gets lowered to match) must go red.
sed '0,/^run_case /s//# &/' tools/cli-args.sh >"$scripts/cli-args-dropped.sh"
expect_red "one argparse case commented out (total must be fixed at 13)" \
    bash "$scripts/cli-args-dropped.sh" "$BIN"

sed 's/^EXPECTED_CASES=13$/EXPECTED_CASES=12/' tools/cli-args.sh >"$scripts/cli-args-total.sh"
expect_red "argparse total lowered to 12" bash "$scripts/cli-args-total.sh" "$BIN"

say "gates: $([ "$rc" -eq 0 ] && echo 'all green' || echo 'FAILED')"
exit "$rc"
