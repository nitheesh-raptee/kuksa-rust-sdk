/*
 * *******************************************************************************
 *  Copyright (c) 2022-2025 Contributors to the Eclipse Foundation
 *
 *  See the NOTICE file(s) distributed with this work for additional
 *  information regarding copyright ownership.
 *
 *  This program and the accompanying materials are made available under the
 *  terms of the Apache License 2.0 which is available at
 *  http://www.apache.org/licenses/LICENSE-2.0
 *
 *  SPDX-License-Identifier: Apache-2.0
 * ******************************************************************************
 */

use std::{env, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::env::set_var("PROTOC", protobuf_src::protoc());
    tonic_prost_build::configure()
        .compile_well_known_types(false)
        .protoc_arg("--experimental_allow_proto3_optional")
        .compile_protos(
            &[
                "kuksa-proto/proto/sdv/databroker/v1/broker.proto",
                "kuksa-proto/proto/sdv/databroker/v1/types.proto",
                "kuksa-proto/proto/sdv/databroker/v1/collector.proto",
                "kuksa-proto/proto/kuksa/val/v1/val.proto",
                "kuksa-proto/proto/kuksa/val/v1/types.proto",
                "kuksa-proto/proto/kuksa/val/v2/val.proto",
                "kuksa-proto/proto/kuksa/val/v2/types.proto",
            ],
            &["kuksa-proto/proto"],
        )?;

    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    tonic_prost_build::configure()
        .file_descriptor_set_path(out_dir.join("kuksa.val.v2_descriptor.bin"))
        .compile_protos(
            &[
                "kuksa-proto/proto/kuksa/val/v2/val.proto",
                "kuksa-proto/proto/kuksa/val/v2/types.proto",
            ],
            &["kuksa-proto/proto"],
        )?;

    tonic_prost_build::configure()
        .file_descriptor_set_path(out_dir.join("kuksa.val.v1_descriptor.bin"))
        .compile_protos(
            &[
                "kuksa-proto/proto/kuksa/val/v1/val.proto",
                "kuksa-proto/proto/kuksa/val/v1/types.proto",
            ],
            &["kuksa-proto/proto"],
        )?;

    tonic_prost_build::configure()
        .file_descriptor_set_path(out_dir.join("sdv.databroker.v1_descriptor.bin"))
        .compile_protos(
            &[
                "kuksa-proto/proto/sdv/databroker/v1/types.proto",
                "kuksa-proto/proto/sdv/databroker/v1/collector.proto",
                "kuksa-proto/proto/sdv/databroker/v1/broker.proto",
            ],
            &["kuksa-proto/proto"],
        )?;

    #[cfg(feature = "ffi")]
    generate_c_header()?;

    Ok(())
}

#[cfg(feature = "ffi")]
fn generate_c_header() -> Result<(), Box<dyn std::error::Error>> {
    let crate_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let config_path = crate_dir.join("cbindgen.toml");
    let config = cbindgen::Config::from_file(&config_path)?;
    let out_path = crate_dir.join("include").join("kuksa.h");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    println!("cargo:rerun-if-changed=cbindgen.toml");
    println!("cargo:rerun-if-changed=src/ffi/mod.rs");
    println!("cargo:rerun-if-changed=src/ffi/types.rs");
    println!("cargo:rerun-if-changed=src/ffi/error.rs");
    println!("cargo:rerun-if-changed=src/ffi/provider.rs");
    println!("cargo:rerun-if-changed=src/ffi/v1.rs");
    println!("cargo:rerun-if-changed=src/ffi/sdv.rs");
    println!("cargo:rerun-if-changed=src/lib.rs");

    cbindgen::Builder::new()
        .with_crate(&crate_dir)
        .with_config(config)
        .generate()?
        .write_to_file(&out_path);

    Ok(())
}
