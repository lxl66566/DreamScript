#!/bin/sh
# Interleaved A/B wall-clock timing for two ds binaries over the kernels.
#   ab.sh <binA> <binB> [rounds] [kernel...]
# Runs one kernel at a time, alternating A,B,A,B... for `rounds` per side
# (default 10), then prints per-kernel medians and the delta. A run that
# exits nonzero is no timing: it stays out of its side's median, its count
# prints on stderr, and the invocation exits nonzero. One invocation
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

# The per-side sample files live for the whole kernel loop; an
# interrupt must not leave the `ab_A.$$`/`ab_B.$$` corpses behind.
tmpA=""
tmpB=""
ab_cleanup() {
    [ -n "$tmpA" ] && rm -f "$tmpA"
    [ -n "$tmpB" ] && rm -f "$tmpB"
}
trap ab_cleanup EXIT
trap 'ab_cleanup; exit 1' INT TERM

# Times one run into `elapsed_ms` and answers its exit status: a failed
# run is not a sample, so the caller keeps it out of the median and counts
# it instead. A sample file holding `FAIL` would sort as 0 and read as a
# genuine (fast) timing.
times_bin() {
    bin=$1
    file=$2
    t0=$(date +%s%N)
    TIMEOUT "$bin" run --no-cache "$file" >/dev/null 2>&1
    status=$?
    t1=$(date +%s%N)
    elapsed_ms=$(((t1 - t0) / 1000000))
    return "$status"
}

median_of() {
    # one integer per line on stdin, prints the median
    sort -n | awk '{a[NR]=$1} END {if (NR) printf "%s", a[int((NR + 1) / 2)]}'
}

failed_kernels=0
printf '%-12s %10s %10s %8s\n' KERNEL A_MS B_MS DELTA
for name in $kernels; do
    file="$kdir/$name.ds"
    : >"${TMPDIR:-/tmp}/ab_A.$$" 2>/dev/null || : >/tmp/ab_A.$$
    tmpA=$(ls "${TMPDIR:-/tmp}/ab_A.$$" 2>/dev/null || printf '/tmp/ab_A.%s' "$$")
    : >"${TMPDIR:-/tmp}/ab_B.$$" 2>/dev/null || : >/tmp/ab_B.$$
    tmpB=$(ls "${TMPDIR:-/tmp}/ab_B.$$" 2>/dev/null || printf '/tmp/ab_B.%s' "$$")
    failA=0
    failB=0
    r=0
    while [ "$r" -lt "$rounds" ]; do
        if times_bin "$binA" "$file"; then
            printf '%s\n' "$elapsed_ms" >>"$tmpA"
        else
            failA=$((failA + 1))
        fi
        if times_bin "$binB" "$file"; then
            printf '%s\n' "$elapsed_ms" >>"$tmpB"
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
    if [ -z "$ma" ] || [ -z "$mb" ]; then
        printf '%-12s %10s %10s %8s\n' "$name" "${ma:--}" "${mb:--}" RUNFAIL
    else
        delta=$((100 * (mb - ma) / ma))
        printf '%-12s %10s %10s %7s%%\n' "$name" "$ma" "$mb" "$delta"
    fi
    rm -f "$tmpA" "$tmpB"
done

# A silently green run over a side that never answered would read as a
# clean A/B; the exit status carries the failures the medians excluded.
if [ "$failed_kernels" -gt 0 ]; then
    echo "ab: $failed_kernels kernel(s) had failed runs" >&2
    exit 1
fi
