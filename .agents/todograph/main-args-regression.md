---
id: main-args-regression
description: "ds-cli dev_hot argv trio fails on bare main: a rejected reload round emits no stderr, the dev loop keeps the installed version; from 205c38a9"
status: open
priority: 2
type: task
tags: [regression]
created_at: 2026-12-12T05:21:44.669358954Z
updated_at: 2026-12-12T05:21:44.706223295Z
---
Main regression introduced by 205c38a9 (feat(std): the @std args face), bisected on bare main by lane-fnparam on 2026-12-12.

Failing tests (pass at d9d5f1c7, fail at 205c38a9, machine-verified):
- ds-cli::dev_hot a_package_root_dev_session_hot_swaps_on_a_member_edit
- ds-cli::dev_hot a_package_root_sibling_edit_hot_reloads
- ds-cli::dev_hot an_argv_entry_survives_a_reload_reading_the_process_arguments

Evidence: err() panics "no stderr line within 90s" - the rejected reload round emits no diagnostic. Manual repro: dev app.ds --args 21, then write fn broken { - stderr stays silent on the rejected round while the loop keeps serving the installed version.

Next slice: fix the dev session's diagnostic emission on a rejected argv-carrying reload round in ds-cli.
