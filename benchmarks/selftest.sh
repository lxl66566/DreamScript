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
    rm -f "$tmp/ds" "$tmp/ds-bad" "$tmp/ds-stale" "$tmp/ds-other" "$tmp/ds-park" "$tmp/park.pid" "$tmp/out.txt" "$tmp/sweep-mirror.txt" "$tmp/ds-sweep-test.lock"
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

# One stand-in binary: `--version` prints the baked identity as
# `build=<digest>`, `build-id <root>` the identity it claims the tree folds now,
# and the run behavior is fib (the golden), dead (every run exits nonzero) or
# parked (the tail appended below). A self-test cannot fold the real tree, so
# each stand-in fabricates both digests; only their agreement is under test.
standin() {
    out=$1
    baked=$2
    fresh=$3
    run=$4
    {
        printf '#!/bin/sh\n'
        printf 'for arg in "$@"; do\n'
        printf '    case $arg in\n'
        printf '    --version) printf "ds 0.0.0 build=%s\\n" "%s"; exit 0 ;;\n' "$baked" "$baked"
        printf '    build-id) printf "%%s\\n" "%s"; exit 0 ;;\n' "$fresh"
        [ "$run" = fib ] && printf '    */fib.ds) printf "result: 5702887\\n"; exit 0 ;;\n'
        printf '    esac\ndone\n'
    } >"$out"
    [ "$run" = dead ] && printf 'exit 4\n' >>"$out"
}
# The unremarkable stand-in: carries this tree's identity from both probes.
standin "$tmp/ds" this-tree this-tree fib
# The dead side: every run exits nonzero, so no sample exists.
standin "$tmp/ds-bad" dead-tree dead-tree dead
# The stale side: carries an identity the tree no longer folds, so a bench that
# refuses it is exercising the identity comparison, not a file time.
standin "$tmp/ds-stale" old-tree this-tree fib
# A second build: a real A/B pair carries two identities.
standin "$tmp/ds-other" other-tree other-tree fib
# The parked side: reports its own pid, then ignores TERM the way a parked
# interpreter does, so only a KILL tears it down.
standin "$tmp/ds-park" park-tree park-tree parked
printf 'echo $$ >"%s"\ntrap "" TERM INT\nsleep 30\n' "$tmp/park.pid" >>"$tmp/ds-park"
chmod +x "$tmp/ds" "$tmp/ds-bad" "$tmp/ds-stale" "$tmp/ds-other" "$tmp/ds-park"

# ---- syntax ------------------------------------------------------------------

for script in run.sh startup.sh ab.sh sweep.sh; do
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

# The ds binary is the subject, so a build whose baked identity is not the one
# the tree folds now is refused before any timing: its rows would attribute
# other code to this commit. `check` reads correctness instead and stays green
# over it.
DS_BIN="$tmp/ds-stale" watchdog sh "$here/run.sh" check fib >/dev/null 2>&1
expects "run.sh check is indifferent to a stale build" 0 $?

DS_BIN="$tmp/ds-stale" watchdog sh "$here/run.sh" bench fib >"$tmp/out.txt" 2>&1
expects "run.sh bench refuses a stale build" 1 $?
if grep -q 'folds to' "$tmp/out.txt"; then
    echo "ok   run.sh bench names the identity the tree folds"
else
    fail "run.sh bench lost the identity report: $(cat "$tmp/out.txt")"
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
DS_BIN="$tmp/ds-stale" watchdog sh "$here/startup.sh" bench -n 1 floor >/dev/null 2>&1
expects "startup.sh refuses a stale build" 1 $?

# The meta line is written before the first stage runs, so a run that dies on
# a wrong stage answer still names the build that answered. The stand-in's
# version line satisfies the floor, and its fib golden is no stage witness.
DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench --json -n 1 trivial >"$tmp/out.txt" 2>&1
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

# The stand-in answers the fib golden, which is no stage's fixture; its
# version line satisfies the floor.
DS_BIN="$tmp/ds" watchdog sh "$here/startup.sh" bench -n 1 trivial >/dev/null 2>&1
expects "startup.sh fails on a wrong stage answer" 1 $?

# ---- ab.sh arguments and exit codes ------------------------------------------

watchdog sh "$here/ab.sh" "$tmp/ds" /nonexistent/ds 1 fib >/dev/null 2>&1
expects "ab.sh refuses a missing binary" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-other" 1 fibb >/dev/null 2>&1
expects "ab.sh refuses an unmatched kernel name" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-other" abc fib >/dev/null 2>&1
expects "ab.sh refuses a non-numeric round count" 2 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-other" 0 fib >/dev/null 2>&1
expects "ab.sh refuses a zero round count" 2 $?

# A pair naming one build twice measures nothing, and a copied binary carries
# the same identity as its source, so the identity is the pair's only tell.
watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds" 1 fib >"$tmp/out.txt" 2>&1
expects "ab.sh refuses a pair carrying one identity" 2 $?
if grep -q 'times one build twice' "$tmp/out.txt"; then
    echo "ok   ab.sh names the pair that measures one build"
else
    fail "ab.sh lost the one-identity refusal: $(cat "$tmp/out.txt")"
fi

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-bad" 2 fib >/dev/null 2>&1
expects "ab.sh fails a dead side" 1 $?

watchdog sh "$here/ab.sh" "$tmp/ds" "$tmp/ds-other" 2 fib >"$tmp/out.txt" 2>&1
expects "ab.sh passes a live pair" 0 $?
if grep -q '^fib ' "$tmp/out.txt"; then
    echo "ok   ab.sh prints the kernel row"
else
    fail "ab.sh printed no kernel row: $(cat "$tmp/out.txt")"
fi

# A/B sides come from two builds by design, so their identities are recorded
# and never compared against this tree's fold: the header says which build each
# side measured.
watchdog sh "$here/ab.sh" "$tmp/ds-stale" "$tmp/ds" 1 fib >"$tmp/out.txt" 2>&1
expects "ab.sh passes a pair of two builds" 0 $?
if grep -q 'build=old-tree' "$tmp/out.txt" && grep -q 'foreign' "$tmp/out.txt"; then
    echo "ok   ab.sh records each side's identity"
else
    fail "ab.sh lost a side's identity: $(cat "$tmp/out.txt")"
fi

# ---- sweep.sh arguments and exit codes ---------------------------------------

# --dry-run resolves paths textually, probes no binary, and executes nothing,
# so it answers green with no ds built at all.
watchdog sh "$here/sweep.sh" --dry-run --kernels fib --rounds 2 >"$tmp/out.txt" 2>&1
expects "sweep.sh dry-run passes with no binary" 0 $?
if grep -q '^dry: .* --tier2 .* # tier2 round 2' "$tmp/out.txt" && grep -q 'nothing executed' "$tmp/out.txt"; then
    echo "ok   sweep.sh dry-run prints the planned commands"
else
    fail "sweep.sh dry-run lost its plan: $(cat "$tmp/out.txt")"
fi

watchdog sh "$here/sweep.sh" --rounds abc >/dev/null 2>&1
expects "sweep.sh refuses a non-numeric round count" 2 $?

watchdog sh "$here/sweep.sh" --rounds 0 >/dev/null 2>&1
expects "sweep.sh refuses a zero round count" 2 $?

watchdog sh "$here/sweep.sh" --profile jit >/dev/null 2>&1
expects "sweep.sh refuses an unknown profile" 2 $?

watchdog sh "$here/sweep.sh" --kernels nope --dry-run >/dev/null 2>&1
expects "sweep.sh refuses an unmatched kernel name" 2 $?

# The subject rule is run.sh bench's: a build whose baked identity is not the
# one the tree folds now refuses before any round runs.
DS_BIN="$tmp/ds-stale" watchdog sh "$here/sweep.sh" --kernels fib >/dev/null 2>&1
expects "sweep.sh refuses a stale build" 1 $?

# A run that exits nonzero is no wall: the row prints WALL-INVALID, the miss
# names itself on stderr, and the invocation carries the failure.
DS_BIN="$tmp/ds-bad" watchdog sh "$here/sweep.sh" --kernels fib --rounds 1 >"$tmp/out.txt" 2>&1
expects "sweep.sh fails on a dead interpreter" 1 $?
if grep -q 'WALL-INVALID' "$tmp/out.txt"; then
    echo "ok   sweep.sh names the invalid row instead of dropping it"
else
    fail "sweep.sh lost the WALL-INVALID row: $(cat "$tmp/out.txt")"
fi

# One green stand-in round answers a valid row (the fake binary prints the
# fib golden both tiers), and the saved stream carries its own record.
DS_BIN="$tmp/ds" watchdog sh "$here/sweep.sh" --kernels fib --rounds 1 --out "$tmp/sweep-mirror.txt" >"$tmp/out.txt" 2>&1
expects "sweep.sh passes a green round" 0 $?
if grep -q '^fib ' "$tmp/out.txt" && grep -q '# sweep: .* lock=' "$tmp/out.txt"; then
    echo "ok   sweep.sh prints the kernel row and the header"
else
    fail "sweep.sh printed no row: $(cat "$tmp/out.txt")"
fi
if grep -q '^fib ' "$tmp/sweep-mirror.txt" && grep -q 'lock=' "$tmp/sweep-mirror.txt"; then
    echo "ok   sweep.sh --out mirrors the stream"
else
    fail "sweep.sh --out mirror broken"
fi

DS_BIN="$tmp/ds" watchdog sh "$here/sweep.sh" --kernels fib --rounds 1 --json >"$tmp/out.txt" 2>&1
expects "sweep.sh bench --json passes a green round" 0 $?
if grep -q '"profile":"dev"' "$tmp/out.txt" && grep -q '"t1_ms"' "$tmp/out.txt"; then
    echo "ok   sweep.sh --json records the meta and the row"
else
    fail "sweep.sh --json lost its rows: $(cat "$tmp/out.txt")"
fi

# ---- interrupt cleanup ------------------------------------------------------- -------------------------------------------------------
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
interrupt_case sweep.sh --kernels fib --rounds 5 --lock "$tmp/ds-sweep-test.lock"

if [ "$failures" -gt 0 ]; then
    echo "selftest: $failures failure(s)"
    exit 1
fi
echo "selftest: all green"
exit 0
