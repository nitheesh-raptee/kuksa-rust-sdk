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

use crate::ffi::error::KuksaStatus;
use crate::kuksa::common::types::ServerInfo;
use crate::v2_proto::{
    self, value::TypedValue, BoolArray, Datapoint, DoubleArray, FloatArray, Int32Array, Int64Array,
    Metadata, StringArray, Uint32Array, Uint64Array, Value,
};
use prost_types::Timestamp;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::slice;

/// VSS data type matching `kuksa.val.v2.DataType`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaDataType {
    Unspecified = 0,
    String = 1,
    Boolean = 2,
    Int8 = 3,
    Int16 = 4,
    Int32 = 5,
    Int64 = 6,
    Uint8 = 7,
    Uint16 = 8,
    Uint32 = 9,
    Uint64 = 10,
    Float = 11,
    Double = 12,
    Timestamp = 13,
    StringArray = 20,
    BooleanArray = 21,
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
    TimestampArray = 32,
}

impl KuksaDataType {
    pub(crate) fn from_proto(raw: i32) -> Self {
        match v2_proto::DataType::try_from(raw) {
            Ok(v2_proto::DataType::String) => Self::String,
            Ok(v2_proto::DataType::Boolean) => Self::Boolean,
            Ok(v2_proto::DataType::Int8) => Self::Int8,
            Ok(v2_proto::DataType::Int16) => Self::Int16,
            Ok(v2_proto::DataType::Int32) => Self::Int32,
            Ok(v2_proto::DataType::Int64) => Self::Int64,
            Ok(v2_proto::DataType::Uint8) => Self::Uint8,
            Ok(v2_proto::DataType::Uint16) => Self::Uint16,
            Ok(v2_proto::DataType::Uint32) => Self::Uint32,
            Ok(v2_proto::DataType::Uint64) => Self::Uint64,
            Ok(v2_proto::DataType::Float) => Self::Float,
            Ok(v2_proto::DataType::Double) => Self::Double,
            Ok(v2_proto::DataType::Timestamp) => Self::Timestamp,
            Ok(v2_proto::DataType::StringArray) => Self::StringArray,
            Ok(v2_proto::DataType::BooleanArray) => Self::BooleanArray,
            Ok(v2_proto::DataType::Int8Array) => Self::Int8Array,
            Ok(v2_proto::DataType::Int16Array) => Self::Int16Array,
            Ok(v2_proto::DataType::Int32Array) => Self::Int32Array,
            Ok(v2_proto::DataType::Int64Array) => Self::Int64Array,
            Ok(v2_proto::DataType::Uint8Array) => Self::Uint8Array,
            Ok(v2_proto::DataType::Uint16Array) => Self::Uint16Array,
            Ok(v2_proto::DataType::Uint32Array) => Self::Uint32Array,
            Ok(v2_proto::DataType::Uint64Array) => Self::Uint64Array,
            Ok(v2_proto::DataType::FloatArray) => Self::FloatArray,
            Ok(v2_proto::DataType::DoubleArray) => Self::DoubleArray,
            Ok(v2_proto::DataType::TimestampArray) => Self::TimestampArray,
            _ => Self::Unspecified,
        }
    }
}

/// Entry type matching `kuksa.val.v2.EntryType`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaEntryType {
    Unspecified = 0,
    Attribute = 1,
    Sensor = 2,
    Actuator = 3,
}

impl KuksaEntryType {
    pub(crate) fn from_proto(raw: i32) -> Self {
        match v2_proto::EntryType::try_from(raw) {
            Ok(v2_proto::EntryType::Attribute) => Self::Attribute,
            Ok(v2_proto::EntryType::Sensor) => Self::Sensor,
            Ok(v2_proto::EntryType::Actuator) => Self::Actuator,
            _ => Self::Unspecified,
        }
    }
}

/// Discriminant identifying the active field inside `KuksaValueData`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaValueKind {
    None = 0,
    String = 1,
    Bool = 2,
    Int32 = 3,
    Int64 = 4,
    Uint32 = 5,
    Uint64 = 6,
    Float = 7,
    Double = 8,
    StringArray = 9,
    BoolArray = 10,
    Int32Array = 11,
    Int64Array = 12,
    Uint32Array = 13,
    Uint64Array = 14,
    FloatArray = 15,
    DoubleArray = 16,
}

/// Timestamp matching `google.protobuf.Timestamp`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KuksaTimestamp {
    pub has_value: bool,
    pub seconds: i64,
    pub nanos: i32,
}

impl From<Option<Timestamp>> for KuksaTimestamp {
    fn from(ts: Option<Timestamp>) -> Self {
        match ts {
            Some(t) => Self {
                has_value: true,
                seconds: t.seconds,
                nanos: t.nanos,
            },
            None => Self::default(),
        }
    }
}

/// Heap-allocated array of NUL-terminated UTF-8 C strings.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaStringArray {
    pub data: *mut *mut c_char,
    pub len: usize,
}

/// Heap-allocated array of `bool` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaBoolArray {
    pub data: *mut bool,
    pub len: usize,
}

/// Heap-allocated array of `int32_t` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaInt32Array {
    pub data: *mut i32,
    pub len: usize,
}

/// Heap-allocated array of `int64_t` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaInt64Array {
    pub data: *mut i64,
    pub len: usize,
}

/// Heap-allocated array of `uint32_t` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaUint32Array {
    pub data: *mut u32,
    pub len: usize,
}

/// Heap-allocated array of `uint64_t` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaUint64Array {
    pub data: *mut u64,
    pub len: usize,
}

/// Heap-allocated array of `float` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaFloatArray {
    pub data: *mut f32,
    pub len: usize,
}

/// Heap-allocated array of `double` values.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaDoubleArray {
    pub data: *mut f64,
    pub len: usize,
}

/// Payload union for `KuksaValue`. Only the field matching `KuksaValue.kind` is valid.
#[repr(C)]
#[derive(Clone, Copy)]
pub union KuksaValueData {
    pub string_val: *mut c_char,
    pub bool_val: bool,
    pub int32_val: i32,
    pub int64_val: i64,
    pub uint32_val: u32,
    pub uint64_val: u64,
    pub float_val: f32,
    pub double_val: f64,
    pub string_array: KuksaStringArray,
    pub bool_array: KuksaBoolArray,
    pub int32_array: KuksaInt32Array,
    pub int64_array: KuksaInt64Array,
    pub uint32_array: KuksaUint32Array,
    pub uint64_array: KuksaUint64Array,
    pub float_array: KuksaFloatArray,
    pub double_array: KuksaDoubleArray,
}

impl Default for KuksaValueData {
    fn default() -> Self {
        Self { uint64_val: 0 }
    }
}

/// Tagged value matching `kuksa.val.v2.Value`.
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
            data: KuksaValueData::default(),
        }
    }
}

/// Timestamped value matching `kuksa.val.v2.Datapoint`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KuksaDatapoint {
    pub timestamp: KuksaTimestamp,
    pub value: KuksaValue,
}

/// Array of `KuksaDatapoint` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaDatapointArray {
    pub data: *mut KuksaDatapoint,
    pub len: usize,
}

impl Default for KuksaDatapointArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Input entry for `kuksa_client_batch_actuate`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaActuateEntry {
    pub path: *const c_char,
    pub value: KuksaValue,
}

/// Signal metadata matching `kuksa.val.v2.Metadata`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaMetadata {
    pub path: *mut c_char,
    pub id: i32,
    pub data_type: KuksaDataType,
    pub entry_type: KuksaEntryType,
    pub description: *mut c_char,
    pub comment: *mut c_char,
    pub deprecation: *mut c_char,
    pub unit: *mut c_char,
    pub allowed_values: KuksaValue,
    pub min: KuksaValue,
    pub max: KuksaValue,
    pub has_min_sample_interval: bool,
    pub min_sample_interval_ms: u32,
}

impl Default for KuksaMetadata {
    fn default() -> Self {
        Self {
            path: ptr::null_mut(),
            id: 0,
            data_type: KuksaDataType::Unspecified,
            entry_type: KuksaEntryType::Unspecified,
            description: ptr::null_mut(),
            comment: ptr::null_mut(),
            deprecation: ptr::null_mut(),
            unit: ptr::null_mut(),
            allowed_values: KuksaValue::default(),
            min: KuksaValue::default(),
            max: KuksaValue::default(),
            has_min_sample_interval: false,
            min_sample_interval_ms: 0,
        }
    }
}

/// Array of `KuksaMetadata` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaMetadataArray {
    pub data: *mut KuksaMetadata,
    pub len: usize,
}

impl Default for KuksaMetadataArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Server metadata matching `kuksa.val.v2.GetServerInfoResponse`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaServerInfo {
    pub name: *mut c_char,
    pub version: *mut c_char,
    pub commit_hash: *mut c_char,
}

impl Default for KuksaServerInfo {
    fn default() -> Self {
        Self {
            name: ptr::null_mut(),
            version: ptr::null_mut(),
            commit_hash: ptr::null_mut(),
        }
    }
}

/// Resolved mapping between a signal path and its numeric databroker ID.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSignalIdEntry {
    pub path: *mut c_char,
    pub id: i32,
}

/// Array of `KuksaSignalIdEntry` entries.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSignalIdArray {
    pub data: *mut KuksaSignalIdEntry,
    pub len: usize,
}

impl Default for KuksaSignalIdArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Single entry delivered by a path-based subscription event.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSubscribeEntry {
    pub path: *mut c_char,
    pub datapoint: KuksaDatapoint,
}

/// Event delivered to `KuksaSubscribeCallback`.
///
/// All pointers inside `KuksaSubscribeEvent` are owned by the library and are valid only for the
/// duration of the callback invocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSubscribeEvent {
    pub status: KuksaStatus,
    pub error_message: *const c_char,
    pub entries: *mut KuksaSubscribeEntry,
    pub len: usize,
}

/// Callback invoked on subscription updates or stream errors for `kuksa_client_subscribe`.
///
/// Invoked on a background thread; implementations must be thread-safe and must NOT call
/// `kuksa_subscription_free()` on the owning subscription from inside the callback.
pub type KuksaSubscribeCallback =
    Option<extern "C" fn(event: *const KuksaSubscribeEvent, user_data: *mut c_void)>;

/// Single entry delivered by an ID-based subscription event.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSubscribeByIdEntry {
    pub id: i32,
    pub datapoint: KuksaDatapoint,
}

/// Event delivered to `KuksaSubscribeByIdCallback`.
///
/// All pointers inside `KuksaSubscribeByIdEvent` are owned by the library and are valid only for
/// the duration of the callback invocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSubscribeByIdEvent {
    pub status: KuksaStatus,
    pub error_message: *const c_char,
    pub entries: *mut KuksaSubscribeByIdEntry,
    pub len: usize,
}

/// Callback invoked on subscription updates or stream errors for `kuksa_client_subscribe_by_id`.
///
/// Invoked on a background thread; implementations must be thread-safe and must NOT call
/// `kuksa_subscription_free()` on the owning subscription from inside the callback.
pub type KuksaSubscribeByIdCallback =
    Option<extern "C" fn(event: *const KuksaSubscribeByIdEvent, user_data: *mut c_void)>;

// ---- Internal conversion & allocation helpers ----

pub(crate) fn string_to_c(s: String) -> *mut c_char {
    let sanitized = if s.contains('\0') {
        s.replace('\0', "")
    } else {
        s
    };
    CString::new(sanitized)
        .unwrap_or_else(|_| CString::default())
        .into_raw()
}

pub(crate) unsafe fn c_str_to_string(ptr: *const c_char) -> Result<String, KuksaStatus> {
    if ptr.is_null() {
        return Err(KuksaStatus::NullPointer);
    }
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map(|s| s.to_owned())
        .map_err(|_| KuksaStatus::InvalidUtf8)
}

pub(crate) fn vec_into_raw_parts<T>(vec: Vec<T>) -> (*mut T, usize) {
    if vec.is_empty() {
        return (ptr::null_mut(), 0);
    }
    let mut boxed = vec.into_boxed_slice();
    let len = boxed.len();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    (ptr, len)
}

pub(crate) unsafe fn free_raw_slice<T>(ptr: *mut T, len: usize) {
    if !ptr.is_null() && len > 0 {
        let slice_ptr = ptr::slice_from_raw_parts_mut(ptr, len);
        drop(unsafe { Box::from_raw(slice_ptr) });
    }
}

pub(crate) unsafe fn free_c_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}

pub(crate) unsafe fn c_slice<'a, T>(ptr: *const T, len: usize) -> Result<&'a [T], KuksaStatus> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(KuksaStatus::NullPointer);
    }
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

pub(crate) fn proto_value_to_c(value: Option<Value>) -> KuksaValue {
    let Some(typed_value) = value.and_then(|v| v.typed_value) else {
        return KuksaValue::default();
    };

    match typed_value {
        TypedValue::String(v) => KuksaValue {
            kind: KuksaValueKind::String,
            data: KuksaValueData {
                string_val: string_to_c(v),
            },
        },
        TypedValue::Bool(v) => KuksaValue {
            kind: KuksaValueKind::Bool,
            data: KuksaValueData { bool_val: v },
        },
        TypedValue::Int32(v) => KuksaValue {
            kind: KuksaValueKind::Int32,
            data: KuksaValueData { int32_val: v },
        },
        TypedValue::Int64(v) => KuksaValue {
            kind: KuksaValueKind::Int64,
            data: KuksaValueData { int64_val: v },
        },
        TypedValue::Uint32(v) => KuksaValue {
            kind: KuksaValueKind::Uint32,
            data: KuksaValueData { uint32_val: v },
        },
        TypedValue::Uint64(v) => KuksaValue {
            kind: KuksaValueKind::Uint64,
            data: KuksaValueData { uint64_val: v },
        },
        TypedValue::Float(v) => KuksaValue {
            kind: KuksaValueKind::Float,
            data: KuksaValueData { float_val: v },
        },
        TypedValue::Double(v) => KuksaValue {
            kind: KuksaValueKind::Double,
            data: KuksaValueData { double_val: v },
        },
        TypedValue::StringArray(arr) => {
            let ptrs: Vec<*mut c_char> = arr.values.into_iter().map(string_to_c).collect();
            let (data, len) = vec_into_raw_parts(ptrs);
            KuksaValue {
                kind: KuksaValueKind::StringArray,
                data: KuksaValueData {
                    string_array: KuksaStringArray { data, len },
                },
            }
        }
        TypedValue::BoolArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::BoolArray,
                data: KuksaValueData {
                    bool_array: KuksaBoolArray { data, len },
                },
            }
        }
        TypedValue::Int32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int32Array,
                data: KuksaValueData {
                    int32_array: KuksaInt32Array { data, len },
                },
            }
        }
        TypedValue::Int64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int64Array,
                data: KuksaValueData {
                    int64_array: KuksaInt64Array { data, len },
                },
            }
        }
        TypedValue::Uint32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint32Array,
                data: KuksaValueData {
                    uint32_array: KuksaUint32Array { data, len },
                },
            }
        }
        TypedValue::Uint64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint64Array,
                data: KuksaValueData {
                    uint64_array: KuksaUint64Array { data, len },
                },
            }
        }
        TypedValue::FloatArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::FloatArray,
                data: KuksaValueData {
                    float_array: KuksaFloatArray { data, len },
                },
            }
        }
        TypedValue::DoubleArray(arr) => {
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

pub(crate) unsafe fn c_value_to_proto(value: &KuksaValue) -> Result<Value, KuksaStatus> {
    let typed_value = match value.kind {
        KuksaValueKind::None => return Ok(Value { typed_value: None }),
        KuksaValueKind::String => {
            let s = unsafe { c_str_to_string(value.data.string_val) }?;
            TypedValue::String(s)
        }
        KuksaValueKind::Bool => TypedValue::Bool(unsafe { value.data.bool_val }),
        KuksaValueKind::Int32 => TypedValue::Int32(unsafe { value.data.int32_val }),
        KuksaValueKind::Int64 => TypedValue::Int64(unsafe { value.data.int64_val }),
        KuksaValueKind::Uint32 => TypedValue::Uint32(unsafe { value.data.uint32_val }),
        KuksaValueKind::Uint64 => TypedValue::Uint64(unsafe { value.data.uint64_val }),
        KuksaValueKind::Float => TypedValue::Float(unsafe { value.data.float_val }),
        KuksaValueKind::Double => TypedValue::Double(unsafe { value.data.double_val }),
        KuksaValueKind::StringArray => {
            let arr = unsafe { value.data.string_array };
            let ptrs = unsafe { c_slice(arr.data, arr.len) }?;
            let mut values = Vec::with_capacity(ptrs.len());
            for &p in ptrs {
                values.push(unsafe { c_str_to_string(p) }?);
            }
            TypedValue::StringArray(StringArray { values })
        }
        KuksaValueKind::BoolArray => {
            let arr = unsafe { value.data.bool_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::BoolArray(BoolArray {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::Int32Array => {
            let arr = unsafe { value.data.int32_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::Int32Array(Int32Array {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::Int64Array => {
            let arr = unsafe { value.data.int64_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::Int64Array(Int64Array {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::Uint32Array => {
            let arr = unsafe { value.data.uint32_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::Uint32Array(Uint32Array {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::Uint64Array => {
            let arr = unsafe { value.data.uint64_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::Uint64Array(Uint64Array {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::FloatArray => {
            let arr = unsafe { value.data.float_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::FloatArray(FloatArray {
                values: slice.to_vec(),
            })
        }
        KuksaValueKind::DoubleArray => {
            let arr = unsafe { value.data.double_array };
            let slice = unsafe { c_slice(arr.data, arr.len) }?;
            TypedValue::DoubleArray(DoubleArray {
                values: slice.to_vec(),
            })
        }
    };
    Ok(Value {
        typed_value: Some(typed_value),
    })
}

pub(crate) fn proto_datapoint_to_c(dp: Datapoint) -> KuksaDatapoint {
    KuksaDatapoint {
        timestamp: dp.timestamp.into(),
        value: proto_value_to_c(dp.value),
    }
}

pub(crate) fn proto_metadata_to_c(meta: Metadata) -> KuksaMetadata {
    let (has_min_sample_interval, min_sample_interval_ms) = match meta.min_sample_interval {
        Some(si) => (true, si.interval_ms),
        None => (false, 0),
    };
    KuksaMetadata {
        path: string_to_c(meta.path),
        id: meta.id,
        data_type: KuksaDataType::from_proto(meta.data_type),
        entry_type: KuksaEntryType::from_proto(meta.entry_type),
        description: string_to_c(meta.description),
        comment: string_to_c(meta.comment),
        deprecation: string_to_c(meta.deprecation),
        unit: string_to_c(meta.unit),
        allowed_values: proto_value_to_c(meta.allowed_values),
        min: proto_value_to_c(meta.min),
        max: proto_value_to_c(meta.max),
        has_min_sample_interval,
        min_sample_interval_ms,
    }
}

pub(crate) fn server_info_to_c(info: ServerInfo) -> KuksaServerInfo {
    KuksaServerInfo {
        name: string_to_c(info.name),
        version: string_to_c(info.version),
        commit_hash: string_to_c(info.commit_hash),
    }
}

pub(crate) unsafe fn free_value_inner(value: &mut KuksaValue) {
    match value.kind {
        KuksaValueKind::String => {
            unsafe { free_c_string(value.data.string_val) };
        }
        KuksaValueKind::StringArray => {
            let arr = unsafe { value.data.string_array };
            if !arr.data.is_null() && arr.len > 0 {
                let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
                for p in slice.iter_mut() {
                    unsafe { free_c_string(*p) };
                }
                unsafe { free_raw_slice(arr.data, arr.len) };
            }
        }
        KuksaValueKind::BoolArray => {
            let arr = unsafe { value.data.bool_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::Int32Array => {
            let arr = unsafe { value.data.int32_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::Int64Array => {
            let arr = unsafe { value.data.int64_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::Uint32Array => {
            let arr = unsafe { value.data.uint32_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::Uint64Array => {
            let arr = unsafe { value.data.uint64_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::FloatArray => {
            let arr = unsafe { value.data.float_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::DoubleArray => {
            let arr = unsafe { value.data.double_array };
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        KuksaValueKind::None
        | KuksaValueKind::Bool
        | KuksaValueKind::Int32
        | KuksaValueKind::Int64
        | KuksaValueKind::Uint32
        | KuksaValueKind::Uint64
        | KuksaValueKind::Float
        | KuksaValueKind::Double => {}
    }
    *value = KuksaValue::default();
}

pub(crate) unsafe fn free_datapoint_inner(dp: &mut KuksaDatapoint) {
    unsafe { free_value_inner(&mut dp.value) };
    dp.timestamp = KuksaTimestamp::default();
}

pub(crate) unsafe fn free_metadata_inner(meta: &mut KuksaMetadata) {
    unsafe { free_c_string(meta.path) };
    unsafe { free_c_string(meta.description) };
    unsafe { free_c_string(meta.comment) };
    unsafe { free_c_string(meta.deprecation) };
    unsafe { free_c_string(meta.unit) };
    unsafe { free_value_inner(&mut meta.allowed_values) };
    unsafe { free_value_inner(&mut meta.min) };
    unsafe { free_value_inner(&mut meta.max) };
    *meta = KuksaMetadata::default();
}

pub(crate) unsafe fn free_subscribe_entries(entries: *mut KuksaSubscribeEntry, len: usize) {
    if !entries.is_null() && len > 0 {
        let slice = unsafe { slice::from_raw_parts_mut(entries, len) };
        for entry in slice.iter_mut() {
            unsafe { free_c_string(entry.path) };
            unsafe { free_datapoint_inner(&mut entry.datapoint) };
        }
        unsafe { free_raw_slice(entries, len) };
    }
}

pub(crate) unsafe fn free_subscribe_by_id_entries(
    entries: *mut KuksaSubscribeByIdEntry,
    len: usize,
) {
    if !entries.is_null() && len > 0 {
        let slice = unsafe { slice::from_raw_parts_mut(entries, len) };
        for entry in slice.iter_mut() {
            unsafe { free_datapoint_inner(&mut entry.datapoint) };
        }
        unsafe { free_raw_slice(entries, len) };
    }
}

// ---- Public C memory management functions ----

/// Frees a heap-allocated C string returned by this library.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `s` must be `NULL` or a pointer previously returned by this library that has not yet been freed.
#[no_mangle]
pub unsafe extern "C" fn kuksa_string_free(s: *mut c_char) {
    unsafe { free_c_string(s) };
}

/// Frees any heap memory owned by a `KuksaValue` returned by this library and resets it to `NONE`.
///
/// Only call this on values populated by the library, never on caller-owned stack literals.
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `value` must be `NULL` or point to a valid `KuksaValue` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_value_free(value: *mut KuksaValue) {
    if let Some(v) = unsafe { value.as_mut() } {
        unsafe { free_value_inner(v) };
    }
}

/// Frees any heap memory owned by a `KuksaDatapoint` returned by this library.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `datapoint` must be `NULL` or point to a valid `KuksaDatapoint` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_datapoint_free(datapoint: *mut KuksaDatapoint) {
    if let Some(dp) = unsafe { datapoint.as_mut() } {
        unsafe { free_datapoint_inner(dp) };
    }
}

/// Frees a `KuksaDatapointArray` returned by `kuksa_client_get_values` and resets it to empty.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or point to a valid `KuksaDatapointArray` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_datapoint_array_free(array: *mut KuksaDatapointArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for dp in slice.iter_mut() {
                unsafe { free_datapoint_inner(dp) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaDatapointArray::default();
    }
}

/// Frees any heap memory owned by a `KuksaMetadata` returned by this library.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `metadata` must be `NULL` or point to a valid `KuksaMetadata` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_metadata_free(metadata: *mut KuksaMetadata) {
    if let Some(meta) = unsafe { metadata.as_mut() } {
        unsafe { free_metadata_inner(meta) };
    }
}

/// Frees a `KuksaMetadataArray` returned by `kuksa_client_list_metadata` and resets it to empty.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or point to a valid `KuksaMetadataArray` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_metadata_array_free(array: *mut KuksaMetadataArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for meta in slice.iter_mut() {
                unsafe { free_metadata_inner(meta) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaMetadataArray::default();
    }
}

/// Frees heap strings owned by a `KuksaServerInfo` returned by `kuksa_client_get_server_info`.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `info` must be `NULL` or point to a valid `KuksaServerInfo` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_server_info_free(info: *mut KuksaServerInfo) {
    if let Some(info) = unsafe { info.as_mut() } {
        unsafe { free_c_string(info.name) };
        unsafe { free_c_string(info.version) };
        unsafe { free_c_string(info.commit_hash) };
        *info = KuksaServerInfo::default();
    }
}

/// Frees a `KuksaSignalIdArray` returned by `kuksa_client_resolve_ids_for_paths`.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or point to a valid `KuksaSignalIdArray` populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_signal_id_array_free(array: *mut KuksaSignalIdArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for entry in slice.iter_mut() {
                unsafe { free_c_string(entry.path) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaSignalIdArray::default();
    }
}
