#!/usr/bin/env bash
# Fails when a Windows executable imports the Visual C++ runtime.
#
# kasl and its bundled plugins link the C runtime statically
# (.cargo/config.toml), so that a clean Windows without the VC++
# redistributable can start them. A build that lost the flag - RUSTFLAGS set
# without it, a new target - would still pass every test on a CI runner, where
# the redistributable is installed. The names of the DLLs an executable imports
# sit in it as plain ASCII, so looking for them in the file is enough.
#
# Usage: tools/no-vc-runtime.sh FILE.exe...
set -euo pipefail

status=0
for file in "$@"; do
  found=$(grep -aoiE '(vcruntime|msvcp)[0-9]+(_[0-9]+)?\.dll' "$file" | sort -fu | tr '\n' ' ' || true)
  if [ -n "$found" ]; then
    echo "::error file=$file::$file imports the Visual C++ runtime: $found- build it with -C target-feature=+crt-static" >&2
    status=1
  else
    echo "$file: no Visual C++ runtime import"
  fi
done
exit $status
