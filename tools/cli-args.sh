#!/usr/bin/env bash
# argparse semantics compared against upstream, one case at a time.
#
# Issue #14: the port has to behave like Python's argparse, and the ways it can
# be wrong are not about CSV bytes at all -- an explicit `=` on a flag, a short
# option cluster that ends in an unknown letter, a long option prefix that is
# ambiguous, three positional arguments, a `-` that is not a file.  Each of
# those is a different code path, so each gets a case here rather than being
# assumed to follow from the CSV parity suite.
#
# Usage: tools/cli-args.sh [binary]      (default: target/release/xlsx2csv-rs)
#
# Both sides of every case are run, upstream (python3 upstream/xlsx2csv.py) and
# the port, and rc + stdout bytes + stderr text must match after the program
# name is normalised.  The case total is fixed, for the same reason parity.sh
# fixes it: a case that quietly stops running must not look like a pass.
set -u

BIN=${1:-target/release/xlsx2csv-rs}
UP="python3 upstream/xlsx2csv.py"
FIX=fixtures

# Two cases from #14 are deliberately absent: `--delimiter=` and `-d ''` make
# upstream raise an IndexError traceback (rc=1) rather than report an error, so
# there is no behaviour worth copying.  See KNOWN-GAPS.
EXPECTED_CASES=13

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

same=0
diff=0

normalise() {
    sed -e 's/xlsx2csv\.py/<PROG>/g' -e 's/xlsx2csv-rs/<PROG>/g' \
        -e "s|$PWD/||g" "$1"
}

# run_case <name> <args...>   (stdin is /dev/null unless the case sets STDIN)
run_case() {
    local name=$1
    shift
    local stdin=${STDIN_CASE:-/dev/null}
    set +e
    $UP "$@" <"$stdin" >"$tmp/up.out" 2>"$tmp/up.err"
    local up_rc=$?
    "$BIN" "$@" <"$stdin" >"$tmp/rs.out" 2>"$tmp/rs.err"
    local rs_rc=$?
    set -e
    normalise "$tmp/up.err" >"$tmp/up.err.n"
    normalise "$tmp/rs.err" >"$tmp/rs.err.n"
    local bad=""
    [ "$up_rc" = "$rs_rc" ] || bad="rc $up_rc vs $rs_rc"
    if ! cmp -s "$tmp/up.out" "$tmp/rs.out"; then
        bad="${bad:+$bad; }stdout $(wc -c <"$tmp/up.out") B vs $(wc -c <"$tmp/rs.out") B"
    fi
    if ! cmp -s "$tmp/up.err.n" "$tmp/rs.err.n"; then
        bad="${bad:+$bad; }stderr differs"
    fi
    if [ -z "$bad" ]; then
        echo "ok   $name"
        same=$((same + 1))
    else
        echo "DIFF $name ($bad)"
        diff -u "$tmp/up.err.n" "$tmp/rs.err.n" | head -6
        diff=$((diff + 1))
    fi
}
set -e

# A: an explicit `=` after a flag is an error, and the label is the whole
# option string chain, not just the spelling that was typed.
run_case "flag with = value (-a=x)" -a=x "$FIX/f4-sheets.xlsx"
run_case "flag with = value (-h=x)" -h=x
run_case "flag with = value (-v=1)" -v=1
# B: a short cluster is consumed letter by letter; the first unknown letter
# takes the rest of the cluster with it and is reported as one extra argument.
run_case "short cluster ending in unknown (-ax)" -ax "$FIX/f4-sheets.xlsx"
run_case "short cluster ending in unknown (-aC)" -aC "$FIX/f4-sheets.xlsx"
run_case "short cluster with known letters (-ae)" -ae "$FIX/f4-sheets.xlsx"
# C: long options accept unique prefixes and reject ambiguous ones with the
# candidates in declaration order.
run_case "unique long prefix (--skip)" --skip "$FIX/f4-sheets.xlsx"
run_case "ambiguous long prefix (--s)" --s "$FIX/f4-sheets.xlsx"
# D: `=` on a store_true option is an error even though the option takes nothing.
run_case "flag with = value (--skipemptycolumns=1)" --skipemptycolumns=1 "$FIX/f4-sheets.xlsx"
# E: the same `=` spelling on an option that does take a value is a value.
run_case "value option with = value (-E=S1)" -E=S1 "$FIX/f4-sheets.xlsx"
run_case "value option with = value (-d=,)" -d=, "$FIX/f1-basic.xlsx"
# F: more than two positional arguments leaves the extras unrecognised.
run_case "three positionals" "$FIX/f1-basic.xlsx" "$tmp/a.csv" "$tmp/b.csv"
# G: `-` is stdin, and a bad stdin is reported as STDIN, not as `-`.
printf garbage >"$tmp/garbage"
STDIN_CASE=$tmp/garbage run_case "garbage on stdin" -


total=$((same + diff))
echo "cli-args: $same same, $diff differ"
if [ "$total" -ne "$EXPECTED_CASES" ]; then
    echo "cli-args: $total cases handled, expected $EXPECTED_CASES" >&2
    exit 2
fi
[ "$diff" -eq 0 ] || exit 1
