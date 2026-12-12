#!/bin/sh
# The wall-clock regression gate, informational first: one pass times the
# four startup faces through benchmarks/startup.sh bench --json (the
# medians, the golden checks, and the stale-binary refusal are that
# harness's own) plus the mutation kernel's wall — the collection
# mutation program the crates/ds-pins gungraun kernel drives, run here
# through `ds run` the way startup.sh drives its fixtures, never through
# the valgrind runner the pins need. Every stage answers one
# `stage=<name> median_ms=... threshold_ms=... state=ok|breach` line and
# a `breach=<count>` tail; the human summary follows on stdout, and a
# breach prints a `::warning::` annotation on stderr. The gate never
# fails the invocation on a breach: ten green CI runs fix the runner
# noise band, and only then do the thresholds tighten to that band and
# the gate start failing. Until then this gate stays informational.
#
# Each run appends one CSV row for the future noise band, default
# target/wallclock-runs.csv (untracked, private per worktree);
# DS_WALLCLOCK_CSV names another path.
#
# Thresholds: three times the dev-host recorded medians, explicit below.
# floor/trivial/small-real/warm come from the 2026-12-01 startup medians
# over 30 runs on the 32-core Linux dev host
# (benchmarks/results/2026-12-01-startup.jsonl: 4.869, 11.724, 11.837,
# 4.444 ms). mutation comes from the same host's first recorded kernel
# wall — the gate's own validation run, median 30.627 ms over 30 verified
# runs (kernel wall plus the front-end compile `ds run` pays): the
# kernel's Ir pin and the fixture's checksum pin the workload, so a
# re-measured median re-tightens the constant instead of moving the gate.
# These are
# regression floors, not performance claims: a shared runner's fork/exec
# floor alone can sit near the startup bands, which is exactly why a
# breach annotates instead of failing today.
#
# Tier: every stage here measures tier 1, the interpreted dispatch. The
# CLI cannot arm tier 2 yet, so the gate lines and the CSV rows carry no
# tier flavor and silently mean tier 1; when the CLI exposure lands, the
# tier moves into the stage names and the CSV columns rather than these
# rows re-meaning themselves.
#
# Timing discipline: one invocation is one gate sample. Run it under the
# machine-wide exclusive flock with the machine otherwise idle, exactly
# like startup.sh and run.sh; the CI wallclock job does the same.
#
# Modes:
#   wallclock.sh            the gate
#   wallclock.sh self-test  canned medians through the verdict and
#                           annotation printer, one forced breach through
#                           the threshold overrides; no timing, no files
#
# Knobs:
#   DS_WALLCLOCK_RUNS             timed runs per stage (default 30)
#   DS_WALLCLOCK_CSV              the CSV path (default target/wallclock-runs.csv)
#   DS_WALLCLOCK_MAX_FLOOR_MS     per-stage threshold overrides, milliseconds,
#   DS_WALLCLOCK_MAX_TRIVIAL_MS   for tests and what-ifs
#   DS_WALLCLOCK_MAX_SMALL_REAL_MS
#   DS_WALLCLOCK_MAX_WARM_MS
#   DS_WALLCLOCK_MAX_MUTATION_MS

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo=$(CDPATH= cd -- "$here/.." && pwd)
kdir="$here/wallclock"

# Threshold constants: three times the dev-host recorded medians named in
# the header comment.
THRESH_FLOOR_MS=14.607
THRESH_TRIVIAL_MS=35.172
THRESH_SMALL_REAL_MS=35.511
THRESH_WARM_MS=13.332
THRESH_MUTATION_MS=91.881

# Per-invocation timeout guard, the same shape startup.sh uses: a hung
# interpreter fails the invocation instead of wedging a gate run.
TIMEOUT_SECS=600
TIMEOUT_GRACE_SECS=10
if command -v timeout >/dev/null 2>&1; then
    TIMEOUT() { timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS" "$@"; }
else
    TIMEOUT() { "$@"; }
fi

die() {
    echo "FAIL: $*" >&2
    exit 1
}

usage() {
    echo "usage: wallclock.sh" >&2
    echo "       wallclock.sh self-test" >&2
    exit 2
}

# ---- stage metadata ---------------------------------------------------------

median_var() {
    case $1 in
    small-real) echo med_small_real ;;
    *) echo "med_$1" ;;
    esac
}

threshold_var() {
    case $1 in
    floor) echo THRESH_FLOOR_MS ;;
    trivial) echo THRESH_TRIVIAL_MS ;;
    small-real) echo THRESH_SMALL_REAL_MS ;;
    warm) echo THRESH_WARM_MS ;;
    mutation) echo THRESH_MUTATION_MS ;;
    esac
}

override_var() {
    case $1 in
    floor) echo DS_WALLCLOCK_MAX_FLOOR_MS ;;
    trivial) echo DS_WALLCLOCK_MAX_TRIVIAL_MS ;;
    small-real) echo DS_WALLCLOCK_MAX_SMALL_REAL_MS ;;
    warm) echo DS_WALLCLOCK_MAX_WARM_MS ;;
    mutation) echo DS_WALLCLOCK_MAX_MUTATION_MS ;;
    esac
}

# The stage's threshold: the override when it names a number in
# milliseconds, the constant otherwise.
threshold_of() {
    stage=$1
    eval "default_value=\$$(
        threshold_var "$stage"
    )"
    eval "override=\${$(override_var "$stage"):-}"
    value=${override:-$default_value}
    printf '%s' "$value" | grep -Eq '^[0-9]+(\.[0-9]+)?$' || return 1
    printf '%s\n' "$value"
}

# ---- verdict and output -----------------------------------------------------
# One pass over the five stages in their fixed order: the machine lines
# first, then the human summary. Reads med_<stage> (milliseconds), prints
# on stdout, annotations on stderr, and answers the breach count in
# $breach. Never fails a breach: the informational phase annotates only.
# The return status is nonzero when a threshold override is not a
# millisecond number — a harness misuse the callers refuse on, never a
# verdict.

judge() {
    breach=0
    bad_threshold=0
    rows=""
    for stage in floor trivial small-real warm mutation; do
        eval "med=\$$( \
            median_var "$stage" \
        )"
        thr=$(threshold_of "$stage")
        if [ -z "$thr" ]; then
            echo "FAIL: $(override_var "$stage") answers a non-millisecond threshold" >&2
            bad_threshold=1
            continue
        fi
        state=$(awk -v m="$med" -v t="$thr" 'BEGIN { print (m <= t) ? "ok" : "breach" }')
        printf 'stage=%s median_ms=%s threshold_ms=%s state=%s\n' "$stage" "$med" "$thr" "$state"
        rows="$rows  $stage: $med ms (threshold $thr ms)
"
        if [ "$state" = breach ]; then
            breach=$((breach + 1))
            printf '::warning title=wallclock gate::%s breached: median %s ms over the %s ms threshold (informational: the gate annotates, it does not fail)\n' \
                "$stage" "$med" "$thr" >&2
        fi
    done
    printf 'breach=%s\n' "$breach"
    echo "--"
    if [ "$breach" -eq 0 ]; then
        echo "wall-clock gate: green"
    else
        echo "wall-clock gate: $breach breach(es), annotated, not failing"
    fi
    printf '%s' "$rows"
    echo "informational phase: thresholds sit at three times the recorded dev-host medians; ten green CI runs fix the runner noise band, then the thresholds tighten to the band and a breach starts failing"
    return "$bad_threshold"
}

# ---- mutation kernel cell ---------------------------------------------------
# The ds program the gungraun kernel drives, through `ds run --no-cache`
# with the fixture printing its own `result:` line (the entry answers
# unit, so the process exit stays clean). One untimed warmup, then N
# verified runs; both clock reads sit inside the forked child so the fork
# stays out of the measured window.

golden_first=""
outtmp=""
nstmp=""
jsonfile=""
sumtmp=""
mutvals=""

cleanup() {
    [ -n "$jsonfile" ] && rm -f "$jsonfile"
    [ -n "$outtmp" ] && rm -f "$outtmp"
    [ -n "$nstmp" ] && rm -f "$nstmp"
    [ -n "$sumtmp" ] && rm -f "$sumtmp"
    [ -n "$mutvals" ] && rm -f "$mutvals"
    return 0
}
trap cleanup EXIT

median_of_file() {
    sort -n "$1" | awk '{
        a[NR] = $1
    } END {
        if (NR % 2) med = a[(NR + 1) / 2]
        else med = (a[NR / 2] + a[NR / 2 + 1]) / 2
        printf "%.3f\n", med / 1000000
    }'
}

mutation_run_once() {
    (
        t0=$(date +%s%N)
        TIMEOUT "$ds_path" run --no-cache --print-result "$kdir/mutation-kernel.ds" >"$outtmp" 2>/dev/null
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

mutation_check() {
    out=$(sed 's/\r$//' "$outtmp" | grep '^result:' | tail -n 1)
    [ -n "$out" ] || die "mutation: no \`result:\` line on stdout (did the kernel run?)"
    [ "$out" = "$golden_first" ] ||
        die "mutation: expected [$golden_first] got [$out]"
}

mutation_cell() {
    [ -f "$kdir/mutation-kernel.ds" ] || die "missing fixture $kdir/mutation-kernel.ds"
    [ -s "$kdir/mutation-kernel.golden" ] || die "missing golden $kdir/mutation-kernel.golden"
    golden_first=$(sed -n 's/\r$//;1p' "$kdir/mutation-kernel.golden")
    mutation_run_once || die "mutation: warmup run exited $?"
    mutation_check
    mutvals=$(mktemp 2>/dev/null) || mutvals="/tmp/ds-wallclock-mut.$$"
    : >"$mutvals"

    i=0
    while [ "$i" -lt "$runs" ]; do
        mutation_run_once || die "mutation: run $((i + 1)) exited $status"
        case $elapsed_ns in
        '' | *[!0-9]*) die "mutation: run $((i + 1)) answered no elapsed time" ;;
        esac
        mutation_check
        printf '%s\n' "$elapsed_ns" >>"$mutvals"
        i=$((i + 1))
    done
    med_mutation=$(median_of_file "$mutvals")
    rm -f "$mutvals"
}

# ---- self-test --------------------------------------------------------------
# Canned medians through the verdict printer: the green set answers no
# breach, the forced override answers the annotation block with the exit
# status still zero, and a non-numeric override refuses. No timing, no
# files written.

self_test() {
    med_floor=4.869
    med_trivial=11.724
    med_small_real=11.837
    med_warm=4.444
    med_mutation=21.500

    green=$(judge 2>/dev/null) || {
        echo "FAIL: the green canned medians exited nonzero" >&2
        return 1
    }
    case $green in
    *breach=0*) ;;
    *) echo "FAIL: the green canned medians answered a breach: $green" >&2
        return 1 ;;
    esac
    case $green in
    *state=breach*)
        echo "FAIL: the green canned medians breached a stage" >&2
        return 1
        ;;
    esac
    case $green in
    *"wall-clock gate: green"*) ;;
    *) echo "FAIL: the green summary line missing" >&2
        return 1 ;;
    esac

    DS_WALLCLOCK_MAX_MUTATION_MS=0.001
    breached=$(judge 2>/dev/null)
    status=$?
    unset DS_WALLCLOCK_MAX_MUTATION_MS
    [ "$status" -eq 0 ] || {
        echo "FAIL: the forced breach exited nonzero" >&2
        return 1
    }
    case $breached in
    *stage=mutation*state=breach*) ;;
    *) echo "FAIL: the forced breach did not name the mutation stage: $breached" >&2
        return 1 ;;
    esac
    case $breached in
    *breach=1*) ;;
    *) echo "FAIL: the forced breach answered no breach count: $breached" >&2
        return 1 ;;
    esac
    case $breached in
    *"wall-clock gate: 1 breach"*) ;;
    *) echo "FAIL: the breach summary missing: $breached" >&2
        return 1 ;;
    esac

    DS_WALLCLOCK_MAX_MUTATION_MS=0.001
    warned=$(judge 2>&1 >/dev/null)
    unset DS_WALLCLOCK_MAX_MUTATION_MS
    case $warned in
    *"::warning"*) ;;
    *) echo "FAIL: no warning annotation on the forced breach" >&2
        return 1 ;;
    esac

    DS_WALLCLOCK_MAX_WARM_MS=fast
    if judge >/dev/null 2>&1; then
        unset DS_WALLCLOCK_MAX_WARM_MS
        echo "FAIL: a non-numeric threshold override passed" >&2
        return 1
    fi
    unset DS_WALLCLOCK_MAX_WARM_MS
    echo "wallclock self-test: green verdict, forced-breach annotation, informational exit, and threshold validation all hold"
}

# ---- gate run ---------------------------------------------------------------

mode=${1:-gate}
[ $# -gt 0 ] && shift
case $mode in
gate | self-test) ;;
*) usage ;;
esac
if [ "$mode" = self-test ]; then
    [ $# -eq 0 ] || usage
    self_test
    exit $?
fi
[ $# -eq 0 ] || usage

case ${DS_WALLCLOCK_RUNS:-30} in
'' | *[!0-9]*) die "DS_WALLCLOCK_RUNS answers [$DS_WALLCLOCK_RUNS]; a run count is a number" ;;
esac
runs=${DS_WALLCLOCK_RUNS:-30}
[ "$runs" -gt 0 ] || die "DS_WALLCLOCK_RUNS answers [$runs]; it needs at least one run"

# every threshold must name a number before anything is timed
for stage in floor trivial small-real warm mutation; do
    threshold_of "$stage" >/dev/null ||
        die "$(override_var "$stage") answers a non-millisecond threshold"
done

jsonfile=$(mktemp 2>/dev/null) || jsonfile="/tmp/ds-wallclock-json.$$"
outtmp=$(mktemp 2>/dev/null) || outtmp="/tmp/ds-wallclock-out.$$"
nstmp=$(mktemp 2>/dev/null) || nstmp="/tmp/ds-wallclock-ns.$$"

# the startup faces: startup.sh resolves the binary, refuses a stale one,
# verifies every run against its golden, and prints one JSON row per face.
# It is invoked through sh like every harness in this directory (the repo
# commits the scripts non-executable and CI calls them through bash/sh).
sh "$here/startup.sh" bench --json -n "$runs" >"$jsonfile" || die "startup.sh bench failed"

ds_path=$(sed -n 's/.*"ds_path":"\([^"]*\)".*/\1/p' "$jsonfile" | head -n 1)
ds_build=$(sed -n 's/.*"ds_build":"\([^"]*\)".*/\1/p' "$jsonfile" | head -n 1)
git_sha=$(sed -n 's/.*"git":"\([^"]*\)".*/\1/p' "$jsonfile" | head -n 1)
[ -n "$ds_path" ] && [ -x "$ds_path" ] || die "startup.sh answered no ds binary path"

median_from_json() {
    metric=$1
    v=$(sed -n "s/.*\"metric\":\"$metric\",\"runs\":[0-9]*,\"median_ms\":\([0-9.]*\),.*/\1/p" "$jsonfile")
    [ -n "$v" ] || die "startup.sh answered no median for $metric"
    printf '%s\n' "$v"
}
med_floor=$(median_from_json floor)
med_trivial=$(median_from_json trivial)
med_small_real=$(median_from_json small-real)
med_warm=$(median_from_json warm)

mutation_cell

printf 'wallclock git=%s build=%s runs=%s\n' "$git_sha" "$ds_build" "$runs"
sumtmp=$(mktemp 2>/dev/null) || sumtmp="/tmp/ds-wallclock-summary.$$"
judge >"$sumtmp" || die "the threshold verdicts are broken (a bad override?)"
cat "$sumtmp"

# the noise-band row: one CSV line per invocation
csv=${DS_WALLCLOCK_CSV:-$repo/target/wallclock-runs.csv}
mkdir -p "$(dirname -- "$csv")"
[ -f "$csv" ] || printf 'utc,git,build,runs,floor_ms,trivial_ms,small_real_ms,warm_ms,mutation_ms,breaches\n' >>"$csv"
printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$git_sha" "$ds_build" "$runs" \
    "$med_floor" "$med_trivial" "$med_small_real" "$med_warm" "$med_mutation" \
    "$breach" >>"$csv"

# the numbers ride the job summary when a summary exists (CI)
[ -n "${GITHUB_STEP_SUMMARY:-}" ] && cat "$sumtmp" >>"$GITHUB_STEP_SUMMARY"

exit 0
