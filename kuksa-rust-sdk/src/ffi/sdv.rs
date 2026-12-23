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

//! C FFI bindings for `sdv.databroker.v1` (`SDVClient`, deprecated).

use crate::ffi::error::{
    clear_last_error, fail, fail_client_error, fail_token_error, KuksaByteSlice,
    KuksaConnectionStateCallback, KuksaStatus,
};
use crate::ffi::types::{
    c_slice, c_str_to_string, free_c_string, free_raw_slice, free_value_inner, string_to_c,
    vec_into_raw_parts, KuksaBoolArray, KuksaDoubleArray, KuksaFloatArray, KuksaInt32Array,
    KuksaInt64Array, KuksaStringArray, KuksaTimestamp, KuksaUint32Array, KuksaUint64Array,
    KuksaValue, KuksaValueData, KuksaValueKind,
};
use crate::ffi::{spawn_connection_state_listener, KuksaSubscription};
use crate::kuksa::common::{to_uri, SDVClientTraitV1};
use crate::sdv::databroker::v1::SDVClient;
use crate::sdv_proto::{
    self, allowed, datapoint, value_restriction, BoolArray, Datapoint, DoubleArray, FloatArray,
    Int32Array, Int64Array, Metadata, StringArray, Uint32Array, Uint64Array,
};
use prost_types::Timestamp;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr;
use std::slice;
use std::sync::mpsc;
use tokio::runtime::Runtime;
use tokio::sync::{oneshot, Mutex};

/// Data type matching `sdv.databroker.v1.DataType`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSdvDataType {
    String = 0,
    Bool = 1,
    Int8 = 2,
    Int16 = 3,
    Int32 = 4,
    Int64 = 5,
    Uint8 = 6,
    Uint16 = 7,
    Uint32 = 8,
    Uint64 = 9,
    Float = 10,
    Double = 11,
    StringArray = 20,
    BoolArray = 21,
    Int8Array = 22,
    Int16Array = 23,
    Int32Array = 24,
    Int64Array = 25,
    Uint8Array = 26,
    Uint16Array = 27,
    Uint32Array = 28,
    Uint64Array = 29,
    FloatArray = 30,
    DoubleArray = 31,
}

impl KuksaSdvDataType {
    fn from_proto(raw: i32) -> Self {
        match sdv_proto::DataType::try_from(raw) {
            Ok(sdv_proto::DataType::Bool) => Self::Bool,
            Ok(sdv_proto::DataType::Int8) => Self::Int8,
            Ok(sdv_proto::DataType::Int16) => Self::Int16,
            Ok(sdv_proto::DataType::Int32) => Self::Int32,
            Ok(sdv_proto::DataType::Int64) => Self::Int64,
            Ok(sdv_proto::DataType::Uint8) => Self::Uint8,
            Ok(sdv_proto::DataType::Uint16) => Self::Uint16,
            Ok(sdv_proto::DataType::Uint32) => Self::Uint32,
            Ok(sdv_proto::DataType::Uint64) => Self::Uint64,
            Ok(sdv_proto::DataType::Float) => Self::Float,
            Ok(sdv_proto::DataType::Double) => Self::Double,
            Ok(sdv_proto::DataType::StringArray) => Self::StringArray,
            Ok(sdv_proto::DataType::BoolArray) => Self::BoolArray,
            Ok(sdv_proto::DataType::Int8Array) => Self::Int8Array,
            Ok(sdv_proto::DataType::Int16Array) => Self::Int16Array,
            Ok(sdv_proto::DataType::Int32Array) => Self::Int32Array,
            Ok(sdv_proto::DataType::Int64Array) => Self::Int64Array,
            Ok(sdv_proto::DataType::Uint8Array) => Self::Uint8Array,
            Ok(sdv_proto::DataType::Uint16Array) => Self::Uint16Array,
            Ok(sdv_proto::DataType::Uint32Array) => Self::Uint32Array,
            Ok(sdv_proto::DataType::Uint64Array) => Self::Uint64Array,
            Ok(sdv_proto::DataType::FloatArray) => Self::FloatArray,
            Ok(sdv_proto::DataType::DoubleArray) => Self::DoubleArray,
            _ => Self::String,
        }
    }
}

/// Entry type matching `sdv.databroker.v1.EntryType`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSdvEntryType {
    Unspecified = 0,
    Sensor = 1,
    Actuator = 2,
    Attribute = 3,
}

impl KuksaSdvEntryType {
    fn from_proto(raw: i32) -> Self {
        match sdv_proto::EntryType::try_from(raw) {
            Ok(sdv_proto::EntryType::Sensor) => Self::Sensor,
            Ok(sdv_proto::EntryType::Actuator) => Self::Actuator,
            Ok(sdv_proto::EntryType::Attribute) => Self::Attribute,
            _ => Self::Unspecified,
        }
    }
}

/// Change type matching `sdv.databroker.v1.ChangeType`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSdvChangeType {
    Static = 0,
    OnChange = 1,
    Continuous = 2,
}

impl KuksaSdvChangeType {
    fn from_proto(raw: i32) -> Self {
        match sdv_proto::ChangeType::try_from(raw) {
            Ok(sdv_proto::ChangeType::OnChange) => Self::OnChange,
            Ok(sdv_proto::ChangeType::Continuous) => Self::Continuous,
            _ => Self::Static,
        }
    }
}

/// Error code matching `sdv.databroker.v1.DatapointError`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSdvDatapointError {
    UnknownDatapoint = 0,
    InvalidType = 1,
    AccessDenied = 2,
    InternalError = 3,
    OutOfBounds = 4,
}

impl KuksaSdvDatapointError {
    fn from_proto(raw: i32) -> Self {
        match sdv_proto::DatapointError::try_from(raw) {
            Ok(sdv_proto::DatapointError::InvalidType) => Self::InvalidType,
            Ok(sdv_proto::DatapointError::AccessDenied) => Self::AccessDenied,
            Ok(sdv_proto::DatapointError::InternalError) => Self::InternalError,
            Ok(sdv_proto::DatapointError::OutOfBounds) => Self::OutOfBounds,
            _ => Self::UnknownDatapoint,
        }
    }
}

/// Failure code matching `sdv.databroker.v1.Datapoint.Failure`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSdvFailure {
    InvalidValue = 0,
    NotAvailable = 1,
    UnknownDatapoint = 2,
    AccessDenied = 3,
    InternalError = 4,
}

impl KuksaSdvFailure {
    fn from_proto(raw: i32) -> Self {
        match datapoint::Failure::try_from(raw) {
            Ok(datapoint::Failure::NotAvailable) => Self::NotAvailable,
            Ok(datapoint::Failure::UnknownDatapoint) => Self::UnknownDatapoint,
            Ok(datapoint::Failure::AccessDenied) => Self::AccessDenied,
            Ok(datapoint::Failure::InternalError) => Self::InternalError,
            _ => Self::InvalidValue,
        }
    }
}

/// Datapoint matching `sdv.databroker.v1.Datapoint`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSdvDatapoint {
    pub timestamp: KuksaTimestamp,
    pub has_failure: bool,
    pub failure: KuksaSdvFailure,
    pub value: KuksaValue,
}

impl Default for KuksaSdvDatapoint {
    fn default() -> Self {
        Self {
            timestamp: KuksaTimestamp::default(),
            has_failure: false,
            failure: KuksaSdvFailure::InvalidValue,
            value: KuksaValue::default(),
        }
    }
}

/// Named datapoint entry returned by `sdv.databroker.v1` calls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSdvNamedDatapoint {
    pub path: *mut c_char,
    pub datapoint: KuksaSdvDatapoint,
}

/// Borrowed input entry for `sdv.databroker.v1` update/set calls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSdvNamedDatapointInput {
    pub path: *const c_char,
    pub datapoint: KuksaSdvDatapoint,
}

/// Array of `KuksaSdvNamedDatapoint` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvNamedDatapointArray {
    pub data: *mut KuksaSdvNamedDatapoint,
    pub len: usize,
}

impl Default for KuksaSdvNamedDatapointArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// `(id, error)` entry returned in `UpdateDatapointsReply`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvIdError {
    pub id: i32,
    pub error: KuksaSdvDatapointError,
}

/// Array of `KuksaSdvIdError` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvIdErrorArray {
    pub data: *mut KuksaSdvIdError,
    pub len: usize,
}

impl Default for KuksaSdvIdErrorArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// `(path, error)` entry returned in `SetDatapointsReply`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvPathError {
    pub path: *mut c_char,
    pub error: KuksaSdvDatapointError,
}

/// Array of `KuksaSdvPathError` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvPathErrorArray {
    pub data: *mut KuksaSdvPathError,
    pub len: usize,
}

impl Default for KuksaSdvPathErrorArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Signal metadata matching `sdv.databroker.v1.Metadata`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSdvMetadata {
    pub id: i32,
    pub entry_type: KuksaSdvEntryType,
    pub name: *mut c_char,
    pub data_type: KuksaSdvDataType,
    pub change_type: KuksaSdvChangeType,
    pub description: *mut c_char,
    pub allowed: KuksaValue,
    pub min: KuksaValue,
    pub max: KuksaValue,
}

impl Default for KuksaSdvMetadata {
    fn default() -> Self {
        Self {
            id: 0,
            entry_type: KuksaSdvEntryType::Unspecified,
            name: ptr::null_mut(),
            data_type: KuksaSdvDataType::String,
            change_type: KuksaSdvChangeType::Static,
            description: ptr::null_mut(),
            allowed: KuksaValue::default(),
            min: KuksaValue::default(),
            max: KuksaValue::default(),
        }
    }
}

/// Array of `KuksaSdvMetadata` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSdvMetadataArray {
    pub data: *mut KuksaSdvMetadata,
    pub len: usize,
}

impl Default for KuksaSdvMetadataArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Event delivered to `KuksaSdvSubscribeCallback`.
///
/// All pointers inside this event are owned by the library and valid only for the duration of the
/// callback invocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSdvSubscribeEvent {
    pub status: KuksaStatus,
    pub error_message: *const c_char,
    pub fields: *mut KuksaSdvNamedDatapoint,
    pub len: usize,
}

/// Callback invoked on subscription updates or stream errors for `kuksa_sdv_client_subscribe`.
pub type KuksaSdvSubscribeCallback =
    Option<extern "C" fn(event: *const KuksaSdvSubscribeEvent, user_data: *mut c_void)>;

/// Opaque handle to a deprecated `sdv.databroker.v1` client and its Tokio runtime.
pub struct KuksaSdvClient {
    runtime: Runtime,
    inner: Mutex<SDVClient>,
}

// ---- Conversion helpers (shared with `ffi::v1` for `SDVClientTraitV1`) ----

pub(crate) fn sdv_datapoint_to_c(dp: Datapoint) -> KuksaSdvDatapoint {
    let timestamp = dp.timestamp.into();
    let Some(val) = dp.value else {
        return KuksaSdvDatapoint {
            timestamp,
            ..KuksaSdvDatapoint::default()
        };
    };
    match val {
        datapoint::Value::FailureValue(code) => KuksaSdvDatapoint {
            timestamp,
            has_failure: true,
            failure: KuksaSdvFailure::from_proto(code),
            value: KuksaValue::default(),
        },
        datapoint::Value::StringValue(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::String,
                data: KuksaValueData {
                    string_val: string_to_c(v),
                },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::BoolValue(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Bool,
                data: KuksaValueData { bool_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::Int32Value(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Int32,
                data: KuksaValueData { int32_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::Int64Value(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Int64,
                data: KuksaValueData { int64_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::Uint32Value(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Uint32,
                data: KuksaValueData { uint32_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::Uint64Value(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Uint64,
                data: KuksaValueData { uint64_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::FloatValue(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Float,
                data: KuksaValueData { float_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::DoubleValue(v) => KuksaSdvDatapoint {
            timestamp,
            value: KuksaValue {
                kind: KuksaValueKind::Double,
                data: KuksaValueData { double_val: v },
            },
            ..KuksaSdvDatapoint::default()
        },
        datapoint::Value::StringArray(arr) => {
            let ptrs: Vec<*mut c_char> = arr.values.into_iter().map(string_to_c).collect();
            let (data, len) = vec_into_raw_parts(ptrs);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::StringArray,
                    data: KuksaValueData {
                        string_array: KuksaStringArray { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::BoolArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::BoolArray,
                    data: KuksaValueData {
                        bool_array: KuksaBoolArray { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::Int32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::Int32Array,
                    data: KuksaValueData {
                        int32_array: KuksaInt32Array { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::Int64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::Int64Array,
                    data: KuksaValueData {
                        int64_array: KuksaInt64Array { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::Uint32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::Uint32Array,
                    data: KuksaValueData {
                        uint32_array: KuksaUint32Array { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::Uint64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::Uint64Array,
                    data: KuksaValueData {
                        uint64_array: KuksaUint64Array { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::FloatArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::FloatArray,
                    data: KuksaValueData {
                        float_array: KuksaFloatArray { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
        datapoint::Value::DoubleArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaSdvDatapoint {
                timestamp,
                value: KuksaValue {
                    kind: KuksaValueKind::DoubleArray,
                    data: KuksaValueData {
                        double_array: KuksaDoubleArray { data, len },
                    },
                },
                ..KuksaSdvDatapoint::default()
            }
        }
    }
}

pub(crate) unsafe fn c_sdv_datapoint_to_proto(
    dp: &KuksaSdvDatapoint,
) -> Result<Datapoint, KuksaStatus> {
    let timestamp = dp.timestamp.has_value.then_some(Timestamp {
        seconds: dp.timestamp.seconds,
        nanos: dp.timestamp.nanos,
    });
    if dp.has_failure {
        return Ok(Datapoint {
            timestamp,
            value: Some(datapoint::Value::FailureValue(dp.failure as i32)),
        });
    }
    let value = match dp.value.kind {
        KuksaValueKind::None => None,
        KuksaValueKind::String => Some(datapoint::Value::StringValue(unsafe {
            c_str_to_string(dp.value.data.string_val)
        }?)),
        KuksaValueKind::Bool => Some(datapoint::Value::BoolValue(unsafe {
            dp.value.data.bool_val
        })),
        KuksaValueKind::Int32 => Some(datapoint::Value::Int32Value(unsafe {
            dp.value.data.int32_val
        })),
        KuksaValueKind::Int64 => Some(datapoint::Value::Int64Value(unsafe {
            dp.value.data.int64_val
        })),
        KuksaValueKind::Uint32 => Some(datapoint::Value::Uint32Value(unsafe {
            dp.value.data.uint32_val
        })),
        KuksaValueKind::Uint64 => Some(datapoint::Value::Uint64Value(unsafe {
            dp.value.data.uint64_val
        })),
        KuksaValueKind::Float => Some(datapoint::Value::FloatValue(unsafe {
            dp.value.data.float_val
        })),
        KuksaValueKind::Double => Some(datapoint::Value::DoubleValue(unsafe {
            dp.value.data.double_val
        })),
        KuksaValueKind::StringArray => {
            let arr = unsafe { dp.value.data.string_array };
            let ptrs = unsafe { c_slice(arr.data, arr.len) }?;
            let mut values = Vec::with_capacity(ptrs.len());
            for &p in ptrs {
                values.push(unsafe { c_str_to_string(p) }?);
            }
            Some(datapoint::Value::StringArray(StringArray { values }))
        }
        KuksaValueKind::BoolArray => {
            let arr = unsafe { dp.value.data.bool_array };
            Some(datapoint::Value::BoolArray(BoolArray {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::Int32Array => {
            let arr = unsafe { dp.value.data.int32_array };
            Some(datapoint::Value::Int32Array(Int32Array {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::Int64Array => {
            let arr = unsafe { dp.value.data.int64_array };
            Some(datapoint::Value::Int64Array(Int64Array {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::Uint32Array => {
            let arr = unsafe { dp.value.data.uint32_array };
            Some(datapoint::Value::Uint32Array(Uint32Array {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::Uint64Array => {
            let arr = unsafe { dp.value.data.uint64_array };
            Some(datapoint::Value::Uint64Array(Uint64Array {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::FloatArray => {
            let arr = unsafe { dp.value.data.float_array };
            Some(datapoint::Value::FloatArray(FloatArray {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
        KuksaValueKind::DoubleArray => {
            let arr = unsafe { dp.value.data.double_array };
            Some(datapoint::Value::DoubleArray(DoubleArray {
                values: unsafe { c_slice(arr.data, arr.len) }?.to_vec(),
            }))
        }
    };
    Ok(Datapoint { timestamp, value })
}

pub(crate) unsafe fn c_sdv_map_to_proto(
    entries: *const KuksaSdvNamedDatapointInput,
    len: usize,
) -> Result<HashMap<String, Datapoint>, KuksaStatus> {
    let slice = unsafe { c_slice(entries, len) }?;
    let mut map = HashMap::with_capacity(slice.len());
    for entry in slice {
        let path = unsafe { c_str_to_string(entry.path) }?;
        let dp = unsafe { c_sdv_datapoint_to_proto(&entry.datapoint) }?;
        map.insert(path, dp);
    }
    Ok(map)
}

pub(crate) fn sdv_map_to_c(map: HashMap<String, Datapoint>) -> KuksaSdvNamedDatapointArray {
    let items: Vec<KuksaSdvNamedDatapoint> = map
        .into_iter()
        .map(|(path, dp)| KuksaSdvNamedDatapoint {
            path: string_to_c(path),
            datapoint: sdv_datapoint_to_c(dp),
        })
        .collect();
    let (data, len) = vec_into_raw_parts(items);
    KuksaSdvNamedDatapointArray { data, len }
}

pub(crate) fn sdv_id_errors_to_c(errors: HashMap<i32, i32>) -> KuksaSdvIdErrorArray {
    let items: Vec<KuksaSdvIdError> = errors
        .into_iter()
        .map(|(id, err)| KuksaSdvIdError {
            id,
            error: KuksaSdvDatapointError::from_proto(err),
        })
        .collect();
    let (data, len) = vec_into_raw_parts(items);
    KuksaSdvIdErrorArray { data, len }
}

pub(crate) fn sdv_path_errors_to_c(errors: HashMap<String, i32>) -> KuksaSdvPathErrorArray {
    let items: Vec<KuksaSdvPathError> = errors
        .into_iter()
        .map(|(path, err)| KuksaSdvPathError {
            path: string_to_c(path),
            error: KuksaSdvDatapointError::from_proto(err),
        })
        .collect();
    let (data, len) = vec_into_raw_parts(items);
    KuksaSdvPathErrorArray { data, len }
}

fn sdv_allowed_to_c(a: Option<sdv_proto::Allowed>) -> KuksaValue {
    let Some(values) = a.and_then(|x| x.values) else {
        return KuksaValue::default();
    };
    match values {
        allowed::Values::StringValues(arr) => {
            let ptrs: Vec<*mut c_char> = arr.values.into_iter().map(string_to_c).collect();
            let (data, len) = vec_into_raw_parts(ptrs);
            KuksaValue {
                kind: KuksaValueKind::StringArray,
                data: KuksaValueData {
                    string_array: KuksaStringArray { data, len },
                },
            }
        }
        allowed::Values::Int32Values(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int32Array,
                data: KuksaValueData {
                    int32_array: KuksaInt32Array { data, len },
                },
            }
        }
        allowed::Values::Int64Values(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int64Array,
                data: KuksaValueData {
                    int64_array: KuksaInt64Array { data, len },
                },
            }
        }
        allowed::Values::Uint32Values(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint32Array,
                data: KuksaValueData {
                    uint32_array: KuksaUint32Array { data, len },
                },
            }
        }
        allowed::Values::Uint64Values(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint64Array,
                data: KuksaValueData {
                    uint64_array: KuksaUint64Array { data, len },
                },
            }
        }
        allowed::Values::FloatValues(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::FloatArray,
                data: KuksaValueData {
                    float_array: KuksaFloatArray { data, len },
                },
            }
        }
        allowed::Values::DoubleValues(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::DoubleArray,
                data: KuksaValueData {
                    double_array: KuksaDoubleArray { data, len },
                },
            }
        }
    }
}

fn sdv_restriction_to_c(r: Option<sdv_proto::ValueRestriction>) -> KuksaValue {
    let Some(tv) = r.and_then(|x| x.typed_value) else {
        return KuksaValue::default();
    };
    match tv {
        value_restriction::TypedValue::String(v) => KuksaValue {
            kind: KuksaValueKind::String,
            data: KuksaValueData {
                string_val: string_to_c(v),
            },
        },
        value_restriction::TypedValue::Bool(v) => KuksaValue {
            kind: KuksaValueKind::Bool,
            data: KuksaValueData { bool_val: v },
        },
        value_restriction::TypedValue::Int32(v) => KuksaValue {
            kind: KuksaValueKind::Int32,
            data: KuksaValueData { int32_val: v },
        },
        value_restriction::TypedValue::Int64(v) => KuksaValue {
            kind: KuksaValueKind::Int64,
            data: KuksaValueData { int64_val: v },
        },
        value_restriction::TypedValue::Uint32(v) => KuksaValue {
            kind: KuksaValueKind::Uint32,
            data: KuksaValueData { uint32_val: v },
        },
        value_restriction::TypedValue::Uint64(v) => KuksaValue {
            kind: KuksaValueKind::Uint64,
            data: KuksaValueData { uint64_val: v },
        },
        value_restriction::TypedValue::Float(v) => KuksaValue {
            kind: KuksaValueKind::Float,
            data: KuksaValueData { float_val: v },
        },
        value_restriction::TypedValue::Double(v) => KuksaValue {
            kind: KuksaValueKind::Double,
            data: KuksaValueData { double_val: v },
        },
    }
}

pub(crate) fn sdv_metadata_list_to_c(list: Vec<Metadata>) -> KuksaSdvMetadataArray {
    let items: Vec<KuksaSdvMetadata> = list
        .into_iter()
        .map(|meta| KuksaSdvMetadata {
            id: meta.id,
            entry_type: KuksaSdvEntryType::from_proto(meta.entry_type),
            name: string_to_c(meta.name),
            data_type: KuksaSdvDataType::from_proto(meta.data_type),
            change_type: KuksaSdvChangeType::from_proto(meta.change_type),
            description: string_to_c(meta.description),
            allowed: sdv_allowed_to_c(meta.allowed),
            min: sdv_restriction_to_c(meta.min),
            max: sdv_restriction_to_c(meta.max),
        })
        .collect();
    let (data, len) = vec_into_raw_parts(items);
    KuksaSdvMetadataArray { data, len }
}

unsafe fn free_sdv_datapoint_inner(dp: &mut KuksaSdvDatapoint) {
    unsafe { free_value_inner(&mut dp.value) };
    *dp = KuksaSdvDatapoint::default();
}

unsafe fn free_sdv_named_slice(ptr: *mut KuksaSdvNamedDatapoint, len: usize) {
    if !ptr.is_null() && len > 0 {
        let slice = unsafe { slice::from_raw_parts_mut(ptr, len) };
        for item in slice.iter_mut() {
            unsafe { free_c_string(item.path) };
            unsafe { free_sdv_datapoint_inner(&mut item.datapoint) };
        }
        unsafe { free_raw_slice(ptr, len) };
    }
}

unsafe fn free_sdv_metadata_inner(meta: &mut KuksaSdvMetadata) {
    unsafe { free_c_string(meta.name) };
    unsafe { free_c_string(meta.description) };
    unsafe { free_value_inner(&mut meta.allowed) };
    unsafe { free_value_inner(&mut meta.min) };
    unsafe { free_value_inner(&mut meta.max) };
    *meta = KuksaSdvMetadata::default();
}

// ---- Proto descriptor ----

/// Returns the static protobuf `FILE_DESCRIPTOR_SET` for `sdv.databroker.v1`.
///
/// Do NOT free the returned `data` pointer.
#[no_mangle]
pub extern "C" fn kuksa_sdv_file_descriptor_set() -> KuksaByteSlice {
    KuksaByteSlice {
        data: sdv_proto::FILE_DESCRIPTOR_SET.as_ptr(),
        len: sdv_proto::FILE_DESCRIPTOR_SET.len(),
    }
}

// ---- SDV client lifecycle & common methods ----

/// Creates a new deprecated `sdv.databroker.v1` client targeting `uri`.
///
/// Returns `NULL` on error; inspect `kuksa_last_error_message()` for details.
///
/// # Safety
/// `uri` must be a valid, non-NULL, NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_new(uri: *const c_char) -> *mut KuksaSdvClient {
    clear_last_error();
    let uri_str = match unsafe { c_str_to_string(uri) } {
        Ok(s) => s,
        Err(status) => {
            fail(status, "Invalid URI string");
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
    Box::into_raw(Box::new(KuksaSdvClient {
        runtime,
        inner: Mutex::new(SDVClient::new(parsed_uri)),
    }))
}

/// Frees a `KuksaSdvClient`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `client` must be `NULL` or a pointer returned by `kuksa_sdv_client_new()`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_free(client: *mut KuksaSdvClient) {
    if !client.is_null() {
        drop(unsafe { Box::from_raw(client) });
    }
}

/// Returns the configured server URI for a `KuksaSdvClient`. Free with `kuksa_string_free()`.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaSdvClient`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_get_uri(client: *const KuksaSdvClient) -> *mut c_char {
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

/// Sets the Bearer access token for a `KuksaSdvClient`.
///
/// # Safety
/// `client` and `token` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_set_access_token(
    client: *mut KuksaSdvClient,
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

/// Returns `true` if the `KuksaSdvClient` has an active gRPC channel.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaSdvClient`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_is_connected(client: *const KuksaSdvClient) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.is_connected() })
}

/// Eagerly connects the `KuksaSdvClient` to its configured URI.
///
/// # Safety
/// `client` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_connect(client: *mut KuksaSdvClient) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.try_connect().await })
    {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Connects the `KuksaSdvClient` to a new server URI.
///
/// # Safety
/// `client` and `uri` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_connect_to(
    client: *mut KuksaSdvClient,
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

/// Configures TLS on a `KuksaSdvClient` using a PEM-encoded CA certificate string.
///
/// # Safety
/// `client` and `ca_pem` must be non-NULL. `domain_name` may be `NULL`.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_set_tls_ca_pem(
    client: *mut KuksaSdvClient,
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
    let mut cfg = tonic::transport::ClientTlsConfig::new().ca_certificate(cert);
    if let Some(d) = domain {
        cfg = cfg.domain_name(d);
    }
    client.runtime.block_on(async {
        client.inner.lock().await.basic_client.set_tls_config(cfg);
    });
    KuksaStatus::Ok
}

/// Configures TLS on a `KuksaSdvClient` by reading a PEM-encoded CA certificate file from disk.
///
/// # Safety
/// `client` and `ca_path` must be non-NULL. `domain_name` may be `NULL`.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_set_tls_ca_path(
    client: *mut KuksaSdvClient,
    ca_path: *const c_char,
    domain_name: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let path_str = match unsafe { c_str_to_string(ca_path) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid CA path string"),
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
        Ok(b) => b,
        Err(err) => {
            return fail(
                KuksaStatus::TlsError,
                format!("Failed to read CA certificate '{path_str}': {err}"),
            );
        }
    };
    let cert = tonic::transport::Certificate::from_pem(pem_bytes);
    let mut cfg = tonic::transport::ClientTlsConfig::new().ca_certificate(cert);
    if let Some(d) = domain {
        cfg = cfg.domain_name(d);
    }
    client.runtime.block_on(async {
        client.inner.lock().await.basic_client.set_tls_config(cfg);
    });
    KuksaStatus::Ok
}

/// Subscribes to connection state transitions for a `KuksaSdvClient`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_subscribe_to_connection_state(
    client: *mut KuksaSdvClient,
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

// ---- SDVClientTraitV1 methods ----

/// Updates sensor datapoints (`sdv.databroker.v1.Collector/UpdateDatapoints`).
///
/// Free `*out_errors` with `kuksa_sdv_id_error_array_free()`.
///
/// # Safety
/// `client` and `out_errors` must be non-NULL. If `len > 0`, `datapoints` must point to at least
/// `len` valid entries.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_update_datapoints(
    client: *mut KuksaSdvClient,
    datapoints: *const KuksaSdvNamedDatapointInput,
    len: usize,
    out_errors: *mut KuksaSdvIdErrorArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_errors.as_mut() } {
        *out = KuksaSdvIdErrorArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_errors.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_errors pointer is null");
    };
    let map = match unsafe { c_sdv_map_to_proto(datapoints, len) } {
        Ok(m) => m,
        Err(status) => return fail(status, "Invalid datapoints input"),
    };
    // Avoid SDVClient::update_datapoints internal `.unwrap()` on get_metadata by checking first.
    let result = client.runtime.block_on(async {
        let mut inner = client.inner.lock().await;
        let names: Vec<String> = map.keys().cloned().collect();
        let metadata = inner.get_metadata(names).await?;
        let id_datapoints: HashMap<i32, Datapoint> = metadata
            .into_iter()
            .map(|meta| meta.id)
            .zip(map.into_values())
            .collect();
        let mut collector = sdv_proto::collector_client::CollectorClient::with_interceptor(
            inner.basic_client.get_channel().await?.clone(),
            inner.basic_client.get_auth_interceptor(),
        );
        let req = tonic::Request::new(sdv_proto::UpdateDatapointsRequest {
            datapoints: id_datapoints,
        });
        collector
            .update_datapoints(req)
            .await
            .map(|r| r.into_inner())
            .map_err(crate::kuksa::common::ClientError::Status)
    });
    match result {
        Ok(reply) => {
            *out = sdv_id_errors_to_c(reply.errors);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Fetches datapoints (`sdv.databroker.v1.Broker/GetDatapoints`).
///
/// Free `*out_datapoints` with `kuksa_sdv_named_datapoint_array_free()`.
///
/// # Safety
/// `client` and `out_datapoints` must be non-NULL. If `paths_len > 0`, `paths` must point to at
/// least `paths_len` valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_get_datapoints(
    client: *mut KuksaSdvClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_datapoints: *mut KuksaSdvNamedDatapointArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_datapoints.as_mut() } {
        *out = KuksaSdvNamedDatapointArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_datapoints.as_mut() }) else {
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
            Err(status) => return fail(status, "Invalid signal path"),
        }
    }
    match client
        .runtime
        .block_on(async { client.inner.lock().await.get_datapoints(path_vec).await })
    {
        Ok(map) => {
            *out = sdv_map_to_c(map);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes using an SDV SQL query (`sdv.databroker.v1.Broker/Subscribe`).
///
/// Free `*out_subscription` with `kuksa_subscription_free()`.
///
/// # Safety
/// `client`, `query`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain
/// valid and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_subscribe(
    client: *mut KuksaSdvClient,
    query: *const c_char,
    callback: KuksaSdvSubscribeCallback,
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
    let query_str = match unsafe { c_str_to_string(query) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid query string"),
    };
    let mut stream = match client
        .runtime
        .block_on(async { client.inner.lock().await.subscribe(query_str).await })
    {
        Ok(s) => s,
        Err(err) => return fail_client_error(&err),
    };

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let ud = crate::ffi::SendUserData(user_data);

    client.runtime.spawn(async move {
        let user_data = ud;
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                msg = stream.message() => match msg {
                    Ok(Some(reply)) => {
                        let arr = sdv_map_to_c(reply.fields);
                        let event = KuksaSdvSubscribeEvent {
                            status: KuksaStatus::Ok,
                            error_message: ptr::null(),
                            fields: arr.data,
                            len: arr.len,
                        };
                        cb(&event, user_data.0);
                        unsafe { free_sdv_named_slice(arr.data, arr.len) };
                    }
                    Ok(None) => break,
                    Err(status) => {
                        let c_err = CString::new(status.to_string().replace('\0', " "))
                            .unwrap_or_else(|_| CString::default());
                        let event = KuksaSdvSubscribeEvent {
                            status: KuksaStatus::from_tonic_code(status.code()),
                            error_message: c_err.as_ptr(),
                            fields: ptr::null_mut(),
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

    *out = Box::into_raw(Box::new(KuksaSubscription {
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }));
    KuksaStatus::Ok
}

/// Sets actuator datapoints (`sdv.databroker.v1.Broker/SetDatapoints`).
///
/// Free `*out_errors` with `kuksa_sdv_path_error_array_free()`.
///
/// # Safety
/// `client` and `out_errors` must be non-NULL. If `len > 0`, `datapoints` must point to at least
/// `len` valid entries.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_set_datapoints(
    client: *mut KuksaSdvClient,
    datapoints: *const KuksaSdvNamedDatapointInput,
    len: usize,
    out_errors: *mut KuksaSdvPathErrorArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_errors.as_mut() } {
        *out = KuksaSdvPathErrorArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_errors.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_errors pointer is null");
    };
    let map = match unsafe { c_sdv_map_to_proto(datapoints, len) } {
        Ok(m) => m,
        Err(status) => return fail(status, "Invalid datapoints input"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.set_datapoints(map).await })
    {
        Ok(reply) => {
            *out = sdv_path_errors_to_c(reply.errors);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Retrieves metadata (`sdv.databroker.v1.Broker/GetMetadata`).
///
/// Free `*out_metadata` with `kuksa_sdv_metadata_array_free()`.
///
/// # Safety
/// `client` and `out_metadata` must be non-NULL. If `paths_len > 0`, `paths` must point to at
/// least `paths_len` valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_client_get_metadata(
    client: *mut KuksaSdvClient,
    paths: *const *const c_char,
    paths_len: usize,
    out_metadata: *mut KuksaSdvMetadataArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_metadata.as_mut() } {
        *out = KuksaSdvMetadataArray::default();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_metadata.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_metadata pointer is null");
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
    match client
        .runtime
        .block_on(async { client.inner.lock().await.get_metadata(path_vec).await })
    {
        Ok(list) => {
            *out = sdv_metadata_list_to_c(list);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

// ---- SDV free helpers ----

/// Frees heap memory owned by a `KuksaSdvDatapoint`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `dp` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_datapoint_free(dp: *mut KuksaSdvDatapoint) {
    if let Some(d) = unsafe { dp.as_mut() } {
        unsafe { free_sdv_datapoint_inner(d) };
    }
}

/// Frees a `KuksaSdvNamedDatapointArray`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_named_datapoint_array_free(
    array: *mut KuksaSdvNamedDatapointArray,
) {
    if let Some(arr) = unsafe { array.as_mut() } {
        unsafe { free_sdv_named_slice(arr.data, arr.len) };
        *arr = KuksaSdvNamedDatapointArray::default();
    }
}

/// Frees a `KuksaSdvIdErrorArray`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_id_error_array_free(array: *mut KuksaSdvIdErrorArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        unsafe { free_raw_slice(arr.data, arr.len) };
        *arr = KuksaSdvIdErrorArray::default();
    }
}

/// Frees a `KuksaSdvPathErrorArray`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_path_error_array_free(array: *mut KuksaSdvPathErrorArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for item in slice.iter_mut() {
                unsafe { free_c_string(item.path) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaSdvPathErrorArray::default();
    }
}

/// Frees a `KuksaSdvMetadataArray`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_sdv_metadata_array_free(array: *mut KuksaSdvMetadataArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for meta in slice.iter_mut() {
                unsafe { free_sdv_metadata_inner(meta) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaSdvMetadataArray::default();
    }
}
