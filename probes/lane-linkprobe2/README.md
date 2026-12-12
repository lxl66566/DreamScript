# Link probe round r2 (lane-linkprobe2, 2026-12-10)

The second link-layer probe round: the five families the r1 round left unprobed, each a minimal two-package probe (producer + consumer) over a private `DS_CACHE`. Probes are sources only; the registry probe builds its registry at run time (the commands below). Every observed line below was captured on linux x86_64 with the worktree's own `ds` build; re-running should reproduce them on any host whose target spelling matches the conditional rows it exercises.

## Layout

`r2a-registry-git/` — `$DS_REGISTRY` fills: producer `@regkit` 1.0.0 (`pub fn badge`), consumer `app` pinning it inline (`[deps] @regkit = { ver, hash }`, no path). The pinned hash is the deterministic bundle identity of the committed producer sources; `ds save` reproduces it byte for byte.

`r2b-conditional-rows/` — conditional import rows: `app-select` binds true `os`/`arch` rows, `app-out` drops a false row on this host, `app-badkey` and `app-badword` refuse DS4024.

`r2c-pubpkg/` — `pub(pkg)` crossing: `app-ok` uses only `pub` members, `app-reach` reaches for a `pub(pkg)` member, `app-repub` re-exports one, `app-badmod` spells `pub(pkg)` on an import row.

`r2d-named-impl/` — named impl selections crossing: producer carries an unnamed and a named (`as compact`) impl over one head; `app-ok` answers both spellings, `app-fancy` selects a name no impl carries.

`r2e-generic-head/` — generic impl heads crossing: producer declares a bodiless generic `wrap[t]` with a generic impl; `app-link` asks for the type across the link, `app-local` is the control (linked trait over a local generic head).

## Commands

```
ds=.../target/debug/ds            # your build
W=probes/lane-linkprobe2
C=$(mktemp -d)                    # private cache

# r2a: build the registry, then fill from it
DS_CACHE=$C/save $ds save $W/r2a-registry-git/regkit
H=$(ls $C/save/pkg | sed 's/.pkg//')          # blake3:64a584c3e07dd3586fa85ce45ea4eeda
mkdir -p $C/reg/index $C/reg/pkg
cp $C/save/pkg/$H.pkg $C/reg/pkg/
printf '1.0.0 blake3:%s\n' $H > $C/reg/index/@regkit
DS_CACHE=$C/loc DS_REGISTRY=$C/reg $ds run $W/r2a-registry-git/app/main.ds       # local index
git -C $C/reg init -q . && git -C $C/reg add -A && git -C $C/reg -c user.email=p@p -c user.name=p commit -qm snap
DS_CACHE=$C/git DS_REGISTRY=file://$C/reg $ds run $W/r2a-registry-git/app/main.ds  # git remote fill
DS_CACHE=$C/git DS_REGISTRY=file://$C/reg $ds run $W/r2a-registry-git/app/main.ds  # warm replay

# r2b..r2e: path-dep consumers, cold and warm
DS_CACHE=$C/b $ds run $W/r2b-conditional-rows/app-select/main.ds   # run twice: warm replay
DS_CACHE=$C/b $ds run $W/r2b-conditional-rows/app-out/main.ds
DS_CACHE=$C/b $ds run $W/r2b-conditional-rows/app-badkey/main.ds
DS_CACHE=$C/b $ds run $W/r2b-conditional-rows/app-badword/main.ds
DS_CACHE=$C/c $ds run $W/r2c-pubpkg/app-ok/main.ds
DS_CACHE=$C/c $ds run $W/r2c-pubpkg/app-reach/main.ds
DS_CACHE=$C/c $ds run $W/r2c-pubpkg/app-repub/main.ds
DS_CACHE=$C/c $ds run $W/r2c-pubpkg/app-badmod/main.ds
DS_CACHE=$C/d $ds run $W/r2d-named-impl/app-ok/main.ds             # run twice: warm replay
DS_CACHE=$C/d $ds run $W/r2d-named-impl/app-fancy/main.ds
DS_CACHE=$C/e $ds run $W/r2e-generic-head/app-link/main.ds
DS_CACHE=$C/e $ds run $W/r2e-generic-head/app-local/main.ds
```

## Observed ledger (machine-made, 2026-12-10)

Registry git-remote fills — clean. The `file://` snapshot clone fills a cold store (`reg#7`, verified bundle installs under `pkg/<hash>.pkg`), the local index answers identically (control), and the warm replay answers from the installed store. The git client serves the committed HEAD snapshot: a working-tree row edit without a commit serves the stale row (probe note, not a finding — publishing a row means committing it). Refusal shapes: no `$DS_REGISTRY` names the demand plus the `ds save`/`$DS_REGISTRY` hint; a remote with no `index` segment refuses naming the URL; an unreachable remote refuses with git's own words; an unoffered version names the highest offered; an unknown name is the provider taxonomy; a manifest pin disagreeing with the row's served content refuses naming both hashes (`regapp` pinned content 000...0, but 64a5... arrived).

Conditional import rows — clean. True rows (`os == "linux"`, `arch == "x86_64"` on this host) bind and run; a false row leaves the import out on that target so hard that a selection naming a member the producer does not even have stays silent (`app-out` runs `row-out` green); warm replay replays identically; an unknown key (`flavor`) and a non-lowercase word (`"Linux"`) both refuse DS4024 naming the offending token.

pub(pkg) crossing — clean. The `pub(pkg)` member never enters the interface: the consumer's plain selection refuses DS4018 (`inner` is `pub(pkg)` or private in its package; only `pub` names export) with both spans, the consumer's declaration and the producer's declaration; a `pub import` re-export of the same name hits the same DS4018 (over-reach through the re-export door included); `pub(pkg)` on an import row itself refuses DS4020 (`pub(pkg)` names no package-level definition here); the `pub` neighbor answers across the link (`app-ok` prints 43).

Named impl selections — clean. The named row crosses with its name: the plain call answers the unnamed impl (`plain:q`), `as compact` answers the named instance (`compact:q`), warm replay replays both, and a selection naming no serving impl refuses DS2051 whose note lists the crossed vocabulary (`the named impls of the trait: as compact`).

Generic impl heads crossing — current behavior verified, the crossing itself unreachable by design. A generic type cannot bind across packages at all: the consumer's selection of the bodiless generic `wrap[t]` refuses DS4021 (a cross-package type's layout and tag rows are the artifact round's link facts) before any impl question can arise, and the impl-fact walk skips generic impls (`ImplFact` carries no row), consistent with r1's note; a generic struct with a variable-typed field is not even declarable (DS2001, the field does not solve). The reachable generic story is green: a consumer's own generic impl over a local part-less head against a linked trait runs (`app-local` prints mine). No card: the DS4021 gate is the designed unbindable-shape refusal, not a gap.

Adjacent finding carded (link-bareless-struct-impl-ds4009): an impl over a brace-less bodiless struct (`pub struct bare_tag`, no braces) checks clean everywhere — producer and consumers — but refuses DS4009 at lowering, the producer's own run included; the brace-less form seeds tag tables but carries no value layout, while the checker still admits construction (`bare_tag { }`) and dispatch over it.
