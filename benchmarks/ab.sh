#!/bin/sh
# Interleaved A/B wall-clock timing for two ds binaries over the kernels.
#   ab.sh <binA> <binB> [rounds] [kernel...]
# Runs one kernel at a time, alternating A,B,A,B... for `rounds` per side
# (default 10), then prints one row per kernel: both medians in
# milliseconds and the signed delta. The header names each side's path and
# the build identity it reports, and a pair whose two sides carry one identity
# refuses before any round runs, since it times a single build twice. A run
# that exits nonzero is no timing: it stays out of its side's median, its count
# prints on stderr, and the invocation exits nonzero. A binary that is not executable, a
# round count that is not a positive integer, and a kernel name nothing
# matches refuse before any round runs. One invocation
# is one sample pair set; run under an exclusive flock with the machine idle
# (same discipline as run.sh bench). Numbers are never committed. Both
# binaries run the cold path (`--no-cache`): neither side inherits or
# writes a user cache, and the pair stays comparable with run.sh — the
# script-cache key already separates the two builds, so an A/B of a
# lowering change measures two different bytecodes, never one twice.

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
kdir="$here/kernels"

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

# `date +%s%N` prints nanoseconds on GNU date only; BSD date answers
# seconds plus a literal `N`. These numbers gate M8/M9 perf records, so
# a non-digit answer refuses loudly instead of timing on a broken scale
# (the portable fallback would be `date +%s` whole seconds).
probe=$(date +%s%N)
case $probe in
'' | *[!0-9]*)
    echo "ab.sh: \`date +%s%N\` answered [$probe] — this date has no nanoseconds (BSD); the bench needs GNU date, or a rework over the \`date +%s\` fallback" >&2
    exit 1
    ;;
esac

binA=${1:?usage: ab.sh <binA> <binB> [rounds] [kernel...]}
binB=${2:?usage: ab.sh <binA> <binB> [rounds] [kernel...]}
rounds=${3:-10}
shift 3 2>/dev/null || shift $#

# A binary that is not there reads as a dead side, not as a typo in the
# invocation: name it before any round runs.
for side in A B; do
    eval "bin=\$bin${side}"
    if [ ! -f "$bin" ] || [ ! -x "$bin" ]; then
        echo "ab.sh: bin$side is not an executable file: $bin" >&2
        exit 2
    fi
done
case $rounds in
'' | *[!0-9]*)
    echo "ab.sh: rounds must be a positive integer, got [$rounds]" >&2
    exit 2
    ;;
esac
[ "$rounds" -gt 0 ] || {
    echo "ab.sh: rounds must be a positive integer, got [$rounds]" >&2
    exit 2
}

selected=${*:-}
all_kernels=$(ls "$kdir"/*.ds 2>/dev/null | sed 's|.*/||; s|\.ds$||' | sort)
kernels=""
for name in $all_kernels; do
    keep=0
    if [ -z "$selected" ]; then
        keep=1
    else
        for want in $selected; do
            [ "$want" = "$name" ] && keep=1
        done
    fi
    [ "$keep" = 1 ] && kernels="$kernels $name"
done
kernels=${kernels# }

# A kernel name nothing matches is a typo, not an empty round: the header
# alone would read as a clean A/B over zero kernels.
if [ -z "$kernels" ]; then
    echo "ab.sh: no kernel matches:$selected" >&2
    echo "  kernels:$all_kernels" | tr '\n' ' ' >&2
    echo >&2
    exit 2
fi

# The per-side sample files live for the whole kernel loop; an
# interrupt must not leave the `ab_A.$$`/`ab_B.$$` corpses behind.
tmpA=$(mktemp 2>/dev/null) || tmpA="${TMPDIR:-/tmp}/ab_A.$$"
tmpB=$(mktemp 2>/dev/null) || tmpB="${TMPDIR:-/tmp}/ab_B.$$"
nstmp=$(mktemp 2>/dev/null) || nstmp="${TMPDIR:-/tmp}/ab_ns.$$"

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

ab_cleanup() {
    rm -f "$tmpA" "$tmpB" "$nstmp"
}

# A trap cannot fire while the shell waits on a foreground command, so every
# run rides `wait`; the trap ends the subtree and exits.
interrupted() {
    kill_tree
    exit "$1"
}
trap ab_cleanup EXIT
trap 'interrupted 130' INT
trap 'interrupted 143' TERM

# Times one run into `elapsed_ns` and answers its exit status: a failed
# run is not a sample, so the caller keeps it out of the median and counts
# it instead. A sample file holding `FAIL` would sort as 0 and read as a
# genuine (fast) timing. Both clocks read inside the child, so the fork
# that makes the run killable by pid stays out of the measured window.
elapsed_ns=""
times_bin() {
    (
        t0=$(date +%s%N)
        TIMEOUT "$1" run --no-cache "$2" >/dev/null 2>&1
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

# The median of one integer per line on stdin, in whole nanoseconds. An
# even count averages the middle pair, and a .5 average prints with its
# fraction instead of truncating.
median_of() {
    sort -n | awk '{a[NR] = $1} END {if (NR) printf "%.1f", (NR % 2) ? a[(NR + 1) / 2] : (a[NR / 2] + a[NR / 2 + 1]) / 2}'
}

# One side's build identity: the digest `ds --version` spells as
# `build=<digest>`, the field every harness reads, plus whether the path sits
# outside this tree. A/B sides come from two builds by design, so neither is
# compared against this tree's fold; a pair whose two sides carry one identity
# is refused instead, since it times a single build twice. The probe rides the
# timeout guard, like every interpreter invocation here.
repo=$(CDPATH= cd -- "$here/.." && pwd)
ab_commit=$(git -C "$repo" rev-parse --short HEAD 2>/dev/null) || ab_commit=unknown
side_build() {
    TIMEOUT "$1" --version 2>/dev/null | sed -n 's/.* build=\([^ ]*\)$/\1/p'
}
a_build=$(side_build "$binA")
b_build=$(side_build "$binB")
if [ -n "$a_build" ] && [ "$a_build" = "$b_build" ]; then
    echo "ab.sh: binA and binB both carry build $a_build, so this pair times one build twice; point the sides at two builds" >&2
    exit 2
fi
side_line() {
    note=""
    case $1 in
    "$repo"/*) ;;
    *) note=" foreign" ;;
    esac
    printf '%s build=%s%s' "$1" "${2:-absent}" "$note"
}

failed_kernels=0
printf '# ab: A=%s B=%s rounds=%s git=%s\n' "$binA" "$binB" "$rounds" "$ab_commit"
printf '# ab: A: %s\n' "$(side_line "$binA" "$a_build")"
printf '# ab: B: %s\n' "$(side_line "$binB" "$b_build")"
printf '%-12s %10s %10s %8s\n' KERNEL A_MS B_MS DELTA
for name in $kernels; do
    file="$kdir/$name.ds"
    : >"$tmpA"
    : >"$tmpB"
    failA=0
    failB=0
    r=0
    while [ "$r" -lt "$rounds" ]; do
        if times_bin "$binA" "$file"; then
            printf '%s\n' "$elapsed_ns" >>"$tmpA"
        else
            failA=$((failA + 1))
        fi
        if times_bin "$binB" "$file"; then
            printf '%s\n' "$elapsed_ns" >>"$tmpB"
        else
            failB=$((failB + 1))
        fi
        r=$((r + 1))
    done
    if [ "$failA" -gt 0 ] || [ "$failB" -gt 0 ]; then
        failed_kernels=$((failed_kernels + 1))
        printf 'ab: %s: %s of %s A runs and %s of %s B runs failed\n' \
            "$name" "$failA" "$rounds" "$failB" "$rounds" >&2
    fi
    ma=$(median_of <"$tmpA")
    mb=$(median_of <"$tmpB")
    a_ms=-
    b_ms=-
    [ -n "$ma" ] && a_ms=$(awk -v ns="$ma" 'BEGIN {printf "%.3f", ns / 1e6}')
    [ -n "$mb" ] && b_ms=$(awk -v ns="$mb" 'BEGIN {printf "%.3f", ns / 1e6}')
    if [ -z "$ma" ] || [ -z "$mb" ]; then
        printf '%-12s %10s %10s %8s\n' "$name" "$a_ms" "$b_ms" RUNFAIL
    else
        # whole-millisecond samples truncate a 4.4-vs-3.6 pair into a
        # 0% delta, and a zero baseline would divide it away
        delta=$(awk -v a="$ma" -v b="$mb" 'BEGIN {
            if (a > 0) printf "%+.1f%%", 100 * (b - a) / a
            else printf "-"
        }')
        printf '%-12s %10s %10s %8s\n' "$name" "$a_ms" "$b_ms" "$delta"
    fi
done

# A silently green run over a side that never answered would read as a
# clean A/B; the exit status carries the failures the medians excluded.
if [ "$failed_kernels" -gt 0 ]; then
    echo "ab: $failed_kernels kernel(s) had failed runs" >&2
    exit 1
fi
