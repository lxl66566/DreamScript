#!/bin/sh
# Cross-language kernel runner. Modes:
#   run.sh check [kernel...]   run every kernel on every available interpreter,
#                              compare the final `result:` line against the
#                              kernel's .golden; exit nonzero on any mismatch.
#   run.sh bench [kernel...]   wall-clock each run once and print a table.
#                              Numbers are meaningful only under an exclusive
#                              flock with the machine otherwise idle (see
#                              README.md).
#   run.sh bench --json [...]  one JSON object per row instead of the table,
#                              meta line first (date, the tree's commit, the ds
#                              build digest, plus the interpreter versions), so a
#                              saved file is self-describing.
# The ds interpreter is the release CLI: build it first with
#   cargo build -p ds-cli --release
# and point DS_BIN at the binary when it is not at <repo>/target/release/ds.
# The C column mirrors each kernel with a hand-written C11 peer
# (kernels/<name>.c), compiled once per invocation to a private temp
# dir with cc/gcc/clang (whichever exists first); a machine without a
# C compiler SKIPs the column exactly like a missing interpreter.
# Every ds invocation forces the cold path (`--no-cache`): the suite
# measured the full pipeline before the script-mode dsmod cache existed,
# the numbers stay comparable, and no run inherits or writes a user
# cache directory.

set -u

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
kdir="$here/kernels"

# Per-invocation timeout guard: `timeout` when the platform has it
# (GNU coreutils ships it on the Linux runners and Git-for-Windows),
# else a passthrough — a hung interpreter then fails the invocation
# itself instead of wedging a check or bench round. `-k` follows the
# SIGTERM with a SIGKILL grace, since a parked ds interpreter outlives
# SIGTERM and would otherwise hold the round open forever.
TIMEOUT_SECS=600
TIMEOUT_GRACE_SECS=10
if command -v timeout >/dev/null 2>&1; then
    TIMEOUT() { timeout -k "$TIMEOUT_GRACE_SECS" "$TIMEOUT_SECS" "$@"; }
else
    TIMEOUT() { "$@"; }
fi

# ---- interpreters ------------------------------------------------------------

# The release ds binary: DS_BIN wins, else the repo's target dir
# (release/ds.exe on Windows, release/ds elsewhere).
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
# One python slot: python3 first (the usual spelling on Linux), then python.
python_bin=""
for candidate in python3 python; do
    if command -v "$candidate" >/dev/null 2>&1; then
        python_bin=$candidate
        break
    fi
done

lua_bin=""
for candidate in lua lua5.4 lua5.3; do
    if command -v "$candidate" >/dev/null 2>&1; then
        lua_bin=$candidate
        break
    fi
done

node_bin=""
command -v node >/dev/null 2>&1 && node_bin=node

# ---- C baseline -------------------------------------------------------------

# cc, gcc, or clang — whichever exists first. The compiled kernels land
# in a private per-invocation temp dir (never inside the repo).
c_bin=""
for candidate in cc gcc clang; do
    if command -v "$candidate" >/dev/null 2>&1; then
        c_bin=$candidate
        break
    fi
done
c_flags="-O2 -std=c11 -Wall"
# Windows executables need the .exe suffix; POSIX platforms need none.
cexe=""
case $(uname 2>/dev/null) in
*MINGW* | *MSYS*) cexe=".exe" ;;
esac
cdir=""
c_made=""
if [ -n "$c_bin" ]; then
    # mktemp -d honors TMPDIR; a missing mktemp falls back to a per-pid dir
    cdir=$(mktemp -d 2>/dev/null) || cdir=""
    if [ -z "$cdir" ]; then
        cdir="${TMPDIR:-/tmp}/dsbench-c.$$"
        mkdir "$cdir" 2>/dev/null || c_bin=""
    fi
fi

# Compiles one kernel's .c into the private dir. nursery adds -pthread
# (its fiber mirror spawns threads).
compile_c() {
    name=$1
    extra=""
    [ "$name" = nursery ] && extra="-pthread"
    # shellcheck disable=SC2086
    if TIMEOUT "$c_bin" $c_flags $extra -o "$cdir/$name$cexe" "$kdir/$name.c" >/dev/null 2>&1; then
        c_made="$c_made $name"
        return 0
    fi
    return 1
}

# Binaries are removed by name (no recursive delete); the emptied dir is
# dropped on every path out of the script.
c_cleanup() {
    for name in $c_made; do
        rm -f "$cdir/$name$cexe"
    done
    [ -n "$cdir" ] && rmdir "$cdir" 2>/dev/null
    return 0
}

# ---- cleanup -----------------------------------------------------------------

# The check log and the elapsed-time stamp the timed child writes; one pair
# per invocation, truncated per run.
log=$(mktemp 2>/dev/null) || log="${TMPDIR:-/tmp}/ds-run-log.$$"
nstmp=$(mktemp 2>/dev/null) || nstmp="${TMPDIR:-/tmp}/ds-run-ns.$$"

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
    c_cleanup
    rm -f "$log" "$nstmp"
}

# A trap cannot fire while the shell waits on a foreground command, so every
# interpreter run rides `wait`; the trap ends the subtree and exits.
interrupted() {
    kill_tree
    exit "$1"
}
trap cleanup EXIT
trap 'interrupted 130' INT
trap 'interrupted 143' TERM

# Runs one interpreter on one kernel file; kernel stdout flows through.
run_kernel() {
    interp=$1
    file=$2
    case $interp in
    # the answer switch keeps the ds face's stdout shape aligned with
    # the peers: the kernel prints its own final `result:` line, and an
    # echoed non-unit answer would only add an unextracted line
    ds) TIMEOUT "$ds_bin" run --no-cache --print-result "$file" ;;
    python) TIMEOUT "$python_bin" "$file" ;;
    lua) TIMEOUT "$lua_bin" "$file" ;;
    node) TIMEOUT "$node_bin" "$file" ;;
    # the binary path, already compiled by compile_c
    c) TIMEOUT "$file" ;;
    esac
}

kernel_file() {
    case $2 in
    ds) printf '%s/%s.ds' "$kdir" "$1" ;;
    python) printf '%s/%s.py' "$kdir" "$1" ;;
    lua) printf '%s/%s.lua' "$kdir" "$1" ;;
    node) printf '%s/%s.mjs' "$kdir" "$1" ;;
    c) printf '%s/%s%s' "$cdir" "$1" "$cexe" ;;
    esac
}

# Runs one interpreter on one kernel file with stdout and stderr into $3 and
# the elapsed nanoseconds into `elapsed_ns`. Both clocks read inside the
# child, so the fork that makes the run killable by pid stays out of the
# measured window.
elapsed_ns=""
run_timed() {
    (
        t0=$(date +%s%N)
        run_kernel "$1" "$2" >"$3" 2>&1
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

# ---- arguments ---------------------------------------------------------------

mode=${1:-}
[ $# -gt 0 ] && shift
# --json is a flag, never a kernel name; it is filtered from the
# selection and only bench answers it.
json=0
selected=""
for arg in "$@"; do
    if [ "$arg" = "--json" ]; then
        json=1
    else
        selected="$selected $arg"
    fi
done
selected=${selected# }

all_kernels=$(ls "$kdir"/*.ds 2>/dev/null | sed 's|.*/||; s|\.ds$||' | sort)
if [ -z "$all_kernels" ]; then
    echo "run.sh: no kernels under $kdir" >&2
    exit 1
fi

if [ "$mode" != check ] && [ "$mode" != bench ]; then
    echo "usage: run.sh check|bench [--json] [kernel...]" >&2
    echo "  kernels:$all_kernels" | tr '\n' ' ' >&2
    echo >&2
    exit 2
fi

if [ "$json" = 1 ] && [ "$mode" != bench ]; then
    echo "run.sh: --json applies to bench only" >&2
    exit 2
fi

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

if [ -z "$kernels" ]; then
    echo "run.sh: no kernel matches:$selected" >&2
    exit 2
fi

# The ds interpreter is the suite's subject, not a peer: a missing binary
# fails the run (the peer languages still SKIP — only ds is required). A
# silent SKIP here would leave every ds kernel unmeasured with the run
# still green.
if [ -z "$ds_bin" ]; then
    if [ -n "${DS_BIN:-}" ]; then
        echo "run.sh: DS_BIN is not an executable file: $DS_BIN" >&2
    else
        echo "run.sh: no ds binary (set DS_BIN or build: cargo build -p ds-cli --release)" >&2
    fi
    exit 1
fi

# ---- check -------------------------------------------------------------------

if [ "$mode" = check ]; then
    failures=0
    for name in $kernels; do
        golden=$(sed -n 's/\r$//;1p' "$kdir/$name.golden" 2>/dev/null)
        if [ -z "$golden" ]; then
            echo "FAIL $name: missing $name.golden"
            failures=$((failures + 1))
            continue
        fi
        for interp in ds c python lua node; do
            eval "bin=\$${interp}_bin"
            if [ -z "$bin" ]; then
                if [ "$interp" = c ]; then
                    echo "SKIP $name c: C compiler not found"
                else
                    echo "SKIP $name $interp: interpreter not found"
                fi
                continue
            fi
            file=$(kernel_file "$name" "$interp")
            if [ "$interp" = c ] && ! compile_c "$name"; then
                echo "FAIL $name c: compile failed"
                failures=$((failures + 1))
                continue
            fi
            # The kernel's own exit status survives the filter pipeline
            # only through a file: `$?` after a pipe is the last stage's,
            # so a crashing interpreter with a `result:` line on stdout
            # would read green through sed | grep | tail.
            : >"$log"
            run_timed "$interp" "$file" "$log"
            status=$?
            out=$(sed 's/\r$//' "$log" | grep '^result:' | tail -n 1)
            if [ "$status" -ne 0 ]; then
                echo "FAIL $name $interp: interpreter exited $status"
                failures=$((failures + 1))
            elif [ -z "$out" ]; then
                echo "FAIL $name $interp: no \`result:\` line on stdout (did the kernel run?)"
                failures=$((failures + 1))
            elif [ "$out" != "$golden" ]; then
                echo "FAIL $name $interp: expected [$golden] got [$out]"
                failures=$((failures + 1))
            else
                echo "OK   $name $interp: $out"
            fi
        done
    done
    if [ "$failures" -gt 0 ]; then
        echo "check: $failures failure(s)"
        exit 1
    fi
    echo "check: all green"
    exit 0
fi

# ---- bench -------------------------------------------------------------------
# Wall-clock one run per kernel and interpreter (stdout discarded). Repeat the
# invocation under an exclusive flock for stable numbers. --json answers one
# object per row with a meta line first, so a saved file carries its own
# environment (date, the tree's commit, and the interpreter versions in play).

# The subject's identity. `ds --version` prints the build digest the dsmod
# header and the script-cache key fold as `build=<digest>`, and the hidden
# `ds build-id <root>` re-folds that same digest over the tree's current bytes.
# A `target/release/ds` left over from an older build, lifted from another
# worktree, or restored from a build cache times code this tree does not carry
# and reads as a phantom delta against every committed table, so the two must
# agree before a row is timed. The digest folds the bytecode crates beside the
# lock and the run path, so a rebuild that only moves ds-vm stays
# indistinguishable here. `check` reads correctness, never timing, so it
# neither records nor refuses.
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
    echo "run.sh: $ds_bin reports no build identity (a packaged build); rebuild it from this tree (cargo build -p ds-cli --release) instead of timing another tree's code" >&2
    exit 1
fi
fresh_build=$(ds_fresh "$ds_bin" "$repo")
if [ "$ds_build" != "$fresh_build" ]; then
    echo "run.sh: $ds_bin carries build $ds_build, but $repo folds to ${fresh_build:-nothing}; it is not $ds_commit's build, rebuild it (cargo build -p ds-cli --release) instead of timing another tree's code" >&2
    exit 1
fi

# `date +%s%N` prints nanoseconds on GNU date only; BSD date answers
# seconds plus a literal `N`. These numbers gate M8/M9 perf records, so
# a non-digit answer refuses loudly instead of timing on a broken scale
# (the portable fallback would be `date +%s` whole seconds).
probe=$(date +%s%N)
case $probe in
'' | *[!0-9]*)
    echo "run.sh: \`date +%s%N\` answered [$probe] — this date has no nanoseconds (BSD); the bench needs GNU date, or a rework over the \`date +%s\` fallback" >&2
    exit 1
    ;;
esac

if [ "$json" = 1 ]; then
    lua_ver=""
    [ -n "$lua_bin" ] && lua_ver=$($lua_bin -v 2>&1 | head -n 1)
    c_meta="absent"
    [ -n "$c_bin" ] && c_meta="$($c_bin --version 2>&1 | head -n 1) flags:$c_flags (nursery adds -pthread)"
    printf '{"meta":{"date":"%s","git":"%s","ds":"%s","ds_build":"%s","ds_path":"%s","python":"%s","lua":"%s","node":"%s","c":"%s"}}\n' \
        "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$ds_commit" "$($ds_bin --version 2>&1)" \
        "$ds_build" "$ds_bin" \
        "$([ -n "$python_bin" ] && $python_bin --version 2>&1)" \
        "$lua_ver" \
        "$([ -n "$node_bin" ] && $node_bin --version 2>&1)" \
        "$c_meta"
else
    printf '# ds: %s (%s) git=%s\n' "$ds_bin" "$(TIMEOUT "$ds_bin" --version 2>&1)" "$ds_commit"
    printf '%-12s %-8s %10s\n' KERNEL INTERP MS
fi
failures=0
for name in $kernels; do
    for interp in ds c python lua node; do
        eval "bin=\$${interp}_bin"
        if [ -z "$bin" ]; then
            if [ "$json" = 1 ]; then
                printf '{"kernel":"%s","interp":"%s","skip":true}\n' "$name" "$interp"
            else
                printf '%-12s %-8s %10s\n' "$name" "$interp" SKIP
            fi
            continue
        fi
        file=$(kernel_file "$name" "$interp")
        if [ "$interp" = c ] && ! compile_c "$name"; then
            failures=$((failures + 1))
            if [ "$json" = 1 ]; then
                printf '{"kernel":"%s","interp":"c","compile_failed":true}\n' "$name"
            else
                printf '%-12s %-8s %10s\n' "$name" "$interp" 'FAIL(cmp)'
            fi
            continue
        fi
        run_timed "$interp" "$file" /dev/null
        status=$?
        if [ "$status" -ne 0 ]; then
            failures=$((failures + 1))
            if [ "$json" = 1 ]; then
                printf '{"kernel":"%s","interp":"%s","exit":%d}\n' "$name" "$interp" "$status"
            else
                printf '%-12s %-8s %10s\n' "$name" "$interp" "FAIL($status)"
            fi
        elif [ "$json" = 1 ]; then
            printf '{"kernel":"%s","interp":"%s","ms":%d}\n' "$name" "$interp" $((elapsed_ns / 1000000))
        else
            printf '%-12s %-8s %10d\n' "$name" "$interp" $((elapsed_ns / 1000000))
        fi
    done
done
# A failed cell is no timing: the row names it, and the invocation carries
# the failure like `check` does, so a saved campaign cannot read green off a
# run that died.
if [ "$failures" -gt 0 ]; then
    echo "bench: $failures failed cell(s)" >&2
    exit 1
fi
