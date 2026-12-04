#!/bin/sh
# Startup bench: cold-start medians for the ds CLI over three fixed
# stages plus the script-cache hit stage (M9 performance-gate prep).
# Modes:
#   startup.sh bench [--json] [-n runs] [metric...]
#       metric... filters the stages: floor trivial small-real warm.
#   startup.sh load [--json] [-n runs]
#       the `warm` cell interleaved between the two artifact loaders —
#       the mmap path and `DS_LOAD_PATH=read` (fs::read + the borrowing
#       reader over the same bytes) — with each arm's artifact-load stage
#       and page-fault counts beside its whole-run median. The loader
#       switch exists for this mode alone; every run outside it maps.
# Stages:
#   floor       `ds --version` — the process + allocator + CLI-parse
#               floor; no compiler or VM code runs.
#   trivial     `ds run startup/trivial.ds` — three statements of pure
#               arithmetic plus one print: front-end + check + lower +
#               VM entry on an empty program graph.
#   small-real  `ds run startup/small-real.ds` — one list literal, a map
#               through the constructor + the set member, one reduce:
#               the same pipeline plus first-allocations cost.
#   warm        `ds run startup/trivial.ds` served from the script-mode
#               dsmod cache (a private DS_CACHE primed untimed) — the
#               cache-hit path, so warm - floor is the artifact load +
#               install + execute cost. The load mode's `mmap` and `read`
#               rows are this stage per loader arm, and `mmap-load` /
#               `read-load` are the artifact read alone.
# The cold stages force `--no-cache`: they never inherit or write a user
# cache, and their numbers stay comparable with the pre-cache suite.
# Adjacent deltas are the diagnostic (trivial - floor is pipeline entry
# cost; small-real - trivial is first-allocation cost).
#
# The warm and load stages prime a private cache root (never the user's
# $DS_CACHE); DS_BENCH_CACHE names one to reuse across invocations, and
# the default mktemp dir is removed at exit.
#
# Numbers are meaningful ONLY under an exclusive lock with the machine
# otherwise idle (same discipline as run.sh bench: an exclusive `flock` on
# the machine-wide lock file). A single run is
# noise; medians under ~30 runs on a loaded machine are indicative
# only. Timings are printed, never committed — performance rounds
# record the medians in commit messages.
#
# Correctness: every timed run's `result:` line is checked against the
# fixture's .golden (floor checks its version line); any mismatch or
# nonzero exit fails loudly — a wrong-result benchmark is worse than
# none.
#
# The ds interpreter is the release CLI, resolved exactly like run.sh:
# DS_BIN wins, else <repo>/target/release/ds(.exe). Build it first with
#   cargo build -p ds-cli --release

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
sdir="$here/startup"

# Per-invocation timeout guard: `timeout` when the platform has it
# (GNU coreutils ships it on the Linux runners and Git-for-Windows),
# else a passthrough — a hung interpreter then fails the invocation
# itself instead of wedging a bench round. `-k` follows the SIGTERM
# with a SIGKILL grace, since a parked ds interpreter outlives SIGTERM
# and would otherwise hold the round open forever.
TIMEOUT_SECS=600
TIMEOUT_GRACE_SECS=10
if command -v timeout >/dev/null 2>&1; then
    TIMEOUT() { timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS" "$@"; }
else
    TIMEOUT() { "$@"; }
fi

# ---- arguments ---------------------------------------------------------------

mode=${1:-}
[ $# -gt 0 ] && shift

usage() {
    echo "usage: startup.sh bench [--json] [-n runs] [metric...]" >&2
    echo "       startup.sh load [--json] [-n runs]" >&2
    echo "  metrics: floor trivial small-real warm" >&2
    echo "  load: the cache-hit cold start under the mmap artifact loader and" >&2
    echo "        under DS_LOAD_PATH=read, interleaved, with the load stage and" >&2
    echo "        the page-fault bill beside each arm's whole-run median" >&2
    exit 2
}

runs=30
json=0
selected=""
while [ $# -gt 0 ]; do
    case $1 in
    -n)
        [ $# -ge 2 ] || usage
        runs=$2
        shift
        ;;
    --json) json=1 ;;
    --*) usage ;;
    -*) usage ;;
    *) selected="$selected $1" ;;
    esac
    shift
done
selected=${selected# }

case $mode in
bench | load) ;;
*) usage ;;
esac
# the load mode's arms are fixed: a metric filter would name stages it does
# not time
[ "$mode" = bench ] || [ -z "$selected" ] || usage
case $runs in
'' | *[!0-9]*) usage ;;
esac
[ "$runs" -gt 0 ] || usage

# ---- ds binary ----------------------------------------------------------------
# DS_BIN wins, else the repo's target dir (release/ds.exe on
# Windows, release/ds elsewhere) — same resolution as run.sh.

ds_bin=""
if [ -n "${DS_BIN:-}" ]; then
    [ -f "$DS_BIN" ] && [ -x "$DS_BIN" ] && ds_bin=$DS_BIN
else
    for candidate in "$here/../target/release/ds.exe" "$here/../target/release/ds"; do
        if [ -x "$candidate" ]; then
            ds_bin=$candidate
            break
        fi
    done
fi
if [ -z "$ds_bin" ]; then
    if [ -n "${DS_BIN:-}" ]; then
        echo "startup.sh: DS_BIN is not an executable file: $DS_BIN" >&2
    else
        echo "startup.sh: no ds binary (set DS_BIN or build: cargo build -p ds-cli --release)" >&2
    fi
    exit 1
fi

all_metrics="floor trivial small-real warm"
metrics=""
if [ "$mode" = bench ]; then
    for name in $all_metrics; do
        keep=0
        if [ -z "$selected" ]; then
            keep=1
        else
            for want in $selected; do
                [ "$want" = "$name" ] && keep=1
            done
        fi
        [ "$keep" = 1 ] && metrics="$metrics $name"
    done
    metrics=${metrics# }
    if [ -z "$metrics" ]; then
        echo "startup.sh: no metric matches:$selected" >&2
        exit 2
    fi
fi

for name in $metrics; do
    case $name in
    trivial | small-real | warm)
        fixture=$name
        [ "$name" = warm ] && fixture=trivial
        [ -f "$sdir/$fixture.ds" ] || {
            echo "startup.sh: missing fixture $sdir/$fixture.ds" >&2
            exit 1
        }
        [ -s "$sdir/$fixture.golden" ] || {
            echo "startup.sh: missing golden $sdir/$fixture.golden" >&2
            exit 1
        }
        ;;
    esac
done

# ---- stats and probes --------------------------------------------------------

# One sample file's median/min/p95 row in the bench table's columns.
stats_row() {
    metric=$1
    samples=$2
    n=$3
    sort -n "$samples" | awk -v metric="$metric" -v runs="$n" -v json="$json" '
        { a[NR] = $1 }
        END {
            min = a[1]
            if (NR % 2) med = a[(NR + 1) / 2]
            else med = (a[NR / 2] + a[NR / 2 + 1]) / 2
            r = int(NR * 0.95)
            if (r < NR * 0.95) r += 1
            if (json)
                printf "{\"metric\":\"%s\",\"runs\":%d,\"median_ms\":%.3f,\"min_ms\":%.3f,\"p95_ms\":%.3f}\n", metric, runs, med / 1000000, min / 1000000, a[r] / 1000000
            else
                printf "%-12s %5d %11.3f %11.3f %11.3f\n", metric, runs, med / 1000000, min / 1000000, a[r] / 1000000
        }'
}

# ---- loader A/B ---------------------------------------------------------------
# The cache-hit cold start under both artifact loaders over one primed private
# cache: the same binary answers both arms, one arm after the other per round
# (mmap, then DS_LOAD_PATH=read, then again) so a drift in machine state lands
# on both. Every timed run carries DS_RUN_CACHE_DEBUG, whose artifact-load lines
# answer the read stage's own wall time beside the whole run; the fault probes
# re-run each arm under `perf stat` for the page-fault bill a mapping pays.

# One cache-hit cold start under `arm` (`mmap` or `read`); the elapsed
# nanoseconds land in `elapsed_ns`, stderr in `$errtmp`.
run_warm_arm() {
    arm=$1
    (
        t0=$(date +%s%N)
        if [ "$arm" = read ]; then
            DS_LOAD_PATH=read DS_RUN_CACHE_DEBUG=1 DS_CACHE=$warm_cache \
                TIMEOUT "$ds_bin" run --print-result "$sdir/trivial.ds" >"$outtmp" 2>"$errtmp"
        else
            DS_RUN_CACHE_DEBUG=1 DS_CACHE=$warm_cache \
                TIMEOUT "$ds_bin" run --print-result "$sdir/trivial.ds" >"$outtmp" 2>"$errtmp"
        fi
        status=$?
        t1=$(date +%s%N)
        printf '%s\n' $((t1 - t0)) >"$nstmp"
        exit "$status"
    ) &
    child=$!
    wait "$child"
    status=$?
    child=""
    elapsed_ns=$(cat "$nstmp" 2>/dev/null)
    return "$status"
}

# The nanoseconds one run's artifact loads paid, summed over the root artifact
# and the walk's dep artifacts (each prints one debug line).
load_stage_ns() {
    sed -n 's/^ds artifact load: \([0-9][0-9]*\) ns .*/\1/p' "$errtmp" |
        awk '{ sum += $1 } END { if (NR > 0) printf "%d\n", sum }'
}

# One timed arm cell: run, verify against the fixture's golden, and append the
# run's wall time and its load-stage wall time to their sample files.
time_arm() {
    arm=$1
    values=$2
    loads=$3
    run_warm_arm "$arm" || die "load $arm: run exited $?"
    check_stage warm
    load_ns=$(load_stage_ns)
    [ -n "$load_ns" ] || die "load $arm: no artifact-load line on stderr (did the run take the cache?)"
    printf '%s\n' "$elapsed_ns" >>"$values"
    printf '%s\n' "$load_ns" >>"$loads"
}

# One arm's page-fault bill: the same cell under `perf stat`. A host without
# perf answers SKIP rows; the counts diagnose the mapping, they gate nothing.
faults_probe() {
    arm=$1
    probe=$2
    if ! command -v perf >/dev/null 2>&1; then
        if [ "$json" = 1 ]; then
            printf '{"metric":"%s-faults","probe":%s,"skipped":"no perf"}\n' "$arm" "$probe"
        else
            printf '%-14s %5s %s\n' "$arm-faults" "$probe" SKIP
        fi
        return 0
    fi
    if [ "$arm" = read ]; then
        DS_LOAD_PATH=read DS_CACHE=$warm_cache perf stat -x, -e minor-faults,major-faults \
            timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS" "$ds_bin" \
            run --print-result "$sdir/trivial.ds" >/dev/null 2>"$faulttmp"
    else
        DS_CACHE=$warm_cache perf stat -x, -e minor-faults,major-faults \
            timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS" "$ds_bin" \
            run --print-result "$sdir/trivial.ds" >/dev/null 2>"$faulttmp"
    fi
    status=$?
    [ "$status" -eq 0 ] || die "$arm-faults probe $probe: run exited $status"
    minor=$(awk -F, '$3 == "minor-faults" { print $1 }' "$faulttmp")
    major=$(awk -F, '$3 == "major-faults" { print $1 }' "$faulttmp")
    [ -n "$minor" ] && [ -n "$major" ] || die "$arm-faults probe $probe: no counter lines from perf stat"
    if [ "$json" = 1 ]; then
        printf '{"metric":"%s-faults","probe":%s,"minor_faults":%s,"major_faults":%s}\n' \
            "$arm" "$probe" "$minor" "$major"
    else
        printf '%-14s %5s minor=%-7s major=%s\n' "$arm-faults" "$probe" "$minor" "$major"
    fi
}

# ---- bench -------------------------------------------------------------------
# One untimed warmup per stage (fs/av caches), then N timed runs, each
# verified against the golden before its timing is kept.

# The subject's identity. `ds --version` prints the build digest the dsmod
# header and the script-cache key fold as `build=<digest>`, and the hidden
# `ds build-id <root>` re-folds that same digest over the tree's current bytes.
# A `target/release/ds` left over from an older build, lifted from another
# worktree, or restored from a build cache answers medians for code this tree
# does not carry, so the two must agree before a stage is timed. The digest
# folds the bytecode crates beside the lock and the run path, so a rebuild that
# only moves ds-vm stays indistinguishable here.
repo=$(CDPATH= cd -- "$here/.." && pwd)
ds_commit=$(git -C "$repo" rev-parse --short HEAD 2>/dev/null) || ds_commit=unknown
# The digests the two probes answer; `build=` is the one spelling every
# harness reads.
ds_baked() {
    TIMEOUT "$1" --version 2>/dev/null | sed -n 's/.* build=\([^ ]*\)$/\1/p'
}
ds_fresh() {
    TIMEOUT "$1" build-id "$2" 2>/dev/null
}
ds_build=$(ds_baked "$ds_bin")
if [ -z "$ds_build" ]; then
    echo "startup.sh: $ds_bin reports no build identity (a packaged build); rebuild it from this tree (cargo build -p ds-cli --release) instead of timing another tree's code" >&2
    exit 1
fi
fresh_build=$(ds_fresh "$ds_bin" "$repo")
if [ "$ds_build" != "$fresh_build" ]; then
    echo "startup.sh: $ds_bin carries build $ds_build, but $repo folds to ${fresh_build:-nothing}; it is not $ds_commit's build, rebuild it (cargo build -p ds-cli --release) instead of timing another tree's code" >&2
    exit 1
fi

outtmp=$(mktemp 2>/dev/null) || outtmp="/tmp/ds-startup-out.$$"
valstmp=$(mktemp 2>/dev/null) || valstmp="/tmp/ds-startup-vals.$$"
nstmp=$(mktemp 2>/dev/null) || nstmp="/tmp/ds-startup-ns.$$"
errtmp=$(mktemp 2>/dev/null) || errtmp="/tmp/ds-startup-err.$$"
faulttmp=$(mktemp 2>/dev/null) || faulttmp="/tmp/ds-startup-faults.$$"
floorvals=$(mktemp 2>/dev/null) || floorvals="/tmp/ds-startup-floor.$$"
mmapvals=$(mktemp 2>/dev/null) || mmapvals="/tmp/ds-startup-mmap.$$"
readvals=$(mktemp 2>/dev/null) || readvals="/tmp/ds-startup-read.$$"
mmaploads=$(mktemp 2>/dev/null) || mmaploads="/tmp/ds-startup-mmap-load.$$"
readloads=$(mktemp 2>/dev/null) || readloads="/tmp/ds-startup-read-load.$$"
deltavals=$(mktemp 2>/dev/null) || deltavals="/tmp/ds-startup-delta.$$"
loaddeltavals=$(mktemp 2>/dev/null) || loaddeltavals="/tmp/ds-startup-load-delta.$$"
warm_cache=${DS_BENCH_CACHE:-}
if [ -z "$warm_cache" ]; then
    warm_cache=$(mktemp -d 2>/dev/null) || warm_cache="/tmp/ds-startup-warm.$$"
fi
mkdir -p "$warm_cache"

# The timed run's child process; the signal traps end it by pid.
child=""

# Every pid below this shell, one per line. A killed wrapper does not take
# its child with it: `timeout` forwards the signal and exits, so a parked
# interpreter reparents out of reach of a kill aimed at the wrapper alone.
descendants() {
    ps -eo pid=,ppid= 2>/dev/null | awk -v root="$$" '
        { parent[$1] = $2 }
        END {
            frontier[++open] = root
            while (open > 0) {
                pid = frontier[open--]
                for (candidate in parent)
                    if (parent[candidate] == pid) {
                        print candidate
                        frontier[++open] = candidate
                    }
            }
        }'
}

# TERM, then KILL after a grace: an interpreter parked in a wait outlives
# TERM, and the wrapper's own KILL grace applies to its timeout only.
kill_tree() {
    pids="$(descendants) $child"
    # shellcheck disable=SC2086
    kill -TERM $pids 2>/dev/null
    sleep 1
    pids="$pids $(descendants)"
    # shellcheck disable=SC2086
    kill -KILL $pids 2>/dev/null
    return 0
}

cleanup() {
    rm -f "$outtmp" "$valstmp" "$nstmp" "$errtmp" "$faulttmp" \
        "$floorvals" "$mmapvals" "$readvals" "$mmaploads" "$readloads" \
        "$deltavals" "$loaddeltavals"
    rm -rf "$warm_cache"
}

# A trap cannot fire while the shell waits on a foreground command, so every
# stage run rides `wait`; the trap ends the subtree and exits.
interrupted() {
    kill_tree
    exit "$1"
}
trap cleanup EXIT
trap 'interrupted 130' INT
trap 'interrupted 143' TERM

die() {
    echo "FAIL: $*" >&2
    exit 1
}

# Runs the stage once, stdout into $outtmp and stderr discarded, with the
# elapsed nanoseconds in `elapsed_ns`. Both clocks read inside the child, so
# the fork that makes the run killable by pid stays out of the measured
# window.
elapsed_ns=""
run_stage() {
    stage=$1
    (
        t0=$(date +%s%N)
        case $stage in
        floor) TIMEOUT "$ds_bin" --version ;;
        # the answer switch: the fixture prints its own `result:` line and
        # the entry's answer echoes only when it is non-unit
        warm) DS_CACHE=$warm_cache TIMEOUT "$ds_bin" run --print-result "$sdir/trivial.ds" ;;
        *) TIMEOUT "$ds_bin" run --no-cache --print-result "$sdir/$stage.ds" ;;
        esac >"$outtmp" 2>/dev/null
        status=$?
        t1=$(date +%s%N)
        printf '%s\n' $((t1 - t0)) >"$nstmp"
        exit "$status"
    ) &
    child=$!
    wait "$child"
    status=$?
    child=""
    elapsed_ns=$(cat "$nstmp" 2>/dev/null)
    return "$status"
}

# Verifies the just-run stage's output line against its expectation.
check_stage() {
    stage=$1
    if [ "$stage" = floor ]; then
        out=$(sed -n 's/\r$//;1p' "$outtmp")
        case $out in
        ds\ *) return 0 ;;
        *) die "floor: expected a version line, got [$out]" ;;
        esac
    fi
    # the warm stage runs the trivial fixture through the cache
    [ "$stage" = warm ] && stage=trivial
    golden=$(sed -n 's/\r$//;1p' "$sdir/$stage.golden")
    out=$(sed 's/\r$//' "$outtmp" | grep '^result:' | tail -n 1)
    [ -n "$out" ] || die "$stage: no \`result:\` line on stdout (did the script run?)"
    [ "$out" = "$golden" ] || die "$stage: expected [$golden] got [$out]"
}

# `date +%s%N` prints nanoseconds on GNU date only; BSD date answers
# seconds plus a literal `N`. These numbers gate M9 perf records, so a
# non-digit answer refuses loudly instead of timing on a broken scale
# (the portable fallback would be `date +%s` whole seconds).
probe=$(date +%s%N)
case $probe in
'' | *[!0-9]*)
    echo "startup.sh: \`date +%s%N\` answered [$probe] — this date has no nanoseconds (BSD); the bench needs GNU date, or a rework over the \`date +%s\` fallback" >&2
    exit 1
    ;;
esac

if [ "$json" = 0 ]; then
    printf '# ds: %s (%s) runs=%s git=%s\n' "$ds_bin" "$(TIMEOUT "$ds_bin" --version 2>/dev/null)" "$runs" "$ds_commit"
    printf '%-12s %5s %11s %11s %11s\n' METRIC RUNS MEDIAN_MS MIN_MS P95_MS
else
    # the meta line a saved row stream needs: the median rows repeat the
    # binary's identity once per stage otherwise, and the date alone does
    # not say which build answered
    printf '{"meta":{"date":"%s","git":"%s","ds":"%s","ds_build":"%s","ds_path":"%s","runs":%s}}\n' \
        "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$ds_commit" "$(TIMEOUT "$ds_bin" --version 2>&1)" \
        "$ds_build" "$ds_bin" "$runs"
fi

if [ "$mode" = load ]; then
    # the prime writes the private cache's root and dep artifacts; every timed
    # run below then takes the hit path
    run_warm_arm mmap || die "load mmap: prime run exited $?"
    check_stage warm
    : >"$floorvals"
    i=0
    while [ "$i" -lt "$runs" ]; do
        run_stage floor
        status=$?
        [ "$status" -eq 0 ] || die "floor: run $((i + 1)) exited $status"
        check_stage floor
        printf '%s\n' "$elapsed_ns" >>"$floorvals"
        i=$((i + 1))
    done
    : >"$mmapvals"
    : >"$readvals"
    : >"$mmaploads"
    : >"$readloads"
    : >"$deltavals"
    : >"$loaddeltavals"
    i=0
    while [ "$i" -lt "$runs" ]; do
        # alternate the arm order per round so neither side rides the pair's
        # first slot (the page cache and the scheduler warm the second run)
        if [ $((i % 2)) -eq 0 ]; then
            time_arm mmap "$mmapvals" "$mmaploads"
            mmap_ns=$elapsed_ns
            mmap_load=$load_ns
            time_arm read "$readvals" "$readloads"
            read_ns=$elapsed_ns
            read_load=$load_ns
        else
            time_arm read "$readvals" "$readloads"
            read_ns=$elapsed_ns
            read_load=$load_ns
            time_arm mmap "$mmapvals" "$mmaploads"
            mmap_ns=$elapsed_ns
            mmap_load=$load_ns
        fi
        printf '%s\n' $((mmap_ns - read_ns)) >>"$deltavals"
        printf '%s\n' $((mmap_load - read_load)) >>"$loaddeltavals"
        i=$((i + 1))
    done
    stats_row floor "$floorvals" "$runs"
    stats_row mmap "$mmapvals" "$runs"
    stats_row read "$readvals" "$runs"
    stats_row mmap-load "$mmaploads" "$runs"
    stats_row read-load "$readloads" "$runs"
    # paired per-round differences: mmap minus read, so a negative median is the
    # mmap arm finishing sooner on the same round
    stats_row mmap-read "$deltavals" "$runs"
    stats_row mmap-load-read-load "$loaddeltavals" "$runs"
    p=1
    while [ "$p" -le 3 ]; do
        faults_probe mmap "$p"
        faults_probe read "$p"
        p=$((p + 1))
    done
    exit 0
fi

for metric in $metrics; do
    run_stage "$metric" || die "$metric: warmup run exited $?"
    # the warm stage's first run primes its private cache; the warmup
    # above is that prime, so every timed run takes the hit path
    check_stage "$metric"
    : >"$valstmp"
    i=0
    while [ "$i" -lt "$runs" ]; do
        run_stage "$metric"
        status=$?
        [ "$status" -eq 0 ] || die "$metric: run $((i + 1)) exited $status"
        check_stage "$metric"
        printf '%s\n' "$elapsed_ns" >>"$valstmp"
        i=$((i + 1))
    done
    stats_row "$metric" "$valstmp" "$runs"
done
