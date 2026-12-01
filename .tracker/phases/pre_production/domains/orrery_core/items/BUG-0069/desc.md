## Problem Description
In crates/orrery-core/src/stream_log.rs:602-669, after draining the old inode and appending intermediate rotated files into self.partial, self.file and self.ino are only updated inside Ok(file). If File::open(&self.path) returns NotFound (or Err) mid-rotation, the next poll() sees rotated == true again and re-reads the intermediate rotated files.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
