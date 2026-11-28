## Problem Description
Phase AC review finding #4:
crates/orrery-core/src/docker.rs:142-145, 210-212 stores SecretRedactor in OnceLock and ignores subsequent attach_redactor calls (let _ = self.redactor.set(redactor)). If a DockerComposeCli / DockerInferenceControl is reused across sessions with updated secrets, compose stderr redaction stays pinned to the first redactor. Replace OnceLock with RwLock/Mutex<Option<Arc<SecretRedactor>>>.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
