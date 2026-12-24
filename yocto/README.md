# Building `kuksa-rust-sdk` C Bindings with Yocto

This directory contains a ready-to-use BitBake recipe for building `kuksa-rust-sdk` C bindings (`libkuksa_rust_sdk` + `kuksa.h` + `kuksa-rust-sdk.pc`) inside Yocto Project (Kirkstone / Scarthgap / Styhead).

For the full C / C++ API reference and examples, see [docs/C_API.md](../docs/C_API.md).

## What Changed for Yocto
- `protobuf-src` is now optional behind the default `bundled-protoc` feature so Yocto can pass `--no-default-features` and use `protobuf-native` instead of compiling protobuf C++ from source.
- [build.rs](../kuksa-rust-sdk/build.rs) respects already-set `PROTOC` and `PROTOC_INCLUDE` environment variables (the recipe sets them to `${STAGING_BINDIR_NATIVE}/protoc` and `${STAGING_INCDIR_NATIVE}`).
- [build.rs](../kuksa-rust-sdk/build.rs) supports:
  - `KUKSA_SKIP_CBINDGEN=1` — skips regenerating `kuksa.h` and uses the checked-in header.
  - `KUKSA_HEADER_OUT_DIR=/path` — overrides the output directory for `kuksa.h`.

## 1. Copy the Recipe into Your Layer
Copy `yocto/recipes-connectivity/kuksa-rust-sdk/` into your meta layer:
```bash
cp -r yocto/recipes-connectivity/kuksa-rust-sdk \
    /path/to/meta-your-layer/recipes-connectivity/
```

## 2. Pin `SRCREV` (Recommended)
In `kuksa-rust-sdk_0.3.0.bb`, replace `SRCREV = "${AUTOREV}"` with the commit SHA you want from branch `feat/yocto-c-bindings`.

## 3. Configure `PACKAGECONFIG`
Default: `PACKAGECONFIG ??= "static"` (static `libkuksa_rust_sdk.a`, plaintext/Unix socket, uses `protobuf-native`).

In your `kuksa-rust-sdk_%.bbappend` or `local.conf`:
```bitbake
# Enable TLS (also adds -DKUKSA_TLS to pkg-config Cflags):
PACKAGECONFIG:append:pn-kuksa-rust-sdk = " tls"

# Build a shared library (.so) instead of static (.a):
PACKAGECONFIG:remove:pn-kuksa-rust-sdk = "static"

# Only if your distro lacks protobuf-native (slower — compiles protoc from source):
PACKAGECONFIG:append:pn-kuksa-rust-sdk = " bundled-protoc"
```

## 4. Build
```bash
bitbake kuksa-rust-sdk
```

If you ever update `Cargo.lock`, regenerate `kuksa-rust-sdk-crates.inc`:
```bash
bitbake -c update_crates kuksa-rust-sdk
```

## 5. Consume from Your CMake App Recipe
Add `kuksa-rust-sdk` to your app recipe's `DEPENDS`:
```bitbake
DEPENDS += "kuksa-rust-sdk pkgconfig-native"
```
Then in your app's `CMakeLists.txt`:
```cmake
find_package(PkgConfig REQUIRED)
pkg_check_modules(KUKSA REQUIRED IMPORTED_TARGET kuksa-rust-sdk)

add_executable(my_app main.c)
target_link_libraries(my_app PRIVATE PkgConfig::KUKSA)
```
*(When using the default static build, `kuksa-rust-sdk.pc` already includes `-lpthread -ldl -lm -lgcc_s` in `Libs:`.)*

## Yocto Version Notes
- **Kirkstone (4.0) / Scarthgap (5.0):** Uses `S = "${WORKDIR}/git"` as written. Ensure your layer provides a recent enough Rust toolchain (`meta-lts-mixins` on Kirkstone) and `protobuf-native >= 3.12` (required for `proto3 optional`).
- **Styhead (5.1) / Walnascar (5.2+):** Change `S = "${WORKDIR}/git"` to `S = "${UNPACKDIR}/${BP}"` if your `cargo.bbclass` unpacks into `UNPACKDIR`.
- **Submodules:** The recipe uses `gitsm://` so `kuksa-rust-sdk/kuksa-proto` (and `submodules/kuksa-common`) are fetched automatically during `do_fetch`.
