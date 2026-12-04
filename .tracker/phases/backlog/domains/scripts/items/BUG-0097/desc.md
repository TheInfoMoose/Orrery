## Problem Description
In scripts/phased-step.sh:194-196 and 282-284, new-phase and find_task catch (tomllib.TOMLDecodeError, OSError), so non-UTF-8 bytes (UnicodeDecodeError) or non-table item values (AttributeError) leak a Python traceback and exit 1 instead of documented exit 2. Catch UnicodeDecodeError and guard isinstance(item, dict).

## Reproduction Steps
1. Inspect `crates/scripts`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/scripts`
