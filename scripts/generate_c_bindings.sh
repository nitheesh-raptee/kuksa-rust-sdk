#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
mkdir -p "$repo_root/include"
cd "$repo_root/kuksa-rust-sdk"
cbindgen \
    --config "$repo_root/cbindgen.toml" \
    --crate kuksa-rust-sdk \
    --output "$repo_root/include/kuksa_rust_sdk.h"
