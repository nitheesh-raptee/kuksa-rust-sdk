/*
 * *******************************************************************************
 *  Copyright (c) 2026 Contributors to the Eclipse Foundation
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

//! C FFI bindings for the entire `kuksa-rust-sdk` surface:
//! - `kuksa.common` (URI helper, error reporting, connection state stream)
//! - `kuksa.val.v2` (`KuksaClient`, `ClientTraitV2`, `OpenProviderStream`, `ClientTraitV1` compat, descriptors)
//! - `kuksa.val.v1` (`KuksaClientV1`, `ClientTraitV1`, `SDVClientTraitV1`, parsers, descriptors)
//! - `sdv.databroker.v1` (`KuksaSdvClient`, `SDVClientTraitV1`, descriptors)

pub mod error;
pub mod provider;
pub mod sdv;
pub mod types;
pub mod v1;

pub use error::{
    kuksa_last_error_message, kuksa_status_string, kuksa_to_uri, KuksaByteSlice,
    KuksaConnectionState, KuksaConnectionStateCallback, KuksaStatus,
};
pub use provider::*;
pub use sdv::*;
pub use types::*;
pub use v1::*;

use crate::kuksa::common::{to_uri, ClientTraitV1, ClientTraitV2, ConnectionState};
use crate::kuksa::val::v2::KuksaClientV2;
use error::{clear_last_error, fail, fail_client_error, fail_token_error};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr;
use std::sync::mpsc;
use tokio::runtime::Runtime;
use tokio::sync::{oneshot, Mutex};
use tokio_stream::wrappers::BroadcastStream;

/// Opaque handle to a `kuksa.val.v2` client and its associated Tokio runtime.
pub struct KuksaClient {
    pub(crate) runtime: Runtime,
    pub(crate) inner: Mutex<KuksaClientV2>,
}

/// Opaque handle to an active streaming subscription.
///
/// Free with `kuksa_subscription_free()` to cancel the stream and wait for the background worker
/// task to exit before releasing caller-owned `user_data`.
pub struct KuksaSubscription {
    pub(crate) stop_tx: Option<oneshot::Sender<()>>,
    pub(crate) done_rx: Option<mpsc::Receiver<()>>,
}

impl Drop for KuksaSubscription {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(rx) = self.done_rx.take() {
            let _ = rx.recv();
        }
    }
}

pub(crate) struct SendUserData(pub(crate) *mut c_void);
// Safety: The C API documents that `user_data` must be thread-safe and remain valid until
// `kuksa_subscription_free()` / `kuksa_provider_stream_free()` returns.
unsafe impl Send for SendUserData {}

pub(crate) fn spawn_connection_state_listener(
    runtime: &Runtime,
    mut stream: BroadcastStream<ConnectionState>,
    cb: extern "C" fn(KuksaConnectionState, *mut c_void),
    user_data: *mut c_void,
) -> *mut KuksaSubscription {
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let ud = SendUserData(user_data);

    runtime.spawn(async move {
        let user_data = ud;
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                next = tokio_stream::StreamExt::next(&mut stream) => match next {
                    Some(Ok(state)) => cb(state.into(), user_data.0),
                    Some(Err(_)) => continue,
                    None => break,
                }
            }
        }
        let _ = done_tx.send(());
    });

    Box::into_raw(Box::new(KuksaSubscription {
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }))
}

/// Returns the static protobuf `FILE_DESCRIPTOR_SET` for `kuksa.val.v2`.
///
/// Do NOT free the returned `data` pointer.
#[no_mangle]
pub extern "C" fn kuksa_v2_file_descriptor_set() -> KuksaByteSlice {
    KuksaByteSlice {
        data: crate::v2_proto::FILE_DESCRIPTOR_SET.as_ptr(),
        len: crate::v2_proto::FILE_DESCRIPTOR_SET.len(),
    }
}

/// Creates a new `KuksaClient` targeting the given server URI (e.g. `"http://127.0.0.1:55555"`).
///
/// Returns `NULL` on error; inspect `kuksa_last_error_message()` for details.
/// Free the returned handle with `kuksa_client_free()`.
///
/// # Safety
/// `uri` must be a valid, non-NULL, NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_new(uri: *const c_char) -> *mut KuksaClient {
    clear_last_error();
    let uri_str = match unsafe { c_str_to_string(uri) } {
        Ok(s) => s,
        Err(status) => {
            fail(
                status,
                if status == KuksaStatus::NullPointer {
                    "URI pointer is null"
                } else {
                    "URI is not valid UTF-8"
                },
            );
            return ptr::null_mut();
        }
    };

    let parsed_uri = match to_uri(&uri_str) {
        Ok(u) => u,
        Err(err) => {
            fail(KuksaStatus::InvalidArgument, err);
            return ptr::null_mut();
        }
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            fail(
                KuksaStatus::InternalError,
                format!("Failed to initialize Tokio runtime: {err}"),
            );
            return ptr::null_mut();
        }
    };

    Box::into_raw(Box::new(KuksaClient {
        runtime,
        inner: Mutex::new(KuksaClientV2::new(parsed_uri)),
    }))
}

/// Closes and frees a `KuksaClient`.
///
/// All active `KuksaSubscription` handles created from this client should be freed with
/// `kuksa_subscription_free()` before calling this function. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `client` must be `NULL` or a pointer returned by `kuksa_client_new()` that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_free(client: *mut KuksaClient) {
    if !client.is_null() {
        drop(unsafe { Box::from_raw(client) });
    }
}

/// Returns the configured server URI as a heap-allocated C string.
///
/// Free the returned string with `kuksa_string_free()`. Returns `NULL` if `client` is `NULL`.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaClient`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_get_uri(client: *const KuksaClient) -> *mut c_char {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        fail(KuksaStatus::NullPointer, "Client pointer is null");
        return ptr::null_mut();
    };
    let uri = client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.get_uri() });
    string_to_c(uri)
}

/// Sets the Bearer access token used for gRPC authorization metadata.
///
/// # Safety
/// `client` must be a valid pointer to a `KuksaClient`. `token` must be a valid, NUL-terminated
/// UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_set_access_token(
    client: *mut KuksaClient,
    token: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let token_str = match unsafe { c_str_to_string(token) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid access token string"),
    };

    let result = client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .basic_client
            .set_access_token(token_str)
    });
    match result {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_token_error(&err),
    }
}

/// Returns `true` if a gRPC channel has already been established.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaClient`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_is_connected(client: *const KuksaClient) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.is_connected() })
}

/// Eagerly opens the gRPC connection to the configured server URI.
///
/// # Safety
/// `client` must be a valid pointer to a `KuksaClient`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_connect(client: *mut KuksaClient) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.try_connect().await });
    match result {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Configures TLS on the client using a PEM-encoded CA certificate string.
///
/// If `domain_name` is `NULL`, the URI host name is used for TLS certificate verification.
///
/// # Safety
/// `client` must be a valid pointer to a `KuksaClient`. `ca_pem` must be a valid, NUL-terminated
/// UTF-8 C string. `domain_name` may be `NULL` or a valid NUL-terminated UTF-8 C string.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_set_tls_ca_pem(
    client: *mut KuksaClient,
    ca_pem: *const c_char,
    domain_name: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let pem_str = match unsafe { c_str_to_string(ca_pem) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid CA PEM string"),
    };
    let domain = if domain_name.is_null() {
        None
    } else {
        match unsafe { c_str_to_string(domain_name) } {
            Ok(s) => Some(s),
            Err(status) => return fail(status, "Invalid domain name string"),
        }
    };

    let cert = tonic::transport::Certificate::from_pem(pem_str.into_bytes());
    let mut tls_config = tonic::transport::ClientTlsConfig::new().ca_certificate(cert);
    if let Some(domain) = domain {
        tls_config = tls_config.domain_name(domain);
    }

    client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .basic_client
            .set_tls_config(tls_config);
    });
    KuksaStatus::Ok
}

/// Configures TLS on the client by reading a PEM-encoded CA certificate file from disk.
///
/// If `domain_name` is `NULL`, the URI host name is used for TLS certificate verification.
///
/// # Safety
/// `client` must be a valid pointer to a `KuksaClient`. `ca_path` must be a valid, NUL-terminated
/// UTF-8 C string. `domain_name` may be `NULL` or a valid NUL-terminated UTF-8 C string.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_set_tls_ca_path(
    client: *mut KuksaClient,
    ca_path: *const c_char,
    domain_name: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let path_str = match unsafe { c_str_to_string(ca_path) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid CA certificate path string"),
    };
    let domain = if domain_name.is_null() {
        None
    } else {
        match unsafe { c_str_to_string(domain_name) } {
            Ok(s) => Some(s),
            Err(status) => return fail(status, "Invalid domain name string"),
        }
    };

    let pem_bytes = match std::fs::read(&path_str) {
        Ok(bytes) => bytes,
        Err(err) => {
            return fail(
                KuksaStatus::TlsError,
                format!("Failed to read CA certificate '{path_str}': {err}"),
            );
        }
    };

    let cert = tonic::transport::Certificate::from_pem(pem_bytes);
    let mut tls_config = tonic::transport::ClientTlsConfig::new().ca_certificate(cert);
    if let Some(domain) = domain {
        tls_config = tls_config.domain_name(domain);
    }

    client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .basic_client
            .set_tls_config(tls_config);
    });
    KuksaStatus::Ok
}

/// Gets the latest value of a single signal path (`kuksa.val.v2.VAL/GetValue`).
///
/// On success, `*out_has_datapoint` indicates whether a datapoint was returned. When `true`, free
/// `*out_datapoint` with `kuksa_datapoint_free()`.
///
/// # Safety
/// All pointer arguments must be non-NULL and valid for read/write as appropriate.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_get_value(
    client: *mut KuksaClient,
    path: *const c_char,
    out_datapoint: *mut KuksaDatapoint,
    out_has_datapoint: *mut bool,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_dp) = unsafe { out_datapoint.as_mut() } {
        *out_dp = KuksaDatapoint::default();
    }
    if let Some(out_has) = unsafe { out_has_datapoint.as_mut() } {
        *out_has = false;
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_dp) = (unsafe { out_datapoint.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_datapoint pointer is null");
    };
    let Some(out_has) = (unsafe { out_has_datapoint.as_mut() }) else {
        return fail(
            KuksaStatus::NullPointer,
            "out_has_datapoint pointer is null",
        );
    };

    let path_str = match unsafe { c_str_to_string(path) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid signal path string"),
    };

    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.get_value(path_str).await });
    match result {
        Ok(Some(dp)) => {
            *out_dp = proto_datapoint_to_c(dp);
            *out_has = true;
            KuksaStatus::Ok
        }
        Ok(None) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Gets the latest values for multiple signal paths (`kuksa.val.v2.VAL/GetValues`).
///
/// On success, free `*out_datapoints` with `kuksa_datapoint_array_free()`.
///
/// # Safety
/// `client` and `out_datapoints` must be non-NULL. If `paths_len > 0`, `paths` must point to at
/// least `paths_len` valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_get_values(
    client: *mut KuksaClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_datapoints: *mut KuksaDatapointArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_arr) = unsafe { out_datapoints.as_mut() } {
        *out_arr = KuksaDatapointArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_arr) = (unsafe { out_datapoints.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_datapoints pointer is null");
    };

    let path_ptrs = match unsafe { c_slice(paths, paths_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "paths pointer is null"),
    };
    let mut path_vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        match unsafe { c_str_to_string(p) } {
            Ok(s) => path_vec.push(s),
            Err(status) => return fail(status, "Invalid signal path in paths array"),
        }
    }

    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.get_values(path_vec).await });
    match result {
        Ok(dps) => {
            let c_dps: Vec<KuksaDatapoint> = dps.into_iter().map(proto_datapoint_to_c).collect();
            let (data, len) = vec_into_raw_parts(c_dps);
            *out_arr = KuksaDatapointArray { data, len };
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Publishes a signal value (`kuksa.val.v2.VAL/PublishValue`).
///
/// The library borrows `value` only for the duration of the call; the caller retains ownership.
///
/// # Safety
/// All pointer arguments must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_publish_value(
    client: *mut KuksaClient,
    path: *const c_char,
    value: *const KuksaValue,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(val_ref) = (unsafe { value.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "value pointer is null");
    };
    let path_str = match unsafe { c_str_to_string(path) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid signal path string"),
    };
    let proto_val = match unsafe { c_value_to_proto(val_ref) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid value payload"),
    };

    let result = client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .publish_value(path_str, proto_val)
            .await
    });
    match result {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Actuates a single actuator signal (`kuksa.val.v2.VAL/Actuate`).
///
/// The library borrows `value` only for the duration of the call; the caller retains ownership.
///
/// # Safety
/// All pointer arguments must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_actuate(
    client: *mut KuksaClient,
    path: *const c_char,
    value: *const KuksaValue,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(val_ref) = (unsafe { value.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "value pointer is null");
    };
    let path_str = match unsafe { c_str_to_string(path) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid signal path string"),
    };
    let proto_val = match unsafe { c_value_to_proto(val_ref) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid value payload"),
    };

    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.actuate(path_str, proto_val).await });
    match result {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Actuates multiple actuator signals simultaneously (`kuksa.val.v2.VAL/BatchActuate`).
///
/// # Safety
/// `client` must be non-NULL. If `entries_len > 0`, `entries` must point to at least `entries_len`
/// valid `KuksaActuateEntry` items.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_batch_actuate(
    client: *mut KuksaClient,
    entries: *const KuksaActuateEntry,
    entries_len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let entry_slice = match unsafe { c_slice(entries, entries_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "entries pointer is null"),
    };

    let mut map = HashMap::with_capacity(entry_slice.len());
    for entry in entry_slice {
        let path_str = match unsafe { c_str_to_string(entry.path) } {
            Ok(s) => s,
            Err(status) => return fail(status, "Invalid signal path in batch actuate entries"),
        };
        let proto_val = match unsafe { c_value_to_proto(&entry.value) } {
            Ok(v) => v,
            Err(status) => return fail(status, "Invalid value in batch actuate entries"),
        };
        map.insert(path_str, proto_val);
    }

    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.batch_actuate(map).await });
    match result {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Lists metadata matching `root` and `filter` (`kuksa.val.v2.VAL/ListMetadata`).
///
/// If `filter` is `NULL`, `"*"` is used by default. On success, free `*out_metadata` with
/// `kuksa_metadata_array_free()`.
///
/// # Safety
/// `client`, `root`, and `out_metadata` must be non-NULL. `filter` may be `NULL` or a valid
/// NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_list_metadata(
    client: *mut KuksaClient,
    root: *const c_char,
    filter: *const c_char,
    out_metadata: *mut KuksaMetadataArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_arr) = unsafe { out_metadata.as_mut() } {
        *out_arr = KuksaMetadataArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_arr) = (unsafe { out_metadata.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_metadata pointer is null");
    };

    let root_str = match unsafe { c_str_to_string(root) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid root path string"),
    };
    let filter_str = if filter.is_null() {
        "*".to_owned()
    } else {
        match unsafe { c_str_to_string(filter) } {
            Ok(s) => s,
            Err(status) => return fail(status, "Invalid filter string"),
        }
    };

    let result = client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .list_metadata((root_str, filter_str))
            .await
    });
    match result {
        Ok(list) => {
            let c_list: Vec<KuksaMetadata> = list.into_iter().map(proto_metadata_to_c).collect();
            let (data, len) = vec_into_raw_parts(c_list);
            *out_arr = KuksaMetadataArray { data, len };
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Resolves numeric databroker signal IDs for the given VSS paths.
///
/// On success, free `*out_ids` with `kuksa_signal_id_array_free()`.
///
/// # Safety
/// `client` and `out_ids` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_resolve_ids_for_paths(
    client: *mut KuksaClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_ids: *mut KuksaSignalIdArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_arr) = unsafe { out_ids.as_mut() } {
        *out_arr = KuksaSignalIdArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_arr) = (unsafe { out_ids.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_ids pointer is null");
    };

    let path_ptrs = match unsafe { c_slice(paths, paths_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "paths pointer is null"),
    };
    let mut path_vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        match unsafe { c_str_to_string(p) } {
            Ok(s) => path_vec.push(s),
            Err(status) => return fail(status, "Invalid signal path in paths array"),
        }
    }

    enum ResolveError {
        Client(crate::kuksa::common::ClientError),
        Missing(String),
    }

    let result = client.runtime.block_on(async {
        let mut inner = client.inner.lock().await;
        let mut resolved = Vec::with_capacity(path_vec.len());
        for path in path_vec {
            let list = inner
                .list_metadata((path.clone(), "*".to_owned()))
                .await
                .map_err(ResolveError::Client)?;
            let Some(meta) = list.into_iter().next() else {
                return Err(ResolveError::Missing(path));
            };
            resolved.push(KuksaSignalIdEntry {
                path: string_to_c(meta.path),
                id: meta.id,
            });
        }
        Ok::<Vec<KuksaSignalIdEntry>, ResolveError>(resolved)
    });

    match result {
        Ok(entries) => {
            let (data, len) = vec_into_raw_parts(entries);
            *out_arr = KuksaSignalIdArray { data, len };
            KuksaStatus::Ok
        }
        Err(ResolveError::Missing(missing_path)) => fail(
            KuksaStatus::NotFound,
            format!("No metadata found for path '{missing_path}'"),
        ),
        Err(ResolveError::Client(err)) => fail_client_error(&err),
    }
}

/// Fetches server information (`kuksa.val.v2.VAL/GetServerInfo`).
///
/// On success, free `*out_info` with `kuksa_server_info_free()`.
///
/// # Safety
/// All pointer arguments must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_get_server_info(
    client: *mut KuksaClient,
    out_info: *mut KuksaServerInfo,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_info.as_mut() } {
        *out = KuksaServerInfo::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_info.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_info pointer is null");
    };

    let result = client
        .runtime
        .block_on(async { client.inner.lock().await.get_server_info().await });
    match result {
        Ok(info) => {
            *out = server_info_to_c(info);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes to updates for the specified VSS signal paths (`kuksa.val.v2.VAL/Subscribe`).
///
/// Pass `0` for `buffer_size` or `min_sample_interval_ms` to use server defaults.
/// Events are delivered to `callback` on a background thread. Free `*out_subscription` with
/// `kuksa_subscription_free()` to stop the subscription.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. If `paths_len > 0`, `paths` must
/// point to at least `paths_len` valid NUL-terminated UTF-8 C strings. `user_data` must remain
/// valid and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_subscribe(
    client: *mut KuksaClient,
    paths: *const *const c_char,
    paths_len: usize,
    buffer_size: u32,
    min_sample_interval_ms: u32,
    callback: KuksaSubscribeCallback,
    user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_sub) = unsafe { out_subscription.as_mut() } {
        *out_sub = ptr::null_mut();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_sub) = (unsafe { out_subscription.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_subscription pointer is null");
    };

    let Some(cb) = callback else {
        return fail(KuksaStatus::NullPointer, "callback pointer is null");
    };
    let path_ptrs = match unsafe { c_slice(paths, paths_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "paths pointer is null"),
    };
    let mut path_vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        match unsafe { c_str_to_string(p) } {
            Ok(s) => path_vec.push(s),
            Err(status) => return fail(status, "Invalid signal path in paths array"),
        }
    }

    let buf_opt = (buffer_size > 0).then_some(buffer_size);
    let interval_opt = (min_sample_interval_ms > 0).then_some(min_sample_interval_ms);

    let mut stream = match client.runtime.block_on(async {
        let mut inner = client.inner.lock().await;
        ClientTraitV2::subscribe(&mut *inner, path_vec, buf_opt, interval_opt).await
    }) {
        Ok(s) => s,
        Err(err) => return fail_client_error(&err),
    };

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let ud = SendUserData(user_data);

    client.runtime.spawn(async move {
        let user_data = ud;
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                msg = stream.message() => match msg {
                    Ok(Some(response)) => {
                        let entries: Vec<KuksaSubscribeEntry> = response
                            .entries
                            .into_iter()
                            .map(|(path, dp)| KuksaSubscribeEntry {
                                path: string_to_c(path),
                                datapoint: proto_datapoint_to_c(dp),
                            })
                            .collect();
                        let (entries_ptr, len) = vec_into_raw_parts(entries);
                        let event = KuksaSubscribeEvent {
                            status: KuksaStatus::Ok,
                            error_message: ptr::null(),
                            entries: entries_ptr,
                            len,
                        };
                        cb(&event, user_data.0);
                        unsafe { free_subscribe_entries(entries_ptr, len) };
                    }
                    Ok(None) => break,
                    Err(status) => {
                        let c_err = CString::new(status.to_string().replace('\0', " "))
                            .unwrap_or_else(|_| CString::default());
                        let event = KuksaSubscribeEvent {
                            status: KuksaStatus::from_tonic_code(status.code()),
                            error_message: c_err.as_ptr(),
                            entries: ptr::null_mut(),
                            len: 0,
                        };
                        cb(&event, user_data.0);
                        break;
                    }
                }
            }
        }
        let _ = done_tx.send(());
    });

    *out_sub = Box::into_raw(Box::new(KuksaSubscription {
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }));
    KuksaStatus::Ok
}

/// Subscribes to updates for the specified numeric signal IDs (`kuksa.val.v2.VAL/SubscribeById`).
///
/// Pass `0` for `buffer_size` or `min_sample_interval_ms` to use server defaults.
/// Events are delivered to `callback` on a background thread. Free `*out_subscription` with
/// `kuksa_subscription_free()` to stop the subscription.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. If `signal_ids_len > 0`,
/// `signal_ids` must point to at least `signal_ids_len` valid `int32_t` values. `user_data` must
/// remain valid and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_subscribe_by_id(
    client: *mut KuksaClient,
    signal_ids: *const i32,
    signal_ids_len: usize,
    buffer_size: u32,
    min_sample_interval_ms: u32,
    callback: KuksaSubscribeByIdCallback,
    user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out_sub) = unsafe { out_subscription.as_mut() } {
        *out_sub = ptr::null_mut();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out_sub) = (unsafe { out_subscription.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_subscription pointer is null");
    };

    let Some(cb) = callback else {
        return fail(KuksaStatus::NullPointer, "callback pointer is null");
    };
    let id_slice = match unsafe { c_slice(signal_ids, signal_ids_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "signal_ids pointer is null"),
    };
    let id_vec = id_slice.to_vec();

    let buf_opt = (buffer_size > 0).then_some(buffer_size);
    let interval_opt = (min_sample_interval_ms > 0).then_some(min_sample_interval_ms);

    let mut stream = match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .subscribe_by_id(id_vec, buf_opt, interval_opt)
            .await
    }) {
        Ok(s) => s,
        Err(err) => return fail_client_error(&err),
    };

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let ud = SendUserData(user_data);

    client.runtime.spawn(async move {
        let user_data = ud;
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                msg = stream.message() => match msg {
                    Ok(Some(response)) => {
                        let entries: Vec<KuksaSubscribeByIdEntry> = response
                            .entries
                            .into_iter()
                            .map(|(id, dp)| KuksaSubscribeByIdEntry {
                                id,
                                datapoint: proto_datapoint_to_c(dp),
                            })
                            .collect();
                        let (entries_ptr, len) = vec_into_raw_parts(entries);
                        let event = KuksaSubscribeByIdEvent {
                            status: KuksaStatus::Ok,
                            error_message: ptr::null(),
                            entries: entries_ptr,
                            len,
                        };
                        cb(&event, user_data.0);
                        unsafe { free_subscribe_by_id_entries(entries_ptr, len) };
                    }
                    Ok(None) => break,
                    Err(status) => {
                        let c_err = CString::new(status.to_string().replace('\0', " "))
                            .unwrap_or_else(|_| CString::default());
                        let event = KuksaSubscribeByIdEvent {
                            status: KuksaStatus::from_tonic_code(status.code()),
                            error_message: c_err.as_ptr(),
                            entries: ptr::null_mut(),
                            len: 0,
                        };
                        cb(&event, user_data.0);
                        break;
                    }
                }
            }
        }
        let _ = done_tx.send(());
    });

    *out_sub = Box::into_raw(Box::new(KuksaSubscription {
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }));
    KuksaStatus::Ok
}

/// Connects a `KuksaClient` (`kuksa.val.v2`) to a new server URI.
///
/// # Safety
/// `client` and `uri` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_connect_to(
    client: *mut KuksaClient,
    uri: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let uri_str = match unsafe { c_str_to_string(uri) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid URI string"),
    };
    let parsed_uri = match to_uri(&uri_str) {
        Ok(u) => u,
        Err(err) => return fail(KuksaStatus::InvalidArgument, err),
    };
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .basic_client
            .try_connect_to(parsed_uri)
            .await
    }) {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes to connection state transitions for a `KuksaClient` (`kuksa.val.v2`).
///
/// Free `*out_subscription` with `kuksa_subscription_free()`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_subscribe_to_connection_state(
    client: *mut KuksaClient,
    callback: KuksaConnectionStateCallback,
    user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_subscription.as_mut() } {
        *out = ptr::null_mut();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_subscription.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_subscription pointer is null");
    };
    let Some(cb) = callback else {
        return fail(KuksaStatus::NullPointer, "callback pointer is null");
    };
    let stream = client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .basic_client
            .subscribe_to_connection_state()
    });
    *out = spawn_connection_state_listener(&client.runtime, stream, cb, user_data);
    KuksaStatus::Ok
}

/// Placeholder for `ClientTraitV2::provide_actuation`.
///
/// Always returns `KUKSA_STATUS_UNIMPLEMENTED` because `KuksaClientV2::provide_actuation` is
/// `todo!()` in `kuksa-rust-sdk`. Use `kuksa_client_open_provider_stream()` with
/// `kuksa_provider_stream_provide_actuation()` instead.
///
/// # Safety
/// `client` and `path` may be any pointers; this function does not dereference them.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_provide_actuation(
    _client: *mut KuksaClient,
    _path: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    fail(
        KuksaStatus::Unimplemented,
        "provide_actuation is not implemented in kuksa-rust-sdk; use kuksa_client_open_provider_stream instead",
    )
}

// ---- ClientTraitV1 compatibility methods on KuksaClient (kuksa.val.v2) ----

/// Calls `ClientTraitV1::set_current_values` on a `kuksa.val.v2` client.
///
/// # Safety
/// `client` must be non-NULL. If `len > 0`, `datapoints` must point to at least `len` valid items.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_set_current_values(
    client: *mut KuksaClient,
    datapoints: *const KuksaV1NamedDatapointInput,
    len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let map = match unsafe { v1::c_v1_map_to_proto(datapoints, len) } {
        Ok(m) => m,
        Err(status) => return fail(status, "Invalid datapoints input"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.set_current_values(map).await })
    {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Calls `ClientTraitV1::get_current_values` on a `kuksa.val.v2` client.
///
/// Free `*out_entries` with `kuksa_v1_data_entry_array_free()`.
///
/// # Safety
/// `client` and `out_entries` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_get_current_values(
    client: *mut KuksaClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
    use crate::kuksa::common::conversion::{ConvertToV1, ConvertToV2};
    clear_last_error();
    if let Some(out) = unsafe { out_entries.as_mut() } {
        *out = KuksaV1DataEntryArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_entries.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_entries pointer is null");
    };
    let path_ptrs = match unsafe { c_slice(paths, paths_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "paths pointer is null"),
    };
    let mut path_vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        match unsafe { c_str_to_string(p) } {
            Ok(s) => path_vec.push(s),
            Err(status) => return fail(status, "Invalid signal path"),
        }
    }
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .get_values(path_vec.convert_to_v2())
            .await
    }) {
        Ok(dps) => {
            *out = v1::v1_entries_to_c(dps.convert_to_v1());
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Placeholder for `ClientTraitV1::get_target_values` on `KuksaClientV2`.
///
/// Always returns `KUKSA_STATUS_UNIMPLEMENTED` because target values are not stored in v2.
///
/// # Safety
/// `out_entries` may be `NULL` or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_get_target_values(
    _client: *mut KuksaClient,
    _paths: *const *const c_char,
    _paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_entries.as_mut() } {
        *out = KuksaV1DataEntryArray::default();
    }
    fail(
        KuksaStatus::Unimplemented,
        "get_target_values is not supported on kuksa.val.v2",
    )
}

/// Placeholder for `ClientTraitV1::subscribe_target_values` on `KuksaClientV2`.
///
/// Always returns `KUKSA_STATUS_UNIMPLEMENTED` because target values are not stored in v2.
///
/// # Safety
/// `out_subscription` may be `NULL` or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_subscribe_target_values(
    _client: *mut KuksaClient,
    _paths: *const *const c_char,
    _paths_len: usize,
    _callback: KuksaV1SubscribeCallback,
    _user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_subscription.as_mut() } {
        *out = ptr::null_mut();
    }
    fail(
        KuksaStatus::Unimplemented,
        "subscribe_target_values is not supported on kuksa.val.v2",
    )
}

/// Placeholder for `ClientTraitV1::subscribe_current_values` on `KuksaClientV2`.
///
/// Note: `ConvertToV1` for streaming responses is `unimplemented!()` in `kuksa-rust-sdk`.
/// Returns `KUKSA_STATUS_UNIMPLEMENTED`; use `kuksa_client_subscribe()` instead.
///
/// # Safety
/// `out_subscription` may be `NULL` or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_subscribe_current_values(
    _client: *mut KuksaClient,
    _paths: *const *const c_char,
    _paths_len: usize,
    _callback: KuksaV1SubscribeCallback,
    _user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_subscription.as_mut() } {
        *out = ptr::null_mut();
    }
    fail(
        KuksaStatus::Unimplemented,
        "Stream conversion to v1 is unimplemented in kuksa-rust-sdk; use kuksa_client_subscribe instead",
    )
}

/// Placeholder for `ClientTraitV1::subscribe` on `KuksaClientV2`.
///
/// Note: `ConvertToV1` for streaming responses is `unimplemented!()` in `kuksa-rust-sdk`.
/// Returns `KUKSA_STATUS_UNIMPLEMENTED`; use `kuksa_client_subscribe()` instead.
///
/// # Safety
/// `out_subscription` may be `NULL` or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_subscribe(
    _client: *mut KuksaClient,
    _paths: *const *const c_char,
    _paths_len: usize,
    _callback: KuksaV1SubscribeCallback,
    _user_data: *mut c_void,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_subscription.as_mut() } {
        *out = ptr::null_mut();
    }
    fail(
        KuksaStatus::Unimplemented,
        "Stream conversion to v1 is unimplemented in kuksa-rust-sdk; use kuksa_client_subscribe instead",
    )
}

/// Calls `ClientTraitV1::set_target_values` on a `kuksa.val.v2` client (via `batch_actuate`).
///
/// # Safety
/// `client` must be non-NULL. If `len > 0`, `datapoints` must point to at least `len` valid items.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_set_target_values(
    client: *mut KuksaClient,
    datapoints: *const KuksaV1NamedDatapointInput,
    len: usize,
) -> KuksaStatus {
    use crate::kuksa::common::conversion::ConvertToV2;
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let map = match unsafe { v1::c_v1_map_to_proto(datapoints, len) } {
        Ok(m) => m,
        Err(status) => return fail(status, "Invalid datapoints input"),
    };
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .batch_actuate(map.convert_to_v2())
            .await
    }) {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Calls `ClientTraitV1::get_metadata` on a `kuksa.val.v2` client (via `list_metadata`).
///
/// Free `*out_entries` with `kuksa_v1_data_entry_array_free()`.
///
/// # Safety
/// `client` and `out_entries` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_v1_get_metadata(
    client: *mut KuksaClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
    use crate::kuksa::common::conversion::{ConvertToV1, ConvertToV2};
    clear_last_error();
    if let Some(out) = unsafe { out_entries.as_mut() } {
        *out = KuksaV1DataEntryArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_entries.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_entries pointer is null");
    };
    let path_ptrs = match unsafe { c_slice(paths, paths_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "paths pointer is null"),
    };
    let mut path_vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        match unsafe { c_str_to_string(p) } {
            Ok(s) => path_vec.push(s),
            Err(status) => return fail(status, "Invalid signal path"),
        }
    }
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .list_metadata(path_vec.convert_to_v2())
            .await
    }) {
        Ok(list) => {
            *out = v1::v1_entries_to_c(list.convert_to_v1());
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Cancels an active subscription, waits for its background task to exit, and frees the handle.
///
/// Must NOT be called from inside the subscription's own callback. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `subscription` must be `NULL` or a pointer returned by any `kuksa_*_subscribe*()` call that has
/// not yet been freed.
#[no_mangle]
pub unsafe extern "C" fn kuksa_subscription_free(subscription: *mut KuksaSubscription) {
    if !subscription.is_null() {
        drop(unsafe { Box::from_raw(subscription) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v2_proto::{value::TypedValue, Datapoint, Value};
    use std::ffi::CStr;

    #[test]
    fn test_client_lifecycle_and_uri() {
        unsafe {
            let uri = c"http://127.0.0.1:55555";
            let client = kuksa_client_new(uri.as_ptr());
            assert!(!client.is_null());
            assert!(!kuksa_client_is_connected(client));

            let returned = kuksa_client_get_uri(client);
            assert!(!returned.is_null());
            assert_eq!(
                CStr::from_ptr(returned).to_str().unwrap(),
                "http://127.0.0.1:55555/"
            );
            kuksa_string_free(returned);

            let status = kuksa_client_set_access_token(client, c"dummy.jwt.token".as_ptr());
            assert_eq!(status, KuksaStatus::Ok);

            kuksa_client_free(client);
        }
    }

    #[test]
    fn test_v1_and_sdv_client_lifecycle() {
        unsafe {
            let v1_client = kuksa_v1_client_new(c"http://127.0.0.1:55555".as_ptr());
            assert!(!v1_client.is_null());
            assert!(!kuksa_v1_client_is_connected(v1_client));
            assert_eq!(
                kuksa_v1_client_set_access_token(v1_client, c"tok".as_ptr()),
                KuksaStatus::Ok
            );
            let uri = kuksa_v1_client_get_uri(v1_client);
            assert_eq!(
                CStr::from_ptr(uri).to_str().unwrap(),
                "http://127.0.0.1:55555/"
            );
            kuksa_string_free(uri);
            kuksa_v1_client_free(v1_client);

            let sdv_client = kuksa_sdv_client_new(c"http://127.0.0.1:55555".as_ptr());
            assert!(!sdv_client.is_null());
            assert!(!kuksa_sdv_client_is_connected(sdv_client));
            assert_eq!(
                kuksa_sdv_client_set_access_token(sdv_client, c"tok".as_ptr()),
                KuksaStatus::Ok
            );
            let uri = kuksa_sdv_client_get_uri(sdv_client);
            assert_eq!(
                CStr::from_ptr(uri).to_str().unwrap(),
                "http://127.0.0.1:55555/"
            );
            kuksa_string_free(uri);
            kuksa_sdv_client_free(sdv_client);
        }
    }

    #[test]
    fn test_to_uri_and_descriptors_and_v1_parsers() {
        unsafe {
            let mut out_uri: *mut c_char = ptr::null_mut();
            assert_eq!(
                kuksa_to_uri(c"127.0.0.1:55555".as_ptr(), &mut out_uri),
                KuksaStatus::Ok
            );
            assert_eq!(
                CStr::from_ptr(out_uri).to_str().unwrap(),
                "http://127.0.0.1:55555/"
            );
            kuksa_string_free(out_uri);

            assert!(kuksa_v1_file_descriptor_set().len > 0);
            assert!(kuksa_v2_file_descriptor_set().len > 0);
            assert!(kuksa_sdv_file_descriptor_set().len > 0);

            let mut dt = KuksaDataType::Unspecified;
            assert_eq!(
                kuksa_v1_data_type_from_str(c"float".as_ptr(), &mut dt),
                KuksaStatus::Ok
            );
            assert_eq!(dt, KuksaDataType::Float);

            let mut parsed_val = KuksaValue::default();
            assert_eq!(
                kuksa_v1_value_parse(KuksaDataType::Float, c"12.5".as_ptr(), &mut parsed_val),
                KuksaStatus::Ok
            );
            assert_eq!(parsed_val.kind, KuksaValueKind::Float);
            kuksa_value_free(&mut parsed_val);
        }
    }

    #[test]
    fn test_unimplemented_endpoints_return_status_without_panic() {
        unsafe {
            assert_eq!(
                kuksa_client_provide_actuation(ptr::null_mut(), c"Vehicle.Speed".as_ptr()),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_client_v1_get_target_values(ptr::null_mut(), ptr::null(), 0, ptr::null_mut()),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_client_v1_subscribe_target_values(
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    None,
                    ptr::null_mut(),
                    ptr::null_mut()
                ),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_client_v1_subscribe_current_values(
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    None,
                    ptr::null_mut(),
                    ptr::null_mut()
                ),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_client_v1_subscribe(
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    None,
                    ptr::null_mut(),
                    ptr::null_mut()
                ),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_v1_client_sdv_get_metadata(ptr::null_mut(), ptr::null(), 0, ptr::null_mut()),
                KuksaStatus::Unimplemented
            );
            assert_eq!(
                kuksa_v1_client_sdv_subscribe(ptr::null_mut(), ptr::null(), ptr::null_mut()),
                KuksaStatus::Unimplemented
            );
        }
    }

    #[test]
    fn test_null_and_invalid_uri_errors() {
        unsafe {
            assert!(kuksa_client_new(ptr::null()).is_null());
            assert!(!kuksa_last_error_message().is_null());

            assert!(kuksa_client_new(c"not a valid uri :// :::".as_ptr()).is_null());
            assert!(!kuksa_last_error_message().is_null());

            let mut dp = KuksaDatapoint::default();
            let mut has_dp = true;
            assert_eq!(
                kuksa_client_get_value(
                    ptr::null_mut(),
                    c"Vehicle.Speed".as_ptr(),
                    &mut dp,
                    &mut has_dp
                ),
                KuksaStatus::NullPointer
            );
            assert!(!has_dp);
        }
    }

    #[test]
    fn test_value_roundtrip_scalars_and_arrays() {
        unsafe {
            // Scalar float
            let orig_float = Value {
                typed_value: Some(TypedValue::Float(42.5)),
            };
            let mut c_float = proto_value_to_c(Some(orig_float));
            assert_eq!(c_float.kind, KuksaValueKind::Float);
            assert_eq!(
                c_value_to_proto(&c_float).unwrap().typed_value,
                Some(TypedValue::Float(42.5))
            );
            kuksa_value_free(&mut c_float);
            assert_eq!(c_float.kind, KuksaValueKind::None);

            // String
            let orig_str = Value {
                typed_value: Some(TypedValue::String("hello".to_owned())),
            };
            let mut c_str = proto_value_to_c(Some(orig_str));
            assert_eq!(c_str.kind, KuksaValueKind::String);
            assert_eq!(
                c_value_to_proto(&c_str).unwrap().typed_value,
                Some(TypedValue::String("hello".to_owned()))
            );
            kuksa_value_free(&mut c_str);
            assert_eq!(c_str.kind, KuksaValueKind::None);

            // String array
            let orig_arr = Value {
                typed_value: Some(TypedValue::StringArray(crate::v2_proto::StringArray {
                    values: vec!["a".to_owned(), "b".to_owned()],
                })),
            };
            let mut c_arr = proto_value_to_c(Some(orig_arr));
            assert_eq!(c_arr.kind, KuksaValueKind::StringArray);
            let roundtrip = c_value_to_proto(&c_arr).unwrap();
            assert_eq!(
                roundtrip.typed_value,
                Some(TypedValue::StringArray(crate::v2_proto::StringArray {
                    values: vec!["a".to_owned(), "b".to_owned()],
                }))
            );
            kuksa_value_free(&mut c_arr);
            assert_eq!(c_arr.kind, KuksaValueKind::None);

            // Datapoint with timestamp
            let dp = Datapoint {
                timestamp: Some(prost_types::Timestamp {
                    seconds: 123,
                    nanos: 456,
                }),
                value: Some(Value {
                    typed_value: Some(TypedValue::Int32(-7)),
                }),
            };
            let mut c_dp = proto_datapoint_to_c(dp);
            assert!(c_dp.timestamp.has_value);
            assert_eq!(c_dp.timestamp.seconds, 123);
            assert_eq!(c_dp.timestamp.nanos, 456);
            assert_eq!(c_dp.value.kind, KuksaValueKind::Int32);
            kuksa_datapoint_free(&mut c_dp);
            assert!(!c_dp.timestamp.has_value);

            // SDV datapoint failure roundtrip
            let sdv_dp = crate::sdv_proto::Datapoint {
                timestamp: None,
                value: Some(crate::sdv_proto::datapoint::Value::FailureValue(
                    crate::sdv_proto::datapoint::Failure::NotAvailable as i32,
                )),
            };
            let mut c_sdv = sdv_datapoint_to_c(sdv_dp);
            assert!(c_sdv.has_failure);
            assert_eq!(c_sdv.failure, KuksaSdvFailure::NotAvailable);
            let rt_sdv = c_sdv_datapoint_to_proto(&c_sdv).unwrap();
            assert_eq!(
                rt_sdv.value,
                Some(crate::sdv_proto::datapoint::Value::FailureValue(
                    crate::sdv_proto::datapoint::Failure::NotAvailable as i32
                ))
            );
            kuksa_sdv_datapoint_free(&mut c_sdv);
        }
    }

    #[test]
    fn test_free_null_is_noop() {
        unsafe {
            kuksa_string_free(ptr::null_mut());
            kuksa_value_free(ptr::null_mut());
            kuksa_datapoint_free(ptr::null_mut());
            kuksa_datapoint_array_free(ptr::null_mut());
            kuksa_metadata_free(ptr::null_mut());
            kuksa_metadata_array_free(ptr::null_mut());
            kuksa_server_info_free(ptr::null_mut());
            kuksa_signal_id_array_free(ptr::null_mut());
            kuksa_subscription_free(ptr::null_mut());
            kuksa_provider_stream_free(ptr::null_mut());
            kuksa_client_free(ptr::null_mut());
            kuksa_v1_client_free(ptr::null_mut());
            kuksa_v1_data_entry_free(ptr::null_mut());
            kuksa_v1_data_entry_array_free(ptr::null_mut());
            kuksa_sdv_client_free(ptr::null_mut());
            kuksa_sdv_datapoint_free(ptr::null_mut());
            kuksa_sdv_named_datapoint_array_free(ptr::null_mut());
            kuksa_sdv_id_error_array_free(ptr::null_mut());
            kuksa_sdv_path_error_array_free(ptr::null_mut());
            kuksa_sdv_metadata_array_free(ptr::null_mut());
        }
    }

    #[test]
    fn test_status_string_non_null() {
        unsafe {
            let s = kuksa_status_string(KuksaStatus::Ok);
            assert_eq!(CStr::from_ptr(s).to_str().unwrap(), "OK");
            let u = kuksa_status_string(KuksaStatus::Unimplemented);
            assert_eq!(CStr::from_ptr(u).to_str().unwrap(), "Not implemented");
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_unix_socket_uri_and_publish_value() {
        use crate::v2_proto::val_server::{Val, ValServer};
        use crate::v2_proto::*;
        use std::sync::{Arc, Mutex as StdMutex};
        use tonic::{Request, Response, Status};

        // Verify to_uri accepts unix: URIs and rejects empty paths.
        let mut out_uri: *mut c_char = ptr::null_mut();
        unsafe {
            assert_eq!(
                kuksa_to_uri(c"unix:///run/kuksa/databroker.sock".as_ptr(), &mut out_uri),
                KuksaStatus::Ok
            );
            assert_eq!(
                CStr::from_ptr(out_uri).to_str().unwrap(),
                "unix://localhost/run/kuksa/databroker.sock"
            );
            kuksa_string_free(out_uri);

            assert_eq!(
                kuksa_to_uri(
                    c"unix://localhost/run/kuksa/databroker.sock".as_ptr(),
                    &mut out_uri
                ),
                KuksaStatus::Ok
            );
            assert_eq!(
                CStr::from_ptr(out_uri).to_str().unwrap(),
                "unix://localhost/run/kuksa/databroker.sock"
            );
            kuksa_string_free(out_uri);

            assert_eq!(
                kuksa_to_uri(c"unix:/run/kuksa/databroker.sock".as_ptr(), &mut out_uri),
                KuksaStatus::Ok
            );
            assert_eq!(
                CStr::from_ptr(out_uri).to_str().unwrap(),
                "unix://localhost/run/kuksa/databroker.sock"
            );
            kuksa_string_free(out_uri);

            assert_eq!(
                kuksa_to_uri(c"unix://".as_ptr(), &mut out_uri),
                KuksaStatus::InvalidArgument
            );
            assert_eq!(
                kuksa_to_uri(c"unix:///".as_ptr(), &mut out_uri),
                KuksaStatus::InvalidArgument
            );
            assert_eq!(
                kuksa_to_uri(c"unix:relative.sock".as_ptr(), &mut out_uri),
                KuksaStatus::InvalidArgument
            );
        }

        // Minimal mock VAL v2 server over a real Unix domain socket.
        struct MockVal {
            received: Arc<StdMutex<Option<(String, f32)>>>,
        }

        struct UnixIncoming(tokio::net::UnixListener);

        impl futures_core::Stream for UnixIncoming {
            type Item = std::io::Result<tokio::net::UnixStream>;
            fn poll_next(
                self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Option<Self::Item>> {
                self.0.poll_accept(cx).map(|res| Some(res.map(|(s, _)| s)))
            }
        }

        #[tonic::async_trait]
        impl Val for MockVal {
            type SubscribeStream = tonic::codegen::tokio_stream::wrappers::ReceiverStream<
                Result<SubscribeResponse, Status>,
            >;
            type SubscribeByIdStream = tonic::codegen::tokio_stream::wrappers::ReceiverStream<
                Result<SubscribeByIdResponse, Status>,
            >;
            type OpenProviderStreamStream = tonic::codegen::tokio_stream::wrappers::ReceiverStream<
                Result<OpenProviderStreamResponse, Status>,
            >;

            async fn get_value(
                &self,
                _: Request<GetValueRequest>,
            ) -> Result<Response<GetValueResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn get_values(
                &self,
                _: Request<GetValuesRequest>,
            ) -> Result<Response<GetValuesResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn subscribe(
                &self,
                _: Request<SubscribeRequest>,
            ) -> Result<Response<Self::SubscribeStream>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn subscribe_by_id(
                &self,
                _: Request<SubscribeByIdRequest>,
            ) -> Result<Response<Self::SubscribeByIdStream>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn actuate(
                &self,
                _: Request<ActuateRequest>,
            ) -> Result<Response<ActuateResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn actuate_stream(
                &self,
                _: Request<tonic::Streaming<ActuateRequest>>,
            ) -> Result<Response<ActuateResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn batch_actuate(
                &self,
                _: Request<BatchActuateRequest>,
            ) -> Result<Response<BatchActuateResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn list_metadata(
                &self,
                _: Request<ListMetadataRequest>,
            ) -> Result<Response<ListMetadataResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn publish_value(
                &self,
                req: Request<PublishValueRequest>,
            ) -> Result<Response<PublishValueResponse>, Status> {
                let inner = req.into_inner();
                let path = match inner.signal_id.and_then(|s| s.signal) {
                    Some(signal_id::Signal::Path(p)) => p,
                    _ => return Err(Status::invalid_argument("expected path")),
                };
                let speed = match inner
                    .data_point
                    .and_then(|dp| dp.value)
                    .and_then(|v| v.typed_value)
                {
                    Some(value::TypedValue::Float(f)) => f,
                    _ => return Err(Status::invalid_argument("expected float")),
                };
                *self.received.lock().unwrap() = Some((path, speed));
                Ok(Response::new(PublishValueResponse {}))
            }
            async fn open_provider_stream(
                &self,
                _: Request<tonic::Streaming<OpenProviderStreamRequest>>,
            ) -> Result<Response<Self::OpenProviderStreamStream>, Status> {
                Err(Status::unimplemented("unused"))
            }
            async fn get_server_info(
                &self,
                _: Request<GetServerInfoRequest>,
            ) -> Result<Response<GetServerInfoResponse>, Status> {
                Err(Status::unimplemented("unused"))
            }
        }

        let sock_path =
            std::env::temp_dir().join(format!("kuksa-ffi-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock_path);

        let received = Arc::new(StdMutex::new(None));
        let received_srv = Arc::clone(&received);
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let sock_srv = sock_path.clone();

        let handle = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let listener = tokio::net::UnixListener::bind(&sock_srv).unwrap();
                let incoming = UnixIncoming(listener);
                let _ = ready_tx.send(());
                tonic::transport::Server::builder()
                    .serve_with_incoming_shutdown(
                        ValServer::new(MockVal {
                            received: received_srv,
                        }),
                        incoming,
                        async {
                            let _ = stop_rx.await;
                        },
                    )
                    .await
                    .unwrap();
            });
        });

        ready_rx.recv().unwrap();

        let uri_str = CString::new(format!("unix://{}", sock_path.display())).unwrap();
        unsafe {
            let client = kuksa_client_new(uri_str.as_ptr());
            assert!(!client.is_null());

            let speed = KuksaValue {
                kind: KuksaValueKind::Float,
                data: KuksaValueData { float_val: 42.5 },
            };
            let status = kuksa_client_publish_value(client, c"Vehicle.Speed".as_ptr(), &speed);
            assert_eq!(status, KuksaStatus::Ok);
            assert!(kuksa_client_is_connected(client));
            kuksa_client_free(client);
        }

        let _ = stop_tx.send(());
        handle.join().unwrap();
        let _ = std::fs::remove_file(&sock_path);

        assert_eq!(
            *received.lock().unwrap(),
            Some(("Vehicle.Speed".to_owned(), 42.5))
        );
    }
}
