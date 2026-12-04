---
id: release-dry-run
description: "The tagged tree is the one tree no gate builds: six of eight release triples are cross builds CI never compiles, and the failed v0.3.0 run is recorded nowhere"
status: open
priority: 1
type: decision
tags: [release]
created_at: 2026-12-04T11:29:39.769391323Z
updated_at: 2026-12-04T11:30:15.062845518Z
---
The tagged tree is the one tree no gate builds: release.yml compiles eight triples over three runners, five of them cross-compiled or musl-linked rather than a host build, and CI carries no leg for any of them. The v0.3.0 release action run failed while v0.2.0's succeeded and the workflow's only change since is the shipped feature, with the failure class recorded nowhere, so the tree cannot say which leg it was. Options: a workflow_dispatch dry run over one cross target before a tag, a plain `cargo check --target <triple>` leg on the two legs that matter, or the tag staying the first build. Same door, unanswered: the release assets carry no checksum or signature file, so a downloaded archive cannot be verified against the tag.
