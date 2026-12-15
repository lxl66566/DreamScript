#!/bin/sh
# Tier-1 vs tier-2 kernel wall sweep: the re-measure plan protocol as one command.
#   sweep.sh [--kernels "a b"] [--rounds N] [--profile dev|release]
#            [--json] [--out FILE] [--lock PATH] [--dry-run]
# Per kernel, N interleaved rounds (tier 1 then tier 2 per round), every run
#   ds run [--tier2] --no-cache --print-result <kernel.ds>
# timed whole-process, medians over the rounds. A kernel's wall row exists
# only if every run of every round (both tiers) exits 0, its final
# `result:` line equals the committed .golden, and every run's stdout bytes
# are identical; otherwise the row prints WALL-INVALID(<detail>) and the
# invocation exits nonzero — no wall number is ever recorded off a diverging
# or failing run. The summary answers the t1/t2 medians in milliseconds, the
# t1/t2 speedup, and the digest verdict.
# Protocol provenance: the tier2-entry-osr-plan re-measure plan (3 interleaved
# rounds, --no-cache, an exclusive flock for the whole invocation, the
# dev-profile dev-host precedent with release behind the flag), the shape the
# first per-kernel tier-2 wallclock record rode. Run it in an idle window
# after a tier-2 face lands; read the digest column before the walls — a
# dev-host band under concurrent load is provisional.
# The whole invocation holds `flock -x` on one lock file (default
# /tmp/ds-tier2-sweep.lock, --lock renames it): one holder, every other
# holder queues, so concurrent sweeps serialize instead of interleaving.
# A host without flock warns and records lock=none. Every run rides the same
# timeout guard and signal traps as run.sh/ab.sh. --dry-run prints every
# command the invocation would execute and acquires nothing, runs nothing.

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
kdir="$here/kernels"

# Per-invocation timeout guard: `timeout` when the platform has it,
# else a passthrough — a hung interpreter then fails the invocation
# itself instead of wedging a sweep round. `-k` follows the SIGTERM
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
# seconds plus a literal `N`. These walls gate the re-measure plan, so
# a non-digit answer refuses loudly instead of timing on a broken scale.
probe=$(date +%s%N)
case $probe in
'' | *[!0-9]*)
    echo "sweep.sh: \`date +%s%N\` answered [$probe] — this date has no nanoseconds (BSD); the sweep needs GNU date, or a rework over the \`date +%s\` fallback" >&2
    exit 1
    ;;
esac

# The median of one integer-per-line sample file, in whole nanoseconds. An
# even count averages the middle pair; a .5 average prints with its
# fraction instead of truncating.
median_of() {
    sort -n | awk '{a[NR] = $1} END {if (NR) printf "%.1f", (NR % 2) ? a[(NR + 1) / 2] : (a[NR / 2] + a[NR / 2 + 1]) / 2}'
}

# ---- arguments ---------------------------------------------------------------

usage() {
    echo "usage: sweep.sh [--kernels \"a b\"] [--rounds N] [--profile dev|release] [--json] [--out FILE] [--lock PATH] [--dry-run]" >&2
}

rounds=3
profile=dev
json=0
dry=0
lock=${TMPDIR:-/tmp}/ds-tier2-sweep.lock
out=""
sel=""
while [ $# -gt 0 ]; do
    case $1 in
    --kernels)
        [ $# -ge 2 ] || {
            echo "sweep.sh: --kernels needs a value" >&2
            exit 2
        }
        sel=$2
        shift
        ;;
    --rounds)
        [ $# -ge 2 ] || {
            echo "sweep.sh: --rounds needs a value" >&2
            exit 2
        }
        rounds=$2
        shift
        ;;
    --profile)
        [ $# -ge 2 ] || {
            echo "sweep.sh: --profile needs a value" >&2
            exit 2
        }
        profile=$2
        shift
        ;;
    --json) json=1 ;;
    --out)
        [ $# -ge 2 ] || {
            echo "sweep.sh: --out needs a value" >&2
            exit 2
        }
        out=$2
        shift
        ;;
    --lock)
        [ $# -ge 2 ] || {
            echo "sweep.sh: --lock needs a value" >&2
            exit 2
        }
        lock=$2
        shift
        ;;
    --dry-run) dry=1 ;;
    --help | -h)
        usage
        exit 0
        ;;
    *)
        echo "sweep.sh: unknown argument: $1" >&2
        usage
        exit 2
        ;;
    esac
    shift
done

case $rounds in
'' | *[!0-9]*)
    echo "sweep.sh: rounds must be a positive integer, got [$rounds]" >&2
    exit 2
    ;;
esac
[ "$rounds" -gt 0 ] || {
    echo "sweep.sh: rounds must be a positive integer, got [$rounds]" >&2
    exit 2
}
case $profile in
dev | release) ;;
*)
    echo "sweep.sh: profile must be dev or release, got [$profile]" >&2
    exit 2
    ;;
esac

# ---- kernel selection --------------------------------------------------------

all_kernels=$(ls "$kdir"/*.ds 2>/dev/null | sed 's|.*/||; s|\.ds$||' | sort)
if [ -z "$all_kernels" ]; then
    echo "sweep.sh: no kernels under $kdir" >&2
    exit 1
fi

kernels=""
if [ -z "$sel" ]; then
    kernels=$all_kernels
else
    for want in $(printf '%s' "$sel" | tr ',' ' '); do
        keep=0
        for name in $all_kernels; do
            [ "$want" = "$name" ] && keep=1
        done
        if [ "$keep" = 1 ]; then
            case " $kernels " in
            *" $want "*) ;;
            *) kernels="$kernels $want" ;;
            esac
        else
            echo "sweep.sh: no kernel matches [$want]" >&2
            echo "  kernels:$all_kernels" | tr '\n' ' ' >&2
            echo >&2
            exit 2
        fi
    done
    kernels=${kernels# }
fi

# ---- the ds binary -----------------------------------------------------------
# Same subject rule as run.sh bench: the walls belong to one build, and the
# build must be this tree's (the baked digest must equal the tree's fresh
# fold), so a stale or foreign binary cannot answer rows for code the tree
# does not carry. --dry-run resolves the path textually, probes nothing, and
# runs nothing, so it answers even with no binary built.

dsname=ds
case $(uname 2>/dev/null) in
*MINGW* | *MSYS*) dsname=ds.exe ;;
esac
bindir=debug
[ "$profile" = release ] && bindir=release
default_bin="$here/../target/$bindir/$dsname"

ds_bin=""
if [ -n "${DS_BIN:-}" ]; then
    [ -f "$DS_BIN" ] && [ -x "$DS_BIN" ] && ds_bin=$DS_BIN
else
    [ -f "$default_bin" ] && [ -x "$default_bin" ] && ds_bin=$default_bin
fi

if [ "$dry" = 0 ] && [ -z "$ds_bin" ]; then
    if [ -n "${DS_BIN:-}" ]; then
        echo "sweep.sh: DS_BIN is not an executable file: $DS_BIN" >&2
    else
        echo "sweep.sh: no ds binary at $default_bin (set DS_BIN or build: cargo build -p ds-cli for the dev profile, cargo build -p ds-cli --release for release)" >&2
    fi
    exit 1
fi

# Every output line rides emit, so --out mirrors the whole stream (the meta
# line, the table, the JSON rows) into a file; empty --out prints only.
emit() {
    printf "$@"
    if [ -n "$out" ]; then
        printf "$@" >>"$out"
    fi
}

# A mirror file is one invocation's stream, not an append log: truncate it
# here so a rerun over the same path rewrites instead of mixing runs.
if [ -n "$out" ]; then
    : >"$out" 2>/dev/null || {
        echo "sweep.sh: cannot write --out $out" >&2
        exit 1
    }
fi

if [ "$dry" = 1 ]; then
    run_bin=$ds_bin
    [ -z "$run_bin" ] && run_bin="$default_bin (absent — build it before the real run)"
    emit '# sweep dry run: no lock taken, nothing executed\n'
    emit '# profile=%s rounds=%s lock=%s\n' "$profile" "$rounds" "$lock"
    emit '# kernels:%s\n' " $kernels"
    for name in $kernels; do
        file="$kdir/$name.ds"
        r=1
        while [ "$r" -le "$rounds" ]; do
            emit 'dry: %s run --no-cache --print-result %s # tier1 round %s\n' "$run_bin" "$file" "$r"
            emit 'dry: %s run --tier2 --no-cache --print-result %s # tier2 round %s\n' "$run_bin" "$file" "$r"
            r=$((r + 1))
        done
    done
    exit 0
fi

# The build-identity gate (run.sh bench's own spelling): a binary whose baked
# digest is not the one this tree folds now is not timed.
repo=$(CDPATH= cd -- "$here/.." && pwd)
ds_commit=$(git -C "$repo" rev-parse --short HEAD 2>/dev/null) || ds_commit=unknown
ds_baked() {
    TIMEOUT "$1" --version 2>/dev/null | sed -n 's/.* build=\([^ ]*\)$/\1/p'
}
ds_fresh() {
    TIMEOUT "$1" build-id "$2" 2>/dev/null
}
ds_build=$(ds_baked "$ds_bin")
if [ -z "$ds_build" ]; then
    echo "sweep.sh: $ds_bin reports no build identity (a packaged build); rebuild it from this tree instead of sweeping another tree's code" >&2
    exit 1
fi
fresh_build=$(ds_fresh "$ds_bin" "$repo")
if [ "$ds_build" != "$fresh_build" ]; then
    echo "sweep.sh: $ds_bin carries build $ds_build, but $repo folds to ${fresh_build:-nothing}; it is not $ds_commit's build, rebuild it (cargo build -p ds-cli) instead of sweeping another tree's code" >&2
    exit 1
fi

# ---- the exclusive lock ------------------------------------------------------
# The whole invocation holds flock -x on one fd: acquired before the first
# run, released at exit. A holder queues (the idle-window discipline), and a
# host without flock warns — the walls then carry lock=none in their record
# instead of silently reading as idle-machine numbers. The lock file is
# touched first: an `exec` redirection failure would kill the shell, where
# a touch failure refuses with the message.

lock_note=none
if command -v flock >/dev/null 2>&1; then
    if touch "$lock" && exec 9>"$lock" && flock -x 9; then
        lock_note=$lock
    else
        echo "sweep.sh: cannot take the exclusive lock $lock" >&2
        exit 1
    fi
else
    echo "sweep.sh: flock is absent — running without the exclusive lock; the walls are not idle-machine numbers (recorded as lock=none)" >&2
fi

# ---- per-run machinery -------------------------------------------------------

# Temp files live for the whole kernel loop; the signal traps remove them
# and end the timed subtree.
tmp1=$(mktemp 2>/dev/null) || tmp1="${TMPDIR:-/tmp}/sweep_t1.$$"
tmp2=$(mktemp 2>/dev/null) || tmp2="${TMPDIR:-/tmp}/sweep_t2.$$"
nstmp=$(mktemp 2>/dev/null) || nstmp="${TMPDIR:-/tmp}/sweep_ns.$$"
refout=$(mktemp 2>/dev/null) || refout="${TMPDIR:-/tmp}/sweep_ref.$$"
curout=$(mktemp 2>/dev/null) || curout="${TMPDIR:-/tmp}/sweep_cur.$$"
errlog=$(mktemp 2>/dev/null) || errlog="${TMPDIR:-/tmp}/sweep_err.$$"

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

sweep_cleanup() {
    rm -f "$tmp1" "$tmp2" "$nstmp" "$refout" "$curout" "$errlog"
}

interrupted() {
    kill_tree
    exit "$1"
}
trap sweep_cleanup EXIT
trap 'interrupted 130' INT
trap 'interrupted 143' TERM

# Times one run: stdout into $2, stderr into $errlog, the elapsed
# nanoseconds into the variable named by $1, the exit status as the return.
# $3 is the tier ask (empty for tier 1, --tier2 for tier 2). Both clocks
# read inside the child, so the fork that makes the run killable by pid
# stays out of the measured window.
run_one() {
    (
        t0=$(date +%s%N)
        TIMEOUT "$ds_bin" run $3 --no-cache --print-result "$2" >"$curout" 2>"$errlog"
        status=$?
        t1=$(date +%s%N)
        printf '%s\n' $((t1 - t0)) >"$nstmp"
        exit "$status"
    ) &
    child=$!
    wait "$child"
    status=$?
    child=""
    eval "$1=\$(cat \"$nstmp\" 2>/dev/null)"
    return "$status"
}

# The run's stderr as one shell-word-safe sentence for the invalid detail.
last_err() {
    tr '\n' ' ' <"$errlog" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//; s/"/'"'"'/g' |
        awk '{if (length($0) > 120) print substr($0, 1, 120); else print}'
}

# ---- the sweep ---------------------------------------------------------------

if [ "$json" = 1 ]; then
    emit '{"meta":{"date":"%s","git":"%s","ds":"%s","ds_build":"%s","ds_path":"%s","profile":"%s","rounds":%d,"lock":"%s"}}\n' \
        "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$ds_commit" "$(TIMEOUT "$ds_bin" --version 2>&1)" \
        "$ds_build" "$ds_bin" "$profile" "$rounds" "$lock_note"
else
    emit '# sweep: bin=%s profile=%s rounds=%s git=%s lock=%s\n' \
        "$ds_bin" "$profile" "$rounds" "$ds_commit" "$lock_note"
    emit '%-12s %10s %10s %8s  %s\n' KERNEL T1_MS T2_MS T2X DIGEST
fi

invalid_kernels=0
for name in $kernels; do
    golden=$(sed -n 's/\r$//;1p' "$kdir/$name.golden" 2>/dev/null)
    invalid=""
    if [ -z "$golden" ]; then
        invalid="missing $name.golden"
    fi
    file="$kdir/$name.ds"
    : >"$tmp1"
    : >"$tmp2"
    have_ref=0
    r=1
    while [ "$r" -le "$rounds" ] && [ -z "$invalid" ]; do
        for tier in 1 2; do
            if [ "$tier" = 1 ]; then
                tier_flags=""
            else
                tier_flags="--tier2"
            fi
            run_one "ns" "$file" "$tier_flags"
            status=$?
            if [ "$status" -ne 0 ]; then
                invalid="tier$tier round $r exited $status: $(last_err)"
                break
            fi
            line=$(sed 's/\r$//' "$curout" | grep '^result:' | tail -n 1)
            if [ -z "$line" ]; then
                invalid="tier$tier round $r printed no result line (did the kernel run?)"
                break
            fi
            if [ "$line" != "$golden" ]; then
                invalid="tier$tier round $r golden mismatch: expected [$golden] got [$line]"
                break
            fi
            if [ "$have_ref" = 0 ]; then
                cat "$curout" >"$refout"
                have_ref=1
            else
                if ! cmp -s "$refout" "$curout"; then
                    invalid="tier$tier round $r output differs from the earlier rounds (digest mismatch)"
                    break
                fi
            fi
            if [ "$tier" = 1 ]; then
                printf '%s\n' "$ns" >>"$tmp1"
            else
                printf '%s\n' "$ns" >>"$tmp2"
            fi
        done
        r=$((r + 1))
    done

    if [ -n "$invalid" ]; then
        invalid_kernels=$((invalid_kernels + 1))
        echo "sweep: $name: WALL-INVALID — $invalid" >&2
        if [ "$json" = 1 ]; then
            detail=$(printf '%s' "$invalid" | sed 's/\\/\\\\/g; s/"/\\"/g')
            emit '{"kernel":"%s","valid":false,"invalid":"%s"}\n' "$name" "$detail"
        else
            emit '%-12s %10s %10s %8s  %s\n' "$name" - - - "WALL-INVALID"
        fi
        continue
    fi

    m1=$(median_of <"$tmp1")
    m2=$(median_of <"$tmp2")
    t1_ms=$(awk -v ns="$m1" 'BEGIN {printf "%.1f", ns / 1e6}')
    t2_ms=$(awk -v ns="$m2" 'BEGIN {printf "%.1f", ns / 1e6}')
    t2x=$(awk -v a="$m1" -v b="$m2" 'BEGIN {if (b > 0) printf "%.2fx", a / b; else printf "-"}')
    if [ "$json" = 1 ]; then
        emit '{"kernel":"%s","valid":true,"t1_ms":%s,"t2_ms":%s,"t2x":"%s","digest":"eq","rounds":%d}\n' \
            "$name" "$t1_ms" "$t2_ms" "$t2x" "$rounds"
    else
        emit '%-12s %10s %10s %8s  %s\n' "$name" "$t1_ms" "$t2_ms" "$t2x" "eq"
    fi
done

# A silently green run over an invalid kernel would read as a clean sweep;
# the exit status carries every WALL-INVALID the table named.
if [ "$invalid_kernels" -gt 0 ]; then
    echo "sweep: $invalid_kernels kernel(s) WALL-INVALID" >&2
    exit 1
fi
echo "sweep: all green" >&2
exit 0
