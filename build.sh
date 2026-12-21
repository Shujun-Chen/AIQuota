#!/bin/bash
# AIQuota — build AIQuota.app and install the CLI (equivalent to `make build install`).
set -euo pipefail
cd "$(dirname "$0")"
make build
make install
