---
id: r3-sigterm-observation
description: B14 SIGTERM never reaches a pure compute loop - timeout 60 still burns CPU for minutes; the shutdown event needs an observation point the drive loop checks
status: open
priority: 3
type: task
tags: [review-2026-12-01, vm, signal]
created_at: 2026-11-30T21:41:46.21950623Z
updated_at: 2026-11-30T21:41:46.21950623Z
---
Review 2026-12-01 item B14 (evidence: timeout 60 on a pure `for i in 0..=i64::MAX` loop burned CPU 4m06s until kill -9). The CLI turns SIGTERM into a shutdown event but no tier-1 observation point exists in pure compute. Design the minimal door: either the drive loop checks the stop flag per N iterations, or the signal handler parks a native seam. Needs a design-decisions ruling (C10 family from the prior round); do not grab the exclusive lock without a measurement need.
