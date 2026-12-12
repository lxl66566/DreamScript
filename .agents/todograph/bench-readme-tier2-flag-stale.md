---
id: bench-readme-tier2-flag-stale
description: "benchmarks/README.md still says the CLI cannot arm tier 2; ds run/test/repl/dev accept --tier2 today (ds build does not). Review finding #25"
status: done
priority: 3
type: task
tags: [docs]
created_at: 2026-12-10T20:32:06.276748702Z
updated_at: 2026-12-10T20:33:01.591903728Z
done_at: 2026-12-10T20:33:01.591903728Z
---
Review finding #25 (verified): `benchmarks/README.md` still says the CLI cannot arm tier 2, but `ds run`, `ds test`, `ds repl`, and `ds dev` accept `--tier2` today (`ds build` does not expose it); the flag is read at module install and tier-2 startup adds about 1 ms on hello.ds (review section 4.3). One-line docs fix; tier-2 facts live on tier2-entry-osr-plan. Carded by the register intake because the intake lane was restricted to todograph files and could not edit the README itself. P3.
