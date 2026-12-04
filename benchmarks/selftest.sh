#!/bin/sh
# Self-test for the harness scripts: drives the argument, failure, and
# interrupt paths a campaign never reaches, over fabricated interpreter
# stand-ins, so a harness defect surfaces here instead of as a silent
# number. No real benchmark runs and no lock: every case is a fake binary.
# Run directly: sh benchmarks/selftest.sh

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d 2>/dev/null) || {
    echo "selftest: no mktemp" >&2
    exit 1
}
failures=0

# Per-case temp root: the harnesses keep their temp files under TMPDIR, so a
# leftover after an interrupt is visible as a file count.
private_tmpdir() {
    rm -rf "$tmp/tmpdir"
    mkdir -p "$tmp/tmpdir"
}
leftovers() {
    ls -A "$tmp/tmpdir" 2>/dev/null | wc -l
}

cleanup() {
    rm -f "$tmp/ds" "$tmp/ds-bad" "$tmp/ds-old" "$tmp/ds-park" "$tmp/park.pid" "$tmp/out.txt"
    rm -rf "$tmp/tmpdir"
    rmdir "$tmp" 2>/dev/null
}
trap cleanup EXIT

fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}

# A harness that wedges must not wedge the self-test.
if command -v timeout >/dev/null 2>&1; then
    watchdog() { timeout -k 10 120 "$@"; }
else
    watchdog() { "$@"; }
fi

# expects <description> <wanted status> <status>: records one verdict.
expects() {
    if [ "$2" -eq "$3" ]; then
        echo "ok   $1"
    else
        fail "$1: exit $3, wanted $2"
    fi
}

# The unremarkable stand-in: answers the fib golden, so `run.sh check` reads
# it green.
printf '#!/bin/sh\nfor arg in "$@"; do case $arg in */fib.ds) printf "result: 5702887\\n"; exit 0 ;; esac; done\nexit 0\n' >"$tmp/ds"
# The dead side: every run exits nonzero, so no sample exists.
printf '#!/bin/sh\nexit 4\n' >"$tmp/ds-bad"
# The parked side: reports its own pid, then ignores TERM the way a parked
# interpreter does, so only a KILL tears it down.
printf '#!/bin/sh\necho $$ >"%s"\ntrap "" TERM INT\nsleep 30\n' "$tmp/park.pid" >"$tmp/ds-park"
cp "$tmp/ds" "$tmp/ds-old"
# Fixed to a date no checkout can carry, so the harnesses read it as a build
# from before this tree's sources.
touch -t 200001010000 "$tmp/ds-old"
chmod +x "$tmp/ds" "$tmp/ds-bad" "$tmp/ds-old" "$tmp/ds-park"

# ---- syntax ------------------------------------------------------------------

for script in run.sh startup.sh ab.sh; do
    if sh -n "$here/$script" 2>"$tmp/out.txt"; then
        echo "ok   $script parses"
    else
        fail "$script does not parse: $(cat "$tmp/out.txt")"
    fi
done

# ---- run.sh arguments and exit codes -----------------------------------------

DS_BIN=/nonexistent/ds watchdog sh "$here/run.sh" check fib >/dev/null 2>&1
expects "run.sh refuses a missing DS_BIN" 1 $?

DS_BIN="$tmp/ds" watchdog sh "$here/run.sh" check fib >/dev/null 2>&1
expects "run.sh check passes over a green stand-in" 0 $?

DS_BIN="$tmp/ds-bad" watchdog sh "$here/run.sh" check fib >/dev/null 2>&1
expects "run.sh check fails on a dead interpreter" 1 $?

DS_BIN="$tmp/ds" watchdog sh "$here/run.sh" bench fib >"$tmp/out.txt" 2>&1
expects "run.sh bench passes over live cells" 0 $?
if grep -q '^fib *ds ' "$tmp/out.txt"; then
    echo "ok   run.sh bench times the ds cell"
else
    fail "run.sh bench printed no ds cell: $(cat "$tmp/out.txt")"
fi
if grep -q '^# ds: .* git=' "$tmp/out.txt"; then
    echo "ok   run.sh bench records the binary and the tree's commit"
else
    fail "run.sh bench printed no identity line: $(cat "$tmp/out.txt")"
fi

# A saved row stream carries the tree's commit beside the binary it timed, so
# a file read later says which build answered.
DS_BIN="$tmp/ds" watchdog sh "$here/run.sh" bench --json fib >"$tmp/out.txt" 2>&1
expects "run.sh bench --json passes over a live cell" 0 $?
if grep -q '"git":' "$tmp/out.txt"; then
    echo "ok   run.sh bench --json records the tree's commit"
else
    fail "run.sh bench --json lost the commit: $(cat "$tmp/out.txt")"
fi

# The ds binary is the subject, so a build that predates the tree's sources is
# refused before any timing: its rows would attribute another commit's code to
# this one. `check` reads correctness instead and stays green over it.
DS_BIN="$tmp/ds-old" watchdog sh "$here/run.sh" check fib >/dev/null 2>&1
expects "run.sh check is indifferent to a build's age" 0 $?

DS_BIN="$tmp/ds-old" watchdog sh "$here/run.sh" bench fib >"$tmp/out.txt" 2>&1
expects "run.sh bench refuses a stale binary" 1 $?
if grep -q 'predates' "$tmp/out.txt"; then
    echo "ok   run.sh bench names the source the binary predates"
else
    fail "run.sh bench lost the staleness report: $(cat "$tmp/out.txt")"
fi

# A failed cell is no timing: the row names it and the status carries it, so
# a campaign cannot save green off a run that died.
DS_BIN="$tmp/ds-bad" watchdog sh "$here/run.sh" bench fib >"$tmp/out.txt" 2>&1
expects "run.sh bench fails on a dead cell" 1 $?
if grep -q 'FAIL(4)' "$tmp/out.txt"; then
    echo "ok   run.sh bench names the failed cell"
else
    fail "run.sh bench lost the failure row: $(cat "$tmp/out.txt")"
fi

# ---- startup.sh arguments and exit codes -------------------------------------

# Same subject rule as run.sh: the medians belong to this tree's build alone.
DS_BIN="$tmp/ds-old" watchdog sh "$here/startup.sh" bench -n 1 floor >/dev/null 2>&1
expects "startup.sh refuses a stale binary" 1 $?

# The meta line is written before the first stage runs, so a run that dies on
# a wrong stage answer still names the build that answered.
DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench --json -n 1 floor >"$tmp/out.txt" 2>&1
expects "startup.sh fails on a wrong stage answer under --json" 1 $?
if grep -q '"git":' "$tmp/out.txt"; then
    echo "ok   startup.sh bench --json records the tree's commit"
else
    fail "startup.sh bench --json lost the commit: $(cat "$tmp/out.txt")"
fi

DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench -n 0 >/dev/null 2>&1
expects "startup.sh refuses a zero run count" 2 $?

DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench -n abc >/dev/null 2>&1
expects "startup.sh refuses a non-numeric run count" 2 $?

# The stand-in answers the fib golden, not the floor stage's version line.
DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench -n 1 floor >/dev/null 2>&1
expects "startup.sh fails on a wrong stage answer" 1 $?

# ---- ab.sh arguments and exit codes ------------------------------------------

watchdog sh "$here/ab.sh" "$tmp/ds" /nonexistent/ds 1 fib >/dev/null 2>&1
expects "ab.sh refuses a missing binary" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds" 1 fibb >/dev/null 2>&1
expects "ab.sh refuses an unmatched kernel name" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds" abc fib >/dev/null 2>&1
expects "ab.sh refuses a non-numeric round count" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds" 0 fib >/dev/null 2>&1
expects "ab.sh refuses a zero round count" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-bad" 2 fib >/dev/null 2>&1
expects "ab.sh fails a dead side" 1 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds" 2 fib >"$tmp/out.txt" 2>&1
expects "ab.sh passes a live pair" 0 $?
if grep -q '^fib ' "$tmp/out.txt"; then
    echo "ok   ab.sh prints the kernel row"
else
    fail "ab.sh printed no kernel row: $(cat "$tmp/out.txt")"
fi

# A/B sides come from two builds by design, so an older side is reported and
# never refused: the delta must say which build it measured, and a side from
# outside the tree cannot be attributed at all.
watchdog sh "$here/ab.sh" "$tmp/ds-old" "$tmp/ds" 1 fib >"$tmp/out.txt" 2>&1
expects "ab.sh passes a pair with an older side" 0 $?
if grep -q 'predates:' "$tmp/out.txt" && grep -q 'foreign' "$tmp/out.txt"; then
    echo "ok   ab.sh records each side's provenance"
else
    fail "ab.sh lost a side's provenance: $(cat "$tmp/out.txt")"
fi

# ---- interrupt cleanup -------------------------------------------------------
# A trap cannot fire while the shell waits on a foreground command, and a
# parked interpreter outlives the TERM its `timeout` wrapper forwards: the
# harness must end its own subtree and remove its temp files. The harness is
# the direct background job here, since a watchdog wrapper would take the
# signal instead.
interrupt_case() {
    script=$1
    shift
    private_tmpdir
    rm -f "$tmp/park.pid"
    TMPDIR="$tmp/tmpdir" DS_BIN="$tmp/ds-park" sh "$here/$script" "$@" >"$tmp/out.txt" 2>&1 &
    harness=$!
    i=0
    while [ "$i" -lt 100 ] && [ ! -s "$tmp/park.pid" ]; do
        sleep 0.1
        i=$((i + 1))
    done
    if [ ! -s "$tmp/park.pid" ]; then
        fail "$script interrupt: the parked child never started"
        kill -KILL "$harness" 2>/dev/null
        return
    fi
    parked=$(cat "$tmp/park.pid")
    kill -TERM "$harness"
    wait "$harness"
    expects "$script interrupt exits 143" 143 $?
    # the KILL follows the TERM grace inside the harness
    i=0
    while [ "$i" -lt 100 ] && kill -0 "$parked" 2>/dev/null; do
        sleep 0.1
        i=$((i + 1))
    done
    if kill -0 "$parked" 2>/dev/null; then
        fail "$script interrupt left the parked child $parked running"
        kill -KILL "$parked" 2>/dev/null
    else
        echo "ok   $script interrupt reaps the parked child"
    fi
    left=$(leftovers)
    if [ "$left" -ne 0 ]; then
        fail "$script interrupt left $left temp file(s): $(ls -A "$tmp/tmpdir")"
    else
        echo "ok   $script interrupt removes its temp files"
    fi
}

interrupt_case run.sh check fib
interrupt_case startup.sh bench -n 2
interrupt_case ab.sh "$tmp/ds-park" "$tmp/ds" 2 fib

if [ "$failures" -gt 0 ]; then
    echo "selftest: $failures failure(s)"
    exit 1
fi
echo "selftest: all green"
exit 0
