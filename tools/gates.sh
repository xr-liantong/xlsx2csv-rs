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

# Follow CARGO_TARGET_DIR: cargo writes there, so a hard-coded target/ makes the
# gate run a binary that does not exist (or an old one) and the reverse tests go
# green for the wrong reason (#10 in sqlformat, same bug here).
BIN=${CARGO_TARGET_DIR:-target}/release/xlsx2csv-rs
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
parity_green=0
if sh tools/parity.sh "$BIN"; then parity_green=1; else rc=1; fi

say "cli args"
cliargs_green=0
if bash tools/cli-args.sh "$BIN"; then cliargs_green=1; else rc=1; fi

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
            # The whole suite, not just parity: a test that is red on the
            # documented setup path (`gen_fixtures.py` plus `cargo test`) must be
            # red here too, in a tree with no leftover state (Prober, 11-28).
            cargo test --release --quiet || exit 2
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
trap 'restore; git checkout -- tests/parity.rs 2>/dev/null; exit 1' INT TERM
trap restore EXIT

expect_red_specific() {
    label=$1
    keyword=$2
    shift 2
    if "$@" >"$tmp/out" 2>&1; then
        echo "FAIL reverse test: $label -- the gate stayed green"
        rc=1
        return
    fi
    if ! grep -q -- "$keyword" "$tmp/out"; then
        echo "FAIL reverse test: $label -- red for the wrong reason (no '$keyword')"
        rc=1
        return
    fi
    echo "PASS reverse test: $label"
}

say "reverse tests"

# The reverse tests prove the gate goes red for the right reason, so they only
# mean something while it is green: with no binary at all every case fails and a
# keyword can appear by accident. sqlformat learned this the same way.
if [ "$parity_green" -ne 1 ] || [ "$cliargs_green" -ne 1 ]; then
    echo "FAIL reverse tests -- parity/cli-args are not green, so they would prove nothing"
    rc=1
    say "gates: FAILED"
    exit "$rc"
fi

# 1. The case that was swallowed before: f6-big.xlsx gone means f6-big never
#    runs, while `f6-big` is still on the allow-list by name.
mv fixtures/f6-big.xlsx "$tmp/f6-big.xlsx"
expect_red_specific "f6-big.xlsx missing (allow-list must not match on a name alone)" \
    "fixture missing: fixtures/f6-big.xlsx" sh tools/parity.sh "$BIN"
mv "$tmp/f6-big.xlsx" fixtures/f6-big.xlsx

# 2. No environment variable may widen the allow-list: with f8-merged.xlsx
#    gone and ALLOW_SKIP naming it, parity must still fail.
mv fixtures/f8-merged.xlsx "$tmp/f8-merged.xlsx"
expect_red_specific "ALLOW_SKIP cannot widen the allow-list" \
    "2 unexpected skip(s)" env ALLOW_SKIP="f6-big f8-merged" sh tools/parity.sh "$BIN"

# 3. A plain missing fixture is a setup error, not a skip.
expect_red_specific "f8-merged.xlsx missing" \
    "fixture missing: fixtures/f8-merged.xlsx" sh tools/parity.sh "$BIN"
mv "$tmp/f8-merged.xlsx" fixtures/f8-merged.xlsx

# 4. A case that is quietly dropped (commented out) must fall foul of the
#    hard-coded EXPECTED_CASES total in parity.sh.
sed 's/^check f1-basic f1-basic.golden.csv$/# &/' tools/parity.sh >"$scripts/parity-dropped.sh"
expect_red_specific "one case commented out (total must be fixed at 36)" \
    "35 cases handled, expected 36" sh "$scripts/parity-dropped.sh" "$BIN"

# 5. The argparse suite has the same failure mode as parity: a case that stops
#    running (or a total that gets lowered to match) must go red.
sed '0,/^run_case /s//# &/' tools/cli-args.sh >"$scripts/cli-args-dropped.sh"
expect_red_specific "one argparse case commented out (total must be fixed at 40)" \
    "39 cases handled, expected 40" bash "$scripts/cli-args-dropped.sh" "$BIN"

sed "s/^EXPECTED_CASES=40$/EXPECTED_CASES=39/" tools/cli-args.sh >"$scripts/cli-args-total.sh"
expect_red_specific "argparse total lowered to 39" \
    "40 cases handled, expected 39" bash "$scripts/cli-args-total.sh" "$BIN"

# 6. The Rust tests follow the same rule as parity.sh: a missing fixture fails
#    with the reason named, and no environment variable widens the skip set
#    (issues #6, #16).
mv fixtures/f1-basic.xlsx "$tmp/f1-basic.xlsx"
expect_red_specific "cargo test: a missing fixture fails, no env var widens it" \
    "fixtures/f1-basic.xlsx is missing" env XLSX2CSV_SKIP_MISSING_FIXTURES=1 \
    cargo test --release --quiet --test parity
mv "$tmp/f1-basic.xlsx" fixtures/f1-basic.xlsx

# 7. A skip allowance is a constant, and a constant can be widened: 1 -> 2
#    used to keep the suite green because the assertion was a bound. It is an
#    equality now, and this test is what keeps it one (Chief, 11-28).
sed 's/^const ALLOWED_SKIPS: usize = 0;$/const ALLOWED_SKIPS: usize = 1;/' \
    tests/parity.rs >"$scripts/parity-allowed.rs"
cp "$scripts/parity-allowed.rs" tests/parity.rs
expect_red_specific "ALLOWED_SKIPS widened (0 -> 1)" "skipped 0 case(s)" \
    cargo test --release --quiet --test parity
git checkout -- tests/parity.rs

# 8. `f6-big` no longer has a golden file to compare against; it pins length +
#    digest, so the pinned digest has to bite when it is wrong.
sed 's/^const F6_BIG_FNV64: u64 = 0xab3c_edac_fa68_588f;$/const F6_BIG_FNV64: u64 = 0;/' \
    tests/parity.rs >"$scripts/parity-digest.rs"
cp "$scripts/parity-digest.rs" tests/parity.rs
expect_red_specific "f6-big pinned digest is wrong" "f6-big: bytes differ" \
    cargo test --release --quiet --test parity
git checkout -- tests/parity.rs

say "gates: $([ "$rc" -eq 0 ] && echo 'all green' || echo 'FAILED')"
exit "$rc"
