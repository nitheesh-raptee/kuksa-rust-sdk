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

use crate::kuksa::common::{to_uri, ClientError, ConnectionState, TokenError};
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

thread_local! {
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

/// Status codes returned by Kuksa C FFI functions.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaStatus {
    Ok = 0,
    NullPointer = 1,
    InvalidUtf8 = 2,
    InvalidArgument = 3,
    ConnectionError = 4,
    GrpcError = 5,
    FunctionError = 6,
    TlsError = 7,
    NotFound = 8,
    Unauthenticated = 9,
    PermissionDenied = 10,
    Unavailable = 11,
    InternalError = 12,
    Unimplemented = 13,
}

/// Connection state emitted by `kuksa_*_client_subscribe_to_connection_state`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaConnectionState {
    Connected = 0,
    Disconnected = 1,
}

impl From<ConnectionState> for KuksaConnectionState {
    fn from(state: ConnectionState) -> Self {
        match state {
            ConnectionState::Connected => Self::Connected,
            ConnectionState::Disconnected => Self::Disconnected,
        }
    }
}

/// Callback invoked when a client's connection state changes.
///
/// Invoked on a background thread; implementations must be thread-safe and must NOT free the
/// owning `KuksaSubscription` from inside the callback.
pub type KuksaConnectionStateCallback =
    Option<extern "C" fn(state: KuksaConnectionState, user_data: *mut c_void)>;

/// Read-only view over a static byte slice (such as a protobuf `FILE_DESCRIPTOR_SET`).
///
/// Do NOT free the returned `data` pointer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaByteSlice {
    pub data: *const u8,
    pub len: usize,
}

impl KuksaStatus {
    pub(crate) fn from_tonic_code(code: tonic::Code) -> Self {
        match code {
            tonic::Code::Ok => KuksaStatus::Ok,
            tonic::Code::InvalidArgument => KuksaStatus::InvalidArgument,
            tonic::Code::NotFound => KuksaStatus::NotFound,
            tonic::Code::Unauthenticated => KuksaStatus::Unauthenticated,
            tonic::Code::PermissionDenied => KuksaStatus::PermissionDenied,
            tonic::Code::Unavailable => KuksaStatus::Unavailable,
            tonic::Code::Unimplemented => KuksaStatus::Unimplemented,
            _ => KuksaStatus::GrpcError,
        }
    }

    pub(crate) fn from_client_error(err: &ClientError) -> Self {
        match err {
            ClientError::Connection(_) => KuksaStatus::ConnectionError,
            ClientError::Status(status) => Self::from_tonic_code(status.code()),
            ClientError::Function(_) => KuksaStatus::FunctionError,
        }
    }
}

pub(crate) fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

pub(crate) fn set_last_error(message: impl AsRef<str>) {
    let sanitized = message.as_ref().replace('\0', " ");
    let c_msg = CString::new(sanitized).unwrap_or_else(|_| CString::default());
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(c_msg);
    });
}

pub(crate) fn fail(status: KuksaStatus, message: impl AsRef<str>) -> KuksaStatus {
    set_last_error(message);
    status
}

pub(crate) fn fail_client_error(err: &ClientError) -> KuksaStatus {
    fail(KuksaStatus::from_client_error(err), err.to_string())
}

pub(crate) fn fail_token_error(err: &TokenError) -> KuksaStatus {
    fail(KuksaStatus::InvalidArgument, err.to_string())
}

/// Returns the last error message recorded on the calling thread, or `NULL` if no error occurred.
///
/// The returned pointer is owned by the library and remains valid only until the next `kuksa_*`
/// call on the same thread. Do NOT pass it to `kuksa_string_free()` or `free()`.
#[no_mangle]
pub extern "C" fn kuksa_last_error_message() -> *const c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
        Some(msg) => msg.as_ptr(),
        None => ptr::null(),
    })
}

/// Returns a static, human-readable description for the given status code.
///
/// The returned pointer must NOT be freed.
#[no_mangle]
pub extern "C" fn kuksa_status_string(status: KuksaStatus) -> *const c_char {
    let s = match status {
        KuksaStatus::Ok => c"OK",
        KuksaStatus::NullPointer => c"Null pointer argument",
        KuksaStatus::InvalidUtf8 => c"Invalid UTF-8 string",
        KuksaStatus::InvalidArgument => c"Invalid argument",
        KuksaStatus::ConnectionError => c"Connection error",
        KuksaStatus::GrpcError => c"gRPC error",
        KuksaStatus::FunctionError => c"Function error",
        KuksaStatus::TlsError => c"TLS configuration error",
        KuksaStatus::NotFound => c"Not found",
        KuksaStatus::Unauthenticated => c"Unauthenticated",
        KuksaStatus::PermissionDenied => c"Permission denied",
        KuksaStatus::Unavailable => c"Unavailable",
        KuksaStatus::InternalError => c"Internal error",
        KuksaStatus::Unimplemented => c"Not implemented",
    };
    s.as_ptr()
}

/// Parses and normalizes a server URI string using `kuksa::common::to_uri`.
///
/// On success, writes a heap-allocated C string to `*out_uri` that must be freed with
/// `kuksa_string_free()`.
///
/// # Safety
/// `uri` and `out_uri` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_to_uri(
    uri: *const c_char,
    out_uri: *mut *mut c_char,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_uri.as_mut() } {
        *out = ptr::null_mut();
    }
    let Some(out) = (unsafe { out_uri.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_uri pointer is null");
    };
    if uri.is_null() {
        return fail(KuksaStatus::NullPointer, "uri pointer is null");
    }
    let Ok(uri_str) = (unsafe { CStr::from_ptr(uri) }).to_str() else {
        return fail(KuksaStatus::InvalidUtf8, "uri is not valid UTF-8");
    };
    match to_uri(uri_str) {
        Ok(parsed) => {
            let s = parsed.to_string();
            let cstr = CString::new(s).unwrap_or_else(|_| CString::default());
            *out = cstr.into_raw();
            KuksaStatus::Ok
        }
        Err(err) => fail(KuksaStatus::InvalidArgument, err),
    }
}
