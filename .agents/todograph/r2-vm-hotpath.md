---
id: r2-vm-hotpath
description: V1 the dynamic-call face rebuilds SiteFacts per call; V2 every native call clones the native table; V3/V4 residual
status: open
priority: 2
type: task
tags: [review-2026-12-01, perf, vm]
created_at: 2026-11-30T21:41:43.925681407Z
updated_at: 2026-11-30T21:41:43.925681407Z
---
Review 2026-12-01 items V1/V2 (+V3/V4 residual). V1: execute.rs:2097/2219/2505 + vm/call.rs:78-95 rebuild SiteFacts per dynamic call and allocate a fresh Arc<[RawStagedWord]> whenever the caller args carry Raw words; the static CALL/CALLT arms already hang facts on CallSite (vm/site.rs:93-108) - extend that to the dynamic face. V2: vm/value.rs:42-46 + vm/site.rs:426 Arc-clone the whole native table per call; install-time dispatch means a &'static or cached handle works. V3/V4 are maintenance-only. Gate on the fib/call-dense kernel before/after with the shared lock; a win under noise should not land on vibes.
