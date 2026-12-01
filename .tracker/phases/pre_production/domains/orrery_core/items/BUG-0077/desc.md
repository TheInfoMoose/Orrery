## Problem Description
crates/orrery-core/src/stream_log.rs:628-659: In LogFollower::poll, intermediate rotated files are appended directly to self.partial before self.file/self.offset/self.ino are cleared, and active file read_to_end appends directly to self.partial before updating offset/ino. A mid-loop non-NotFound I/O error or partial read_to_end error leaves buffered bytes in self.partial that are duplicated on the next poll().

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
