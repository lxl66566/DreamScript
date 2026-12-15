---
id: main-args-regression
description: "ds-cli dev_hot argv trio fails on bare main: a rejected reload round emits no stderr, the dev loop keeps the installed version; from 205c38a9"
status: done
priority: 2
type: task
tags: [regression]
assignee: r15regress
created_at: 2026-12-12T05:21:44.669358954Z
updated_at: 2026-12-12T19:55:30.557220508Z
done_at: 2026-12-12T19:55:30.557220508Z
---
Main regression introduced by 205c38a9 (feat(std): the @std args face), bisected on bare main by lane-fnparam on 2026-12-12.

Failing tests (pass at d9d5f1c7, fail at 205c38a9, machine-verified):
- ds-cli::dev_hot a_package_root_dev_session_hot_swaps_on_a_member_edit
- ds-cli::dev_hot a_package_root_sibling_edit_hot_reloads
- ds-cli::dev_hot an_argv_entry_survives_a_reload_reading_the_process_arguments

Evidence: err() panics "no stderr line within 90s" - the rejected reload round emits no diagnostic. Manual repro: dev app.ds --args 21, then write fn broken { - stderr stays silent on the rejected round while the loop keeps serving the installed version.

Next slice: fix the dev session's diagnostic emission on a rejected argv-carrying reload round in ds-cli.

2026-12-13 (r15regress, resolved): The next-slice guess was wrong — the dev session's diagnostic emission is intact. Root cause: 205c38a9 added allow_hyphen_values to the num_args=0.. `--args` arg on ds run and ds dev, and a greedy range with allow_hyphen_values swallows every later word, so the tests' `--args 21 --hot --poll-ms N` landed `--hot`/`--poll-ms` in the program's argv: the session ran without the hot loop, so no reload round (rejected or otherwise) ever happened and stderr stayed silent while the installed version ran on. Fix (98693228 on lane/r15-regress): Dev::launch now rides the staged argv last (after --hot/--poll-ms), the three args-carrying dev_hot call sites stage through it, and both --args seams document that every word after --args joins the program's argv (stage --args last). Evidence: nextest -p ds-cli binary(dev_hot) 22/22 pass, plus binary(args_face) + binary(doc) + binary(run) 30/30.
