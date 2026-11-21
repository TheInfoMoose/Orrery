## Problem Description
Found during: Phase T review (STEP 145)
Kind: env

Inside orrery-cli-agents:cc2.1.318-agy1.5.13-rs1.99.1-neb, 'cargo llvm-cov' is 'no such command'. Every code step's POST_GATE ends with it, so Neon sees exit 101 every time and has to argue the step is Complete anyway; a stricter run could report Blocked. The host gate (phased:step_check) runs it fine. Fix: add cargo-llvm-cov (and the llvm-tools-preview component) to the image build in the orrery-setup skill, then rebuild with the same tag. User runs the docker build.

## Reproduction Steps
1. Inspect `scripts`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `scripts`
- 2026-11-21: fixed outside this repo in `/srv/docker-llms/orrery/cli-agents/Dockerfile` (llvm-tools-preview + cargo-llvm-cov 0.9.1, same tag). Verified in the rebuilt image: `cargo-llvm-cov 0.9.1`, llvm-tools installed; image 3.51 GB.
