# *******************************************************************************
#  Copyright (c) 2026 Contributors to the Eclipse Foundation
#
#  See the NOTICE file(s) distributed with this work for additional
#  information regarding copyright ownership.
#
#  This program and the accompanying materials are made available under the
#  terms of the Apache License 2.0 which is available at
#  http://www.apache.org/licenses/LICENSE-2.0
#
#  SPDX-License-Identifier: Apache-2.0
# *******************************************************************************

SUMMARY = "C FFI bindings for the Eclipse KUKSA Rust SDK"
DESCRIPTION = "Builds libkuksa_rust_sdk (static or shared) and installs kuksa.h \
and a pkg-config file for C/C++ and CMake consumers, including Unix domain \
socket support for KUKSA Databroker."
HOMEPAGE = "https://eclipse-kuksa.github.io/kuksa-website/"
LICENSE = "Apache-2.0"
LIC_FILES_CHKSUM = " \
    file://LICENSE;md5=86d3f3a95c324c9479bd8986968f4327 \
    file://NOTICE.md;md5=27ef565400054cfb8ee66dd28a420832 \
"

# Use gitsm:// so the kuksa-rust-sdk/kuksa-proto submodule is fetched too.
SRC_URI = "gitsm://github.com/nitheesh-raptee/kuksa-rust-sdk.git;protocol=https;branch=feat/yocto-c-bindings"
# Replace with the commit SHA you want to pin from branch feat/yocto-c-bindings.
SRCREV = "${AUTOREV}"

# Note: On Yocto 5.1+ (Styhead/Walnascar), replace ${WORKDIR}/git with ${UNPACKDIR}/${BP}.
S = "${WORKDIR}/git"

PV = "0.3.0"

inherit cargo cargo-update-recipe-crates pkgconfig

require ${BPN}-crates.inc

# Options:
#   static         - Build and install libkuksa_rust_sdk.a (enabled by default).
#                    Remove to build a versioned shared library (.so).
#   tls            - Enable tonic/tls-ring and define -DKUKSA_TLS in pkg-config.
#                    Not needed for plaintext Unix socket connections.
#   bundled-protoc - Build protoc from source via protobuf-src instead of
#                    using Yocto's protobuf-native.
PACKAGECONFIG ??= "static"
PACKAGECONFIG[static] = ",,,"
PACKAGECONFIG[tls] = ",,,"
PACKAGECONFIG[bundled-protoc] = ",,,"

DEPENDS += "${@bb.utils.contains('PACKAGECONFIG', 'bundled-protoc', '', 'protobuf-native', d)}"

# Use the checked-in kuksa-rust-sdk/include/kuksa.h instead of re-running cbindgen.
export KUKSA_SKIP_CBINDGEN = "1"
export PROTOC = "${@bb.utils.contains('PACKAGECONFIG', 'bundled-protoc', '', '${STAGING_BINDIR_NATIVE}/protoc', d)}"
export PROTOC_INCLUDE = "${@bb.utils.contains('PACKAGECONFIG', 'bundled-protoc', '', '${STAGING_INCDIR_NATIVE}', d)}"

# Build only the kuksa-rust-sdk crate from the workspace root.
KUKSA_FEATURES = "ffi${@bb.utils.contains('PACKAGECONFIG', 'tls', ',tls', '', d)}${@bb.utils.contains('PACKAGECONFIG', 'bundled-protoc', ',bundled-protoc', '', d)}"
CARGO_BUILD_FLAGS:append = " -p kuksa-rust-sdk --no-default-features --features ${KUKSA_FEATURES}"

# Add a proper ELF SONAME when building the shared library.
RUSTFLAGS:append = "${@bb.utils.contains('PACKAGECONFIG', 'static', '', ' -C link-arg=-Wl,-soname,libkuksa_rust_sdk.so.0', d)}"

# Empty runtime package when linking statically (artifacts live in -dev / -staticdev).
ALLOW_EMPTY:${PN} = "${@bb.utils.contains('PACKAGECONFIG', 'static', '1', '0', d)}"

do_compile() {
    oe_cargo_fix_env
    export RUSTFLAGS="${RUSTFLAGS}"
    bbnote "Building kuksa-rust-sdk with features: ${KUKSA_FEATURES}"

    if ${@bb.utils.contains('PACKAGECONFIG', 'static', 'true', 'false', d)}; then
        "${CARGO}" rustc ${CARGO_BUILD_FLAGS} --crate-type staticlib
    else
        "${CARGO}" build ${CARGO_BUILD_FLAGS}
    fi
}

do_install() {
    install -d "${D}${includedir}"
    install -d "${D}${libdir}"
    install -d "${D}${libdir}/pkgconfig"

    install -m 0644 "${S}/kuksa-rust-sdk/include/kuksa.h" "${D}${includedir}/kuksa.h"

    ART_DIR="${B}/target/${CARGO_TARGET_SUBDIR}"
    if [ ! -f "${ART_DIR}/libkuksa_rust_sdk.a" ] && [ ! -f "${ART_DIR}/libkuksa_rust_sdk.so" ]; then
        ART_DIR="${S}/target/${CARGO_TARGET_SUBDIR}"
    fi

    if ${@bb.utils.contains('PACKAGECONFIG', 'static', 'true', 'false', d)}; then
        install -m 0644 "${ART_DIR}/libkuksa_rust_sdk.a" "${D}${libdir}/libkuksa_rust_sdk.a"
        PC_LIBS="-L\${libdir} -lkuksa_rust_sdk -lpthread -ldl -lm -lgcc_s"
        PC_LIBS_PRIVATE=""
    else
        install -m 0755 "${ART_DIR}/libkuksa_rust_sdk.so" "${D}${libdir}/libkuksa_rust_sdk.so.${PV}"
        ln -sf "libkuksa_rust_sdk.so.${PV}" "${D}${libdir}/libkuksa_rust_sdk.so.0"
        ln -sf "libkuksa_rust_sdk.so.0" "${D}${libdir}/libkuksa_rust_sdk.so"
        PC_LIBS="-L\${libdir} -lkuksa_rust_sdk"
        PC_LIBS_PRIVATE="-lpthread -ldl -lm -lgcc_s"
    fi

    PC_CFLAGS="-I\${includedir}"
    if ${@bb.utils.contains('PACKAGECONFIG', 'tls', 'true', 'false', d)}; then
        PC_CFLAGS="${PC_CFLAGS} -DKUKSA_TLS"
    fi

    cat > "${D}${libdir}/pkgconfig/kuksa-rust-sdk.pc" <<EOF
prefix=${prefix}
exec_prefix=${exec_prefix}
libdir=${libdir}
includedir=${includedir}

Name: kuksa-rust-sdk
Description: C FFI bindings for Eclipse KUKSA Rust SDK
Version: ${PV}
Cflags: ${PC_CFLAGS}
Libs: ${PC_LIBS}
Libs.private: ${PC_LIBS_PRIVATE}
EOF
}

FILES:${PN} = "${libdir}/libkuksa_rust_sdk.so.*"
FILES:${PN}-dev = "${includedir}/kuksa.h ${libdir}/libkuksa_rust_sdk.so ${libdir}/pkgconfig/kuksa-rust-sdk.pc"
FILES:${PN}-staticdev = "${libdir}/libkuksa_rust_sdk.a"
