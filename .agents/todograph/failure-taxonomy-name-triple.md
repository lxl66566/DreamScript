---
id: failure-taxonomy-name-triple
description: The ambient failure taxonomy's four tag names are spelled in three checker sites; the list needs one shared row or the ?-split, the boundary and map_err drift
status: done
priority: 2
type: task
tags: [check, parked]
assignee: lane-r1-gatefix
created_at: 2026-12-04T22:58:33.426729319Z
updated_at: 2026-12-04T23:23:59.208619305Z
done_at: 2026-12-04T23:23:59.208619305Z
---
The four ambient failure tag names (io_err, net_err, parse_err, utf8_err) are independently spelled in three places inside ds-check, and the three reads must stay in lockstep or the same source program answers differently at each site.

Evidence:
- crates/ds-check/src/type_of/lambda.rs:32 — `script_boundary_return` unions the four names into the script boundary's return type.
- crates/ds-check/src/type_of/call/select/extraction.rs:30 — `failure_face` resolves the four names for the unannotated `map_err` handler's face.
- crates/ds-check/src/type_of/place/propagate.rs:66 — `try_expr`'s leak guard matches the four names in a `matches!` arm over atom names (a different shape of the same predicate: atom name equality, not a `lookup_type` resolution).

The three disagree in reachability too: lambda.rs and extraction.rs resolve through the type namespace (a script shadowing a name reads as a written annotation), while propagate.rs matches raw atom names, so a taxonomy tag that fails resolution at one site still drives the leak guard by name.

Fix shape: one shared `pub(in crate::type_of)` constant (the four-name slice) beside the taxonomy's declaration site, the three call sites reading it; propagate.rs's match can test `FAILURE_TAXONOMY.contains(&d.name.as_str())`. Small, mechanical, and it removes the only place the taxonomy's membership is a string literal instead of the shared row.

## Ruled (2026-12-05, machine, coordinator)

The four ambient failure tag names resolve through one shared row keyed by the type namespace; the raw atom-name match site joins it. One spelling of truth, the namespace as its single source.## Landed (2026-12-05, machine, lane-r1-gatefix)

`FAILURE_TAXONOMY` (crates/ds-check/src/type_of/mod.rs) is the one row of the four ambient failure tag names, `pub(in crate::type_of)`; the script boundary's return union (lambda.rs), the unannotated `map_err` handler's face (call/select/extraction.rs), and the `?` leak guard (place/propagate.rs, now `FAILURE_TAXONOMY.contains(&d.name.as_str())`) all read it, and a type_of-wide grep finds no other raw spelling of the four names. The propagate site's membership answers unchanged — the existing DS2008 leak-guard pins (type_of.rs, ds-cli goldens) and the union/extraction suites stay green (655/655 ds-check, 22/22 ds-cli check).
