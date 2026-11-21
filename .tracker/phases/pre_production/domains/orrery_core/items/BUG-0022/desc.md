## Problem Description
Found during: Phase S review (STEP 139-143 runs)
Kind: env

security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops fails inside the orrery-cli-agents image with Keychain(NoStorageAccess(PermissionDenied)). Docker's default seccomp profile blocks add_key/keyctl, so the kernel keyring is unreachable. The host gate passes. Neon saw its own POST_GATE fail on every code step and worked around it with --skip; a stricter run could report Blocked and stop the loop.

Fix options: (a) the test detects NoStorageAccess and returns early with a printed note (a workaround: hides real keyring breakage in that environment); (b) the agent image/run spec allows keyctl via a custom seccomp profile (widens the container's syscall surface); (c) gate the test behind a cfg/env flag the host sets.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
