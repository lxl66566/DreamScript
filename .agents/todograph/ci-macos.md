---
id: ci-macos
description: Add the macOS leg to the CI test matrix so the release-built platforms are tested, not only built
status: open
priority: 2
type: task
tags: [M9, S, sequenced]
created_at: 2026-11-29T12:15:54.616202146Z
updated_at: 2026-11-29T12:15:54.616202146Z
---
Stage-0 scope from the 2026-11-27 review: the CI test matrix (`.github/workflows/ci.yml`) runs ubuntu-latest and windows-latest while `release.yml` builds but never tests macOS. Add the macos-latest leg to the test matrix, honoring the shared job-count discipline (nextest -j caps on runners). The platform seam answers no epoll on macOS, so the floor is the blocking natives and `--threadpool-bridge` the parity route: the net, time and bridge suites must pass on the floor alone, and any test that needs a driver passes `None` through the install seam. Acceptance: a green macOS leg beside the existing two, with no Linux-only assumption surviving in the suites.