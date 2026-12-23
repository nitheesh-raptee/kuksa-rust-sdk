/*
 * *******************************************************************************
 *  Copyright (c) 2025 Contributors to the Eclipse Foundation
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

use crate::kuksa::common::{to_uri, ClientTraitV2};
use crate::kuksa::val::v2::KuksaClientV2;
use crate::proto::kuksa::val::v2::{value::TypedValue, Value};
use std::ffi::{c_char, CStr, CString};
use std::ptr;
use tokio::runtime::Runtime;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KuksaValueKind {
    None = 0,
    Bool = 1,
    Int32 = 2,
    Int64 = 3,
    Uint32 = 4,
    Uint64 = 5,
    Float = 6,
    Double = 7,
    String = 8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union KuksaValueData {
    pub boolean: bool,
    pub int32_value: i32,
    pub int64_value: i64,
    pub uint32_value: u32,
    pub uint64_value: u64,
    pub float_value: f32,
    pub double_value: f64,
    pub string_value: *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaValue {
    pub kind: KuksaValueKind,
    pub data: KuksaValueData,
}

impl Default for KuksaValue {
    fn default() -> Self {
        Self {
            kind: KuksaValueKind::None,
            data: KuksaValueData { uint64_value: 0 },
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KuksaStatus {
    Ok = 0,
    InvalidArgument = 1,
    ClientError = 2,
    UnsupportedValue = 3,
}

pub struct KuksaClient {
    runtime: Runtime,
    client: KuksaClientV2,
}

fn write_error(error: *mut *mut c_char, message: &str) {
    if !error.is_null() {
        let sanitized = message.replace('\0', "\\0");
        let value = CString::new(sanitized).expect("interior nul bytes were replaced");
        unsafe {
            *error = value.into_raw();
        }
    }
}

fn clear_error(error: *mut *mut c_char) {
    if !error.is_null() {
        unsafe {
            *error = ptr::null_mut();
        }
    }
}

unsafe fn required_string(value: *const c_char) -> Result<String, KuksaStatus> {
    if value.is_null() {
        return Err(KuksaStatus::InvalidArgument);
    }
    CStr::from_ptr(value)
        .to_str()
        .map(str::to_owned)
        .map_err(|_| KuksaStatus::InvalidArgument)
}

fn to_proto_value(value: KuksaValue) -> Result<Value, KuksaStatus> {
    let typed_value = unsafe {
        match value.kind {
            KuksaValueKind::Bool => TypedValue::Bool(value.data.boolean),
            KuksaValueKind::Int32 => TypedValue::Int32(value.data.int32_value),
            KuksaValueKind::Int64 => TypedValue::Int64(value.data.int64_value),
            KuksaValueKind::Uint32 => TypedValue::Uint32(value.data.uint32_value),
            KuksaValueKind::Uint64 => TypedValue::Uint64(value.data.uint64_value),
            KuksaValueKind::Float => TypedValue::Float(value.data.float_value),
            KuksaValueKind::Double => TypedValue::Double(value.data.double_value),
            KuksaValueKind::String => {
                let string = value.data.string_value;
                if string.is_null() {
                    return Err(KuksaStatus::InvalidArgument);
                }
                TypedValue::String(
                    CStr::from_ptr(string)
                        .to_str()
                        .map_err(|_| KuksaStatus::InvalidArgument)?
                        .to_owned(),
                )
            }
            KuksaValueKind::None => return Err(KuksaStatus::InvalidArgument),
        }
    };
    Ok(Value {
        typed_value: Some(typed_value),
    })
}

fn from_proto_value(value: Value) -> Result<KuksaValue, KuksaStatus> {
    let Some(typed_value) = value.typed_value else {
        return Ok(KuksaValue::default());
    };
    let (kind, data) = match typed_value {
        TypedValue::Bool(value) => (KuksaValueKind::Bool, KuksaValueData { boolean: value }),
        TypedValue::Int32(value) => (KuksaValueKind::Int32, KuksaValueData { int32_value: value }),
        TypedValue::Int64(value) => (KuksaValueKind::Int64, KuksaValueData { int64_value: value }),
        TypedValue::Uint32(value) => (
            KuksaValueKind::Uint32,
            KuksaValueData {
                uint32_value: value,
            },
        ),
        TypedValue::Uint64(value) => (
            KuksaValueKind::Uint64,
            KuksaValueData {
                uint64_value: value,
            },
        ),
        TypedValue::Float(value) => (KuksaValueKind::Float, KuksaValueData { float_value: value }),
        TypedValue::Double(value) => (
            KuksaValueKind::Double,
            KuksaValueData {
                double_value: value,
            },
        ),
        TypedValue::String(value) => {
            let value = CString::new(value).map_err(|_| KuksaStatus::UnsupportedValue)?;
            (
                KuksaValueKind::String,
                KuksaValueData {
                    string_value: value.into_raw(),
                },
            )
        }
        TypedValue::StringArray(_)
        | TypedValue::BoolArray(_)
        | TypedValue::Int32Array(_)
        | TypedValue::Int64Array(_)
        | TypedValue::Uint32Array(_)
        | TypedValue::Uint64Array(_)
        | TypedValue::FloatArray(_)
        | TypedValue::DoubleArray(_) => return Err(KuksaStatus::UnsupportedValue),
    };
    Ok(KuksaValue { kind, data })
}

#[no_mangle]
/// Create a v2 client handle for a server URI.
///
/// # Safety
/// `host` must be a valid NUL-terminated string. `output` and a non-null `error`
/// must point to writable pointer storage.
pub unsafe extern "C" fn kuksa_client_new(
    host: *const c_char,
    output: *mut *mut KuksaClient,
    error: *mut *mut c_char,
) -> KuksaStatus {
    clear_error(error);
    if output.is_null() {
        write_error(error, "output client pointer is null");
        return KuksaStatus::InvalidArgument;
    }
    *output = ptr::null_mut();
    let host = match required_string(host) {
        Ok(host) => host,
        Err(_) => {
            write_error(error, "host must be a non-null UTF-8 string");
            return KuksaStatus::InvalidArgument;
        }
    };
    let uri = match to_uri(host) {
        Ok(uri) => uri,
        Err(message) => {
            write_error(error, &message);
            return KuksaStatus::InvalidArgument;
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            write_error(error, &err.to_string());
            return KuksaStatus::ClientError;
        }
    };
    let client = KuksaClientV2::new(uri);
    *output = Box::into_raw(Box::new(KuksaClient { runtime, client }));
    KuksaStatus::Ok
}

#[no_mangle]
/// Destroy a client handle returned by `kuksa_client_new`.
///
/// # Safety
/// `client` must be null or a live handle returned by `kuksa_client_new`.
pub unsafe extern "C" fn kuksa_client_destroy(client: *mut KuksaClient) {
    if !client.is_null() {
        drop(Box::from_raw(client));
    }
}

#[no_mangle]
/// Connect the client to its configured server.
///
/// # Safety
/// `client` must be null or a live handle returned by `kuksa_client_new`. A
/// non-null `error` must point to writable pointer storage.
pub unsafe extern "C" fn kuksa_client_connect(
    client: *mut KuksaClient,
    error: *mut *mut c_char,
) -> KuksaStatus {
    clear_error(error);
    let Some(client) = client.as_mut() else {
        write_error(error, "client pointer is null");
        return KuksaStatus::InvalidArgument;
    };
    match client
        .runtime
        .block_on(client.client.basic_client.try_connect())
    {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => {
            write_error(error, &err.to_string());
            KuksaStatus::ClientError
        }
    }
}

#[no_mangle]
/// Configure the bearer access token used by this client.
///
/// # Safety
/// `client` must be null or a live handle returned by `kuksa_client_new`.
/// `token` must be a valid NUL-terminated string. A non-null `error` must point
/// to writable pointer storage.
pub unsafe extern "C" fn kuksa_client_set_access_token(
    client: *mut KuksaClient,
    token: *const c_char,
    error: *mut *mut c_char,
) -> KuksaStatus {
    clear_error(error);
    let Some(client) = client.as_mut() else {
        write_error(error, "client pointer is null");
        return KuksaStatus::InvalidArgument;
    };
    let token = match required_string(token) {
        Ok(token) => token,
        Err(_) => {
            write_error(error, "token must be a non-null UTF-8 string");
            return KuksaStatus::InvalidArgument;
        }
    };
    match client.client.basic_client.set_access_token(token) {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => {
            write_error(error, &err.to_string());
            KuksaStatus::InvalidArgument
        }
    }
}

#[no_mangle]
/// Read a v2 signal value.
///
/// # Safety
/// `client` must be null or a live handle returned by `kuksa_client_new`.
/// `path` must be a valid NUL-terminated string. A non-null `output` and
/// non-null `error` must point to writable storage.
pub unsafe extern "C" fn kuksa_client_get_value(
    client: *mut KuksaClient,
    path: *const c_char,
    output: *mut KuksaValue,
    error: *mut *mut c_char,
) -> KuksaStatus {
    clear_error(error);
    let Some(client) = client.as_mut() else {
        write_error(error, "client pointer is null");
        return KuksaStatus::InvalidArgument;
    };
    if output.is_null() {
        write_error(error, "output value pointer is null");
        return KuksaStatus::InvalidArgument;
    }
    *output = KuksaValue::default();
    let path = match required_string(path) {
        Ok(path) => path,
        Err(_) => {
            write_error(error, "path must be a non-null UTF-8 string");
            return KuksaStatus::InvalidArgument;
        }
    };
    let result = client.runtime.block_on(ClientTraitV2::get_value(
        &mut client.client,
        path.to_owned(),
    ));
    match result {
        Ok(Some(datapoint)) => match datapoint.value {
            Some(value) => match from_proto_value(value) {
                Ok(value) => {
                    *output = value;
                    KuksaStatus::Ok
                }
                Err(status) => {
                    write_error(
                        error,
                        "the returned value type is not supported by the C API",
                    );
                    status
                }
            },
            None => KuksaStatus::Ok,
        },
        Ok(None) => KuksaStatus::Ok,
        Err(err) => {
            write_error(error, &err.to_string());
            KuksaStatus::ClientError
        }
    }
}

#[no_mangle]
/// Publish a scalar v2 signal value.
///
/// # Safety
/// `client` must be null or a live handle returned by `kuksa_client_new`.
/// `path` must be a valid NUL-terminated string. If `value.kind` is `String`,
/// its string pointer must be a valid NUL-terminated string. A non-null `error`
/// must point to writable pointer storage.
pub unsafe extern "C" fn kuksa_client_publish_value(
    client: *mut KuksaClient,
    path: *const c_char,
    value: KuksaValue,
    error: *mut *mut c_char,
) -> KuksaStatus {
    clear_error(error);
    let Some(client) = client.as_mut() else {
        write_error(error, "client pointer is null");
        return KuksaStatus::InvalidArgument;
    };
    let path = match required_string(path) {
        Ok(path) => path,
        Err(_) => {
            write_error(error, "path must be a non-null UTF-8 string");
            return KuksaStatus::InvalidArgument;
        }
    };
    let value = match to_proto_value(value) {
        Ok(value) => value,
        Err(status) => {
            write_error(error, "value must contain a supported scalar value");
            return status;
        }
    };
    match client.runtime.block_on(ClientTraitV2::publish_value(
        &mut client.client,
        path.to_owned(),
        value,
    )) {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => {
            write_error(error, &err.to_string());
            KuksaStatus::ClientError
        }
    }
}

#[no_mangle]
/// Release a string owned by a value returned from `kuksa_client_get_value`.
///
/// # Safety
/// `value` must be null or point to a live value returned by
/// `kuksa_client_get_value`.
pub unsafe extern "C" fn kuksa_value_destroy(value: *mut KuksaValue) {
    let Some(value) = value.as_mut() else {
        return;
    };
    if value.kind == KuksaValueKind::String && !value.data.string_value.is_null() {
        drop(CString::from_raw(value.data.string_value));
    }
    *value = KuksaValue::default();
}

#[no_mangle]
/// Release an error string allocated by a C API function.
///
/// # Safety
/// `value` must be null or a string pointer returned by a C API function that
/// has not already been freed.
pub unsafe extern "C" fn kuksa_string_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::kuksa::val::v2::{BoolArray, StringArray};

    #[test]
    fn scalar_values_round_trip_through_ffi_representation() {
        let values = [
            Value {
                typed_value: Some(TypedValue::Bool(true)),
            },
            Value {
                typed_value: Some(TypedValue::Int32(-42)),
            },
            Value {
                typed_value: Some(TypedValue::Uint64(u64::MAX)),
            },
            Value {
                typed_value: Some(TypedValue::Double(3.5)),
            },
        ];

        for value in values {
            let ffi_value = from_proto_value(value.clone()).unwrap();
            let round_trip = to_proto_value(ffi_value).unwrap();
            assert_eq!(round_trip, value);
        }
    }

    #[test]
    fn strings_are_owned_by_the_ffi_value() {
        let value = Value {
            typed_value: Some(TypedValue::String("Vehicle.Speed".to_owned())),
        };
        let mut ffi_value = from_proto_value(value.clone()).unwrap();
        assert_eq!(to_proto_value(ffi_value).unwrap(), value);
        unsafe { kuksa_value_destroy(&mut ffi_value) };
        assert_eq!(ffi_value.kind, KuksaValueKind::None);
    }

    #[test]
    fn arrays_are_reported_as_unsupported() {
        let values = [
            Value {
                typed_value: Some(TypedValue::StringArray(StringArray { values: vec![] })),
            },
            Value {
                typed_value: Some(TypedValue::BoolArray(BoolArray { values: vec![] })),
            },
        ];
        for value in values {
            assert!(matches!(
                from_proto_value(value),
                Err(KuksaStatus::UnsupportedValue)
            ));
        }
    }

    #[test]
    fn strings_with_interior_nul_bytes_are_unsupported() {
        let value = Value {
            typed_value: Some(TypedValue::String("nul\0byte".to_owned())),
        };
        assert!(matches!(
            from_proto_value(value),
            Err(KuksaStatus::UnsupportedValue)
        ));
    }
}
