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

//! C FFI bindings for `kuksa.val.v1` (`KuksaClient`), including both `ClientTraitV1` and
//! `SDVClientTraitV1` methods plus `v1_proto` helper utilities.

use crate::ffi::error::{
    clear_last_error, fail, fail_client_error, fail_token_error, KuksaByteSlice,
    KuksaConnectionStateCallback, KuksaStatus,
};
use crate::ffi::sdv::{
    c_sdv_map_to_proto, sdv_id_errors_to_c, sdv_map_to_c, sdv_path_errors_to_c,
    KuksaSdvIdErrorArray, KuksaSdvMetadataArray, KuksaSdvNamedDatapointArray,
    KuksaSdvNamedDatapointInput, KuksaSdvPathErrorArray,
};
use crate::ffi::types::{
    c_slice, c_str_to_string, free_c_string, free_datapoint_inner, free_raw_slice, string_to_c,
    vec_into_raw_parts, KuksaBoolArray, KuksaDataType, KuksaDatapoint, KuksaDoubleArray,
    KuksaEntryType, KuksaFloatArray, KuksaInt32Array, KuksaInt64Array, KuksaStringArray,
    KuksaUint32Array, KuksaUint64Array, KuksaValue, KuksaValueData, KuksaValueKind,
};
use crate::ffi::{spawn_connection_state_listener, KuksaSubscription, SendUserData};
use crate::kuksa::common::conversion::{ConvertToSDV, ConvertToV1};
use crate::kuksa::common::{to_uri, ClientTraitV1};
use crate::kuksa::val::v1::KuksaClient as RustKuksaClientV1;
use crate::v1_proto::{
    self, datapoint, metadata, value_restriction, BoolArray, DataEntry, Datapoint, DoubleArray,
    FloatArray, Int32Array, Int64Array, Metadata, StringArray, Uint32Array, Uint64Array,
};
use prost_types::Timestamp;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr;
use std::slice;
use std::str::FromStr;
use std::sync::mpsc;
use tokio::runtime::Runtime;
use tokio::sync::{oneshot, Mutex};

/// Entry view matching `kuksa.val.v1.View`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaV1View {
    Unspecified = 0,
    CurrentValue = 1,
    TargetValue = 2,
    Metadata = 3,
    Fields = 10,
    All = 20,
}

/// Entry field matching `kuksa.val.v1.Field`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaV1Field {
    Unspecified = 0,
    Path = 1,
    Value = 2,
    ActuatorTarget = 3,
    Metadata = 10,
    MetadataDataType = 11,
    MetadataDescription = 12,
    MetadataEntryType = 13,
    MetadataComment = 14,
    MetadataDeprecation = 15,
    MetadataUnit = 16,
    MetadataValueRestriction = 17,
    MetadataActuator = 20,
    MetadataSensor = 30,
    MetadataAttribute = 40,
}

impl KuksaV1Field {
    fn from_proto(raw: i32) -> Self {
        match v1_proto::Field::try_from(raw) {
            Ok(v1_proto::Field::Path) => Self::Path,
            Ok(v1_proto::Field::Value) => Self::Value,
            Ok(v1_proto::Field::ActuatorTarget) => Self::ActuatorTarget,
            Ok(v1_proto::Field::Metadata) => Self::Metadata,
            Ok(v1_proto::Field::MetadataDataType) => Self::MetadataDataType,
            Ok(v1_proto::Field::MetadataDescription) => Self::MetadataDescription,
            Ok(v1_proto::Field::MetadataEntryType) => Self::MetadataEntryType,
            Ok(v1_proto::Field::MetadataComment) => Self::MetadataComment,
            Ok(v1_proto::Field::MetadataDeprecation) => Self::MetadataDeprecation,
            Ok(v1_proto::Field::MetadataUnit) => Self::MetadataUnit,
            Ok(v1_proto::Field::MetadataValueRestriction) => Self::MetadataValueRestriction,
            Ok(v1_proto::Field::MetadataActuator) => Self::MetadataActuator,
            Ok(v1_proto::Field::MetadataSensor) => Self::MetadataSensor,
            Ok(v1_proto::Field::MetadataAttribute) => Self::MetadataAttribute,
            _ => Self::Unspecified,
        }
    }
}

/// Entry-specific metadata kind matching `kuksa.val.v1.Metadata.entry_specific`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaV1EntrySpecificKind {
    None = 0,
    Actuator = 1,
    Sensor = 2,
    Attribute = 3,
}

/// Value restriction kind matching `kuksa.val.v1.ValueRestriction.type`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaV1ValueRestrictionKind {
    None = 0,
    String = 1,
    Signed = 2,
    Unsigned = 3,
    FloatingPoint = 4,
}

/// Signed integer value restriction (`kuksa.val.v1.ValueRestrictionInt`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1ValueRestrictionInt {
    pub has_min: bool,
    pub min: i64,
    pub has_max: bool,
    pub max: i64,
    pub allowed_values: *mut i64,
    pub allowed_values_len: usize,
}

/// Unsigned integer value restriction (`kuksa.val.v1.ValueRestrictionUint`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1ValueRestrictionUint {
    pub has_min: bool,
    pub min: u64,
    pub has_max: bool,
    pub max: u64,
    pub allowed_values: *mut u64,
    pub allowed_values_len: usize,
}

/// Floating-point value restriction (`kuksa.val.v1.ValueRestrictionFloat`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1ValueRestrictionFloat {
    pub has_min: bool,
    pub min: f64,
    pub has_max: bool,
    pub max: f64,
    pub allowed_values: *mut f64,
    pub allowed_values_len: usize,
}

/// String value restriction (`kuksa.val.v1.ValueRestrictionString`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1ValueRestrictionString {
    pub allowed_values: *mut *mut c_char,
    pub allowed_values_len: usize,
}

/// Value restriction matching `kuksa.val.v1.ValueRestriction`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1ValueRestriction {
    pub kind: KuksaV1ValueRestrictionKind,
    pub signed_restriction: KuksaV1ValueRestrictionInt,
    pub unsigned_restriction: KuksaV1ValueRestrictionUint,
    pub float_restriction: KuksaV1ValueRestrictionFloat,
    pub string_restriction: KuksaV1ValueRestrictionString,
}

impl Default for KuksaV1ValueRestriction {
    fn default() -> Self {
        Self {
            kind: KuksaV1ValueRestrictionKind::None,
            signed_restriction: KuksaV1ValueRestrictionInt {
                has_min: false,
                min: 0,
                has_max: false,
                max: 0,
                allowed_values: ptr::null_mut(),
                allowed_values_len: 0,
            },
            unsigned_restriction: KuksaV1ValueRestrictionUint {
                has_min: false,
                min: 0,
                has_max: false,
                max: 0,
                allowed_values: ptr::null_mut(),
                allowed_values_len: 0,
            },
            float_restriction: KuksaV1ValueRestrictionFloat {
                has_min: false,
                min: 0.0,
                has_max: false,
                max: 0.0,
                allowed_values: ptr::null_mut(),
                allowed_values_len: 0,
            },
            string_restriction: KuksaV1ValueRestrictionString {
                allowed_values: ptr::null_mut(),
                allowed_values_len: 0,
            },
        }
    }
}

/// Signal metadata matching `kuksa.val.v1.Metadata`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1Metadata {
    pub data_type: KuksaDataType,
    pub entry_type: KuksaEntryType,
    pub description: *mut c_char,
    pub comment: *mut c_char,
    pub deprecation: *mut c_char,
    pub unit: *mut c_char,
    pub value_restriction: KuksaV1ValueRestriction,
    pub entry_specific: KuksaV1EntrySpecificKind,
}

impl Default for KuksaV1Metadata {
    fn default() -> Self {
        Self {
            data_type: KuksaDataType::Unspecified,
            entry_type: KuksaEntryType::Unspecified,
            description: ptr::null_mut(),
            comment: ptr::null_mut(),
            deprecation: ptr::null_mut(),
            unit: ptr::null_mut(),
            value_restriction: KuksaV1ValueRestriction::default(),
            entry_specific: KuksaV1EntrySpecificKind::None,
        }
    }
}

/// Data entry matching `kuksa.val.v1.DataEntry`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaV1DataEntry {
    pub path: *mut c_char,
    pub has_value: bool,
    pub value: KuksaDatapoint,
    pub has_actuator_target: bool,
    pub actuator_target: KuksaDatapoint,
    pub has_metadata: bool,
    pub metadata: KuksaV1Metadata,
}

impl Default for KuksaV1DataEntry {
    fn default() -> Self {
        Self {
            path: ptr::null_mut(),
            has_value: false,
            value: KuksaDatapoint::default(),
            has_actuator_target: false,
            actuator_target: KuksaDatapoint::default(),
            has_metadata: false,
            metadata: KuksaV1Metadata::default(),
        }
    }
}

/// Array of `KuksaV1DataEntry` items.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV1DataEntryArray {
    pub data: *mut KuksaV1DataEntry,
    pub len: usize,
}

impl Default for KuksaV1DataEntryArray {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

/// Borrowed input entry for `kuksa.val.v1` set methods.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaV1NamedDatapointInput {
    pub path: *const c_char,
    pub datapoint: KuksaDatapoint,
}

/// Entry update delivered by `KuksaV1SubscribeEvent`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaV1EntryUpdate {
    pub has_entry: bool,
    pub entry: KuksaV1DataEntry,
    pub fields: *mut KuksaV1Field,
    pub fields_len: usize,
}

/// Event delivered to `KuksaV1SubscribeCallback`.
///
/// All pointers inside this event are owned by the library and valid only for the duration of the
/// callback invocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaV1SubscribeEvent {
    pub status: KuksaStatus,
    pub error_message: *const c_char,
    pub updates: *mut KuksaV1EntryUpdate,
    pub len: usize,
}

/// Callback invoked on subscription updates or stream errors for `kuksa.val.v1` subscriptions.
pub type KuksaV1SubscribeCallback =
    Option<extern "C" fn(event: *const KuksaV1SubscribeEvent, user_data: *mut c_void)>;

/// Opaque handle to a `kuksa.val.v1` client (`kuksa::val::v1::KuksaClient`) and its Tokio runtime.
pub struct KuksaClientV1 {
    runtime: Runtime,
    inner: Mutex<RustKuksaClientV1>,
}

// ---- Conversion helpers (shared with `KuksaClient` v2's `ClientTraitV1` compat methods) ----

fn v1_value_to_c(val: Option<datapoint::Value>) -> KuksaValue {
    let Some(val) = val else {
        return KuksaValue::default();
    };
    match val {
        datapoint::Value::String(v) => KuksaValue {
            kind: KuksaValueKind::String,
            data: KuksaValueData {
                string_val: string_to_c(v),
            },
        },
        datapoint::Value::Bool(v) => KuksaValue {
            kind: KuksaValueKind::Bool,
            data: KuksaValueData { bool_val: v },
        },
        datapoint::Value::Int32(v) => KuksaValue {
            kind: KuksaValueKind::Int32,
            data: KuksaValueData { int32_val: v },
        },
        datapoint::Value::Int64(v) => KuksaValue {
            kind: KuksaValueKind::Int64,
            data: KuksaValueData { int64_val: v },
        },
        datapoint::Value::Uint32(v) => KuksaValue {
            kind: KuksaValueKind::Uint32,
            data: KuksaValueData { uint32_val: v },
        },
        datapoint::Value::Uint64(v) => KuksaValue {
            kind: KuksaValueKind::Uint64,
            data: KuksaValueData { uint64_val: v },
        },
        datapoint::Value::Float(v) => KuksaValue {
            kind: KuksaValueKind::Float,
            data: KuksaValueData { float_val: v },
        },
        datapoint::Value::Double(v) => KuksaValue {
            kind: KuksaValueKind::Double,
            data: KuksaValueData { double_val: v },
        },
        datapoint::Value::StringArray(arr) => {
            let ptrs: Vec<*mut c_char> = arr.values.into_iter().map(string_to_c).collect();
            let (data, len) = vec_into_raw_parts(ptrs);
            KuksaValue {
                kind: KuksaValueKind::StringArray,
                data: KuksaValueData {
                    string_array: KuksaStringArray { data, len },
                },
            }
        }
        datapoint::Value::BoolArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::BoolArray,
                data: KuksaValueData {
                    bool_array: KuksaBoolArray { data, len },
                },
            }
        }
        datapoint::Value::Int32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int32Array,
                data: KuksaValueData {
                    int32_array: KuksaInt32Array { data, len },
                },
            }
        }
        datapoint::Value::Int64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Int64Array,
                data: KuksaValueData {
                    int64_array: KuksaInt64Array { data, len },
                },
            }
        }
        datapoint::Value::Uint32Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint32Array,
                data: KuksaValueData {
                    uint32_array: KuksaUint32Array { data, len },
                },
            }
        }
        datapoint::Value::Uint64Array(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::Uint64Array,
                data: KuksaValueData {
                    uint64_array: KuksaUint64Array { data, len },
                },
            }
        }
        datapoint::Value::FloatArray(arr) => {
            let (data, len) = vec_into_raw_parts(arr.values);
            KuksaValue {
                kind: KuksaValueKind::FloatArray,
                data: KuksaValueData {
                    float_array: KuksaFloatArray { data, len },
                },
            }
        }
        datapoint::Value::DoubleArray(arr) => {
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

fn v1_datapoint_to_c(dp: Datapoint) -> KuksaDatapoint {
    KuksaDatapoint {
        timestamp: dp.timestamp.into(),
        value: v1_value_to_c(dp.value),
    }
}

unsafe fn c_v1_datapoint_to_proto(dp: &KuksaDatapoint) -> Result<Datapoint, KuksaStatus> {
    let timestamp = dp.timestamp.has_value.then_some(Timestamp {
        seconds: dp.timestamp.seconds,
        nanos: dp.timestamp.nanos,
    });
    let value = match dp.value.kind {
        KuksaValueKind::None => None,
        KuksaValueKind::String => Some(datapoint::Value::String(unsafe {
            c_str_to_string(dp.value.data.string_val)
        }?)),
        KuksaValueKind::Bool => Some(datapoint::Value::Bool(unsafe { dp.value.data.bool_val })),
        KuksaValueKind::Int32 => Some(datapoint::Value::Int32(unsafe { dp.value.data.int32_val })),
        KuksaValueKind::Int64 => Some(datapoint::Value::Int64(unsafe { dp.value.data.int64_val })),
        KuksaValueKind::Uint32 => Some(datapoint::Value::Uint32(unsafe {
            dp.value.data.uint32_val
        })),
        KuksaValueKind::Uint64 => Some(datapoint::Value::Uint64(unsafe {
            dp.value.data.uint64_val
        })),
        KuksaValueKind::Float => Some(datapoint::Value::Float(unsafe { dp.value.data.float_val })),
        KuksaValueKind::Double => Some(datapoint::Value::Double(unsafe {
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

pub(crate) unsafe fn c_v1_map_to_proto(
    entries: *const KuksaV1NamedDatapointInput,
    len: usize,
) -> Result<HashMap<String, Datapoint>, KuksaStatus> {
    let slice = unsafe { c_slice(entries, len) }?;
    let mut map = HashMap::with_capacity(slice.len());
    for entry in slice {
        let path = unsafe { c_str_to_string(entry.path) }?;
        let dp = unsafe { c_v1_datapoint_to_proto(&entry.datapoint) }?;
        map.insert(path, dp);
    }
    Ok(map)
}

fn v1_restriction_to_c(r: Option<v1_proto::ValueRestriction>) -> KuksaV1ValueRestriction {
    let Some(t) = r.and_then(|x| x.r#type) else {
        return KuksaV1ValueRestriction::default();
    };
    let mut out = KuksaV1ValueRestriction::default();
    match t {
        value_restriction::Type::String(s) => {
            out.kind = KuksaV1ValueRestrictionKind::String;
            let ptrs: Vec<*mut c_char> = s.allowed_values.into_iter().map(string_to_c).collect();
            let (data, len) = vec_into_raw_parts(ptrs);
            out.string_restriction = KuksaV1ValueRestrictionString {
                allowed_values: data,
                allowed_values_len: len,
            };
        }
        value_restriction::Type::Signed(s) => {
            out.kind = KuksaV1ValueRestrictionKind::Signed;
            let (data, len) = vec_into_raw_parts(s.allowed_values);
            out.signed_restriction = KuksaV1ValueRestrictionInt {
                has_min: s.min.is_some(),
                min: s.min.unwrap_or(0),
                has_max: s.max.is_some(),
                max: s.max.unwrap_or(0),
                allowed_values: data,
                allowed_values_len: len,
            };
        }
        value_restriction::Type::Unsigned(u) => {
            out.kind = KuksaV1ValueRestrictionKind::Unsigned;
            let (data, len) = vec_into_raw_parts(u.allowed_values);
            out.unsigned_restriction = KuksaV1ValueRestrictionUint {
                has_min: u.min.is_some(),
                min: u.min.unwrap_or(0),
                has_max: u.max.is_some(),
                max: u.max.unwrap_or(0),
                allowed_values: data,
                allowed_values_len: len,
            };
        }
        value_restriction::Type::FloatingPoint(f) => {
            out.kind = KuksaV1ValueRestrictionKind::FloatingPoint;
            let (data, len) = vec_into_raw_parts(f.allowed_values);
            out.float_restriction = KuksaV1ValueRestrictionFloat {
                has_min: f.min.is_some(),
                min: f.min.unwrap_or(0.0),
                has_max: f.max.is_some(),
                max: f.max.unwrap_or(0.0),
                allowed_values: data,
                allowed_values_len: len,
            };
        }
    }
    out
}

fn v1_metadata_to_c(meta: Metadata) -> KuksaV1Metadata {
    let entry_specific = match meta.entry_specific {
        Some(metadata::EntrySpecific::Actuator(_)) => KuksaV1EntrySpecificKind::Actuator,
        Some(metadata::EntrySpecific::Sensor(_)) => KuksaV1EntrySpecificKind::Sensor,
        Some(metadata::EntrySpecific::Attribute(_)) => KuksaV1EntrySpecificKind::Attribute,
        None => KuksaV1EntrySpecificKind::None,
    };
    KuksaV1Metadata {
        data_type: KuksaDataType::from_proto(meta.data_type),
        entry_type: KuksaEntryType::from_proto(meta.entry_type),
        description: meta.description.map(string_to_c).unwrap_or(ptr::null_mut()),
        comment: meta.comment.map(string_to_c).unwrap_or(ptr::null_mut()),
        deprecation: meta.deprecation.map(string_to_c).unwrap_or(ptr::null_mut()),
        unit: meta.unit.map(string_to_c).unwrap_or(ptr::null_mut()),
        value_restriction: v1_restriction_to_c(meta.value_restriction),
        entry_specific,
    }
}

fn v1_data_entry_to_c(entry: DataEntry) -> KuksaV1DataEntry {
    let (has_value, value) = match entry.value {
        Some(dp) => (true, v1_datapoint_to_c(dp)),
        None => (false, KuksaDatapoint::default()),
    };
    let (has_actuator_target, actuator_target) = match entry.actuator_target {
        Some(dp) => (true, v1_datapoint_to_c(dp)),
        None => (false, KuksaDatapoint::default()),
    };
    let (has_metadata, metadata) = match entry.metadata {
        Some(m) => (true, v1_metadata_to_c(m)),
        None => (false, KuksaV1Metadata::default()),
    };
    KuksaV1DataEntry {
        path: string_to_c(entry.path),
        has_value,
        value,
        has_actuator_target,
        actuator_target,
        has_metadata,
        metadata,
    }
}

pub(crate) fn v1_entries_to_c(entries: Vec<DataEntry>) -> KuksaV1DataEntryArray {
    let items: Vec<KuksaV1DataEntry> = entries.into_iter().map(v1_data_entry_to_c).collect();
    let (data, len) = vec_into_raw_parts(items);
    KuksaV1DataEntryArray { data, len }
}

unsafe fn free_v1_metadata_inner(meta: &mut KuksaV1Metadata) {
    unsafe { free_c_string(meta.description) };
    unsafe { free_c_string(meta.comment) };
    unsafe { free_c_string(meta.deprecation) };
    unsafe { free_c_string(meta.unit) };
    let r = &meta.value_restriction;
    match r.kind {
        KuksaV1ValueRestrictionKind::String => {
            if !r.string_restriction.allowed_values.is_null()
                && r.string_restriction.allowed_values_len > 0
            {
                let slice = unsafe {
                    slice::from_raw_parts_mut(
                        r.string_restriction.allowed_values,
                        r.string_restriction.allowed_values_len,
                    )
                };
                for p in slice.iter_mut() {
                    unsafe { free_c_string(*p) };
                }
                unsafe {
                    free_raw_slice(
                        r.string_restriction.allowed_values,
                        r.string_restriction.allowed_values_len,
                    )
                };
            }
        }
        KuksaV1ValueRestrictionKind::Signed => {
            unsafe {
                free_raw_slice(
                    r.signed_restriction.allowed_values,
                    r.signed_restriction.allowed_values_len,
                )
            };
        }
        KuksaV1ValueRestrictionKind::Unsigned => {
            unsafe {
                free_raw_slice(
                    r.unsigned_restriction.allowed_values,
                    r.unsigned_restriction.allowed_values_len,
                )
            };
        }
        KuksaV1ValueRestrictionKind::FloatingPoint => {
            unsafe {
                free_raw_slice(
                    r.float_restriction.allowed_values,
                    r.float_restriction.allowed_values_len,
                )
            };
        }
        KuksaV1ValueRestrictionKind::None => {}
    }
    *meta = KuksaV1Metadata::default();
}

unsafe fn free_v1_entry_inner(entry: &mut KuksaV1DataEntry) {
    unsafe { free_c_string(entry.path) };
    if entry.has_value {
        unsafe { free_datapoint_inner(&mut entry.value) };
    }
    if entry.has_actuator_target {
        unsafe { free_datapoint_inner(&mut entry.actuator_target) };
    }
    if entry.has_metadata {
        unsafe { free_v1_metadata_inner(&mut entry.metadata) };
    }
    *entry = KuksaV1DataEntry::default();
}

unsafe fn free_v1_updates(ptr: *mut KuksaV1EntryUpdate, len: usize) {
    if !ptr.is_null() && len > 0 {
        let slice = unsafe { slice::from_raw_parts_mut(ptr, len) };
        for upd in slice.iter_mut() {
            if upd.has_entry {
                unsafe { free_v1_entry_inner(&mut upd.entry) };
            }
            unsafe { free_raw_slice(upd.fields, upd.fields_len) };
        }
        unsafe { free_raw_slice(ptr, len) };
    }
}

pub(crate) fn spawn_v1_subscribe_listener(
    runtime: &Runtime,
    mut stream: tonic::Streaming<v1_proto::SubscribeResponse>,
    cb: extern "C" fn(*const KuksaV1SubscribeEvent, *mut c_void),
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
                msg = stream.message() => match msg {
                    Ok(Some(response)) => {
                        let updates: Vec<KuksaV1EntryUpdate> = response
                            .updates
                            .into_iter()
                            .map(|upd| {
                                let (has_entry, entry) = match upd.entry {
                                    Some(e) => (true, v1_data_entry_to_c(e)),
                                    None => (false, KuksaV1DataEntry::default()),
                                };
                                let fields_vec: Vec<KuksaV1Field> = upd
                                    .fields
                                    .into_iter()
                                    .map(KuksaV1Field::from_proto)
                                    .collect();
                                let (fields, fields_len) = vec_into_raw_parts(fields_vec);
                                KuksaV1EntryUpdate {
                                    has_entry,
                                    entry,
                                    fields,
                                    fields_len,
                                }
                            })
                            .collect();
                        let (updates_ptr, len) = vec_into_raw_parts(updates);
                        let event = KuksaV1SubscribeEvent {
                            status: KuksaStatus::Ok,
                            error_message: ptr::null(),
                            updates: updates_ptr,
                            len,
                        };
                        cb(&event, user_data.0);
                        unsafe { free_v1_updates(updates_ptr, len) };
                    }
                    Ok(None) => break,
                    Err(status) => {
                        let c_err = CString::new(status.to_string().replace('\0', " "))
                            .unwrap_or_else(|_| CString::default());
                        let event = KuksaV1SubscribeEvent {
                            status: KuksaStatus::from_tonic_code(status.code()),
                            error_message: c_err.as_ptr(),
                            updates: ptr::null_mut(),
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

    Box::into_raw(Box::new(KuksaSubscription {
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }))
}

fn c_data_type_to_v1_proto(dt: KuksaDataType) -> v1_proto::DataType {
    match dt {
        KuksaDataType::Unspecified => v1_proto::DataType::Unspecified,
        KuksaDataType::String => v1_proto::DataType::String,
        KuksaDataType::Boolean => v1_proto::DataType::Boolean,
        KuksaDataType::Int8 => v1_proto::DataType::Int8,
        KuksaDataType::Int16 => v1_proto::DataType::Int16,
        KuksaDataType::Int32 => v1_proto::DataType::Int32,
        KuksaDataType::Int64 => v1_proto::DataType::Int64,
        KuksaDataType::Uint8 => v1_proto::DataType::Uint8,
        KuksaDataType::Uint16 => v1_proto::DataType::Uint16,
        KuksaDataType::Uint32 => v1_proto::DataType::Uint32,
        KuksaDataType::Uint64 => v1_proto::DataType::Uint64,
        KuksaDataType::Float => v1_proto::DataType::Float,
        KuksaDataType::Double => v1_proto::DataType::Double,
        KuksaDataType::Timestamp => v1_proto::DataType::Timestamp,
        KuksaDataType::StringArray => v1_proto::DataType::StringArray,
        KuksaDataType::BooleanArray => v1_proto::DataType::BooleanArray,
        KuksaDataType::Int8Array => v1_proto::DataType::Int8Array,
        KuksaDataType::Int16Array => v1_proto::DataType::Int16Array,
        KuksaDataType::Int32Array => v1_proto::DataType::Int32Array,
        KuksaDataType::Int64Array => v1_proto::DataType::Int64Array,
        KuksaDataType::Uint8Array => v1_proto::DataType::Uint8Array,
        KuksaDataType::Uint16Array => v1_proto::DataType::Uint16Array,
        KuksaDataType::Uint32Array => v1_proto::DataType::Uint32Array,
        KuksaDataType::Uint64Array => v1_proto::DataType::Uint64Array,
        KuksaDataType::FloatArray => v1_proto::DataType::FloatArray,
        KuksaDataType::DoubleArray => v1_proto::DataType::DoubleArray,
        KuksaDataType::TimestampArray => v1_proto::DataType::TimestampArray,
    }
}

// ---- v1_proto utilities ----

/// Returns the static protobuf `FILE_DESCRIPTOR_SET` for `kuksa.val.v1`.
///
/// Do NOT free the returned `data` pointer.
#[no_mangle]
pub extern "C" fn kuksa_v1_file_descriptor_set() -> KuksaByteSlice {
    KuksaByteSlice {
        data: v1_proto::FILE_DESCRIPTOR_SET.as_ptr(),
        len: v1_proto::FILE_DESCRIPTOR_SET.len(),
    }
}

/// Parses a VSS data type name (e.g. `"float"`, `"int32[]"`) into `KuksaDataType`.
///
/// # Safety
/// `type_name` and `out_data_type` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_data_type_from_str(
    type_name: *const c_char,
    out_data_type: *mut KuksaDataType,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_data_type.as_mut() } {
        *out = KuksaDataType::Unspecified;
    }
    let Some(out) = (unsafe { out_data_type.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_data_type pointer is null");
    };
    let s = match unsafe { c_str_to_string(type_name) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid type_name string"),
    };
    match v1_proto::DataType::from_str(&s) {
        Ok(dt) => {
            *out = KuksaDataType::from_proto(dt as i32);
            KuksaStatus::Ok
        }
        Err(err) => fail(KuksaStatus::InvalidArgument, err.to_string()),
    }
}

/// Parses a string into a typed `KuksaValue` using `kuksa.val.v1.datapoint::Value::new`.
///
/// Free `*out_value` with `kuksa_value_free()`.
///
/// # Safety
/// `value_str` and `out_value` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_value_parse(
    data_type: KuksaDataType,
    value_str: *const c_char,
    out_value: *mut KuksaValue,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_value.as_mut() } {
        *out = KuksaValue::default();
    }
    let Some(out) = (unsafe { out_value.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_value pointer is null");
    };
    let s = match unsafe { c_str_to_string(value_str) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid value_str string"),
    };
    match datapoint::Value::new(c_data_type_to_v1_proto(data_type), &s) {
        Ok(v) => {
            *out = v1_value_to_c(Some(v));
            KuksaStatus::Ok
        }
        Err(err) => fail(KuksaStatus::InvalidArgument, err.to_string()),
    }
}

// ---- KuksaClientV1 lifecycle & common methods ----

/// Creates a new `kuksa.val.v1` client targeting `uri`.
///
/// Returns `NULL` on error; inspect `kuksa_last_error_message()` for details.
///
/// # Safety
/// `uri` must be a valid, non-NULL, NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_new(uri: *const c_char) -> *mut KuksaClientV1 {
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
    Box::into_raw(Box::new(KuksaClientV1 {
        runtime,
        inner: Mutex::new(RustKuksaClientV1::new(parsed_uri)),
    }))
}

/// Frees a `KuksaClientV1`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `client` must be `NULL` or returned by `kuksa_v1_client_new()`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_free(client: *mut KuksaClientV1) {
    if !client.is_null() {
        drop(unsafe { Box::from_raw(client) });
    }
}

/// Returns the configured server URI for a `KuksaClientV1`. Free with `kuksa_string_free()`.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaClientV1`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_get_uri(client: *const KuksaClientV1) -> *mut c_char {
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

/// Sets the Bearer access token for a `KuksaClientV1`.
///
/// # Safety
/// `client` and `token` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_set_access_token(
    client: *mut KuksaClientV1,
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

/// Returns `true` if the `KuksaClientV1` has an active gRPC channel.
///
/// # Safety
/// `client` must be `NULL` or a valid pointer to a `KuksaClientV1`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_is_connected(client: *const KuksaClientV1) -> bool {
    let Some(client) = (unsafe { client.as_ref() }) else {
        return false;
    };
    client
        .runtime
        .block_on(async { client.inner.lock().await.basic_client.is_connected() })
}

/// Eagerly connects a `KuksaClientV1` to its configured URI.
///
/// # Safety
/// `client` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_connect(client: *mut KuksaClientV1) -> KuksaStatus {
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

/// Connects a `KuksaClientV1` to a new server URI.
///
/// # Safety
/// `client` and `uri` must be non-NULL and valid.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_connect_to(
    client: *mut KuksaClientV1,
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

/// Configures TLS on a `KuksaClientV1` using a PEM-encoded CA certificate string.
///
/// # Safety
/// `client` and `ca_pem` must be non-NULL. `domain_name` may be `NULL`.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_set_tls_ca_pem(
    client: *mut KuksaClientV1,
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

/// Configures TLS on a `KuksaClientV1` by reading a PEM-encoded CA certificate file from disk.
///
/// # Safety
/// `client` and `ca_path` must be non-NULL. `domain_name` may be `NULL`.
#[cfg(feature = "tls")]
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_set_tls_ca_path(
    client: *mut KuksaClientV1,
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

/// Subscribes to connection state transitions for a `KuksaClientV1`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_subscribe_to_connection_state(
    client: *mut KuksaClientV1,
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

// ---- ClientTraitV1 methods on KuksaClientV1 ----

unsafe fn collect_paths(
    paths: *const *const c_char,
    paths_len: usize,
) -> Result<Vec<String>, KuksaStatus> {
    let path_ptrs = unsafe { c_slice(paths, paths_len) }?;
    let mut vec = Vec::with_capacity(path_ptrs.len());
    for &p in path_ptrs {
        vec.push(unsafe { c_str_to_string(p) }?);
    }
    Ok(vec)
}

/// Sets current sensor values (`ClientTraitV1::set_current_values`).
///
/// # Safety
/// `client` must be non-NULL. If `len > 0`, `datapoints` must point to at least `len` valid items.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_set_current_values(
    client: *mut KuksaClientV1,
    datapoints: *const KuksaV1NamedDatapointInput,
    len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let map = match unsafe { c_v1_map_to_proto(datapoints, len) } {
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

/// Gets current sensor values (`ClientTraitV1::get_current_values`).
///
/// Free `*out_entries` with `kuksa_v1_data_entry_array_free()`.
///
/// # Safety
/// `client` and `out_entries` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_get_current_values(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.get_current_values(path_vec).await })
    {
        Ok(entries) => {
            *out = v1_entries_to_c(entries);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Gets target actuator values (`ClientTraitV1::get_target_values`).
///
/// Free `*out_entries` with `kuksa_v1_data_entry_array_free()`.
///
/// # Safety
/// `client` and `out_entries` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_get_target_values(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.get_target_values(path_vec).await })
    {
        Ok(entries) => {
            *out = v1_entries_to_c(entries);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Sets target actuator values (`ClientTraitV1::set_target_values`).
///
/// # Safety
/// `client` must be non-NULL. If `len > 0`, `datapoints` must point to at least `len` valid items.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_set_target_values(
    client: *mut KuksaClientV1,
    datapoints: *const KuksaV1NamedDatapointInput,
    len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let map = match unsafe { c_v1_map_to_proto(datapoints, len) } {
        Ok(m) => m,
        Err(status) => return fail(status, "Invalid datapoints input"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.set_target_values(map).await })
    {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes to target actuator values (`ClientTraitV1::subscribe_target_values`).
///
/// Free `*out_subscription` with `kuksa_subscription_free()`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_subscribe_target_values(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    callback: KuksaV1SubscribeCallback,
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .subscribe_target_values(path_vec)
            .await
    }) {
        Ok(stream) => {
            *out = spawn_v1_subscribe_listener(&client.runtime, stream, cb, user_data);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes to current sensor values (`ClientTraitV1::subscribe_current_values`).
///
/// Free `*out_subscription` with `kuksa_subscription_free()`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_subscribe_current_values(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    callback: KuksaV1SubscribeCallback,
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .subscribe_current_values(path_vec)
            .await
    }) {
        Ok(stream) => {
            *out = spawn_v1_subscribe_listener(&client.runtime, stream, cb, user_data);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Subscribes to signals (`ClientTraitV1::subscribe`).
///
/// Free `*out_subscription` with `kuksa_subscription_free()`.
///
/// # Safety
/// `client`, `callback`, and `out_subscription` must be non-NULL. `user_data` must remain valid
/// and thread-safe until `kuksa_subscription_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_subscribe(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    callback: KuksaV1SubscribeCallback,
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.subscribe(path_vec).await })
    {
        Ok(stream) => {
            *out = spawn_v1_subscribe_listener(&client.runtime, stream, cb, user_data);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Gets metadata (`ClientTraitV1::get_metadata`).
///
/// Free `*out_entries` with `kuksa_v1_data_entry_array_free()`.
///
/// # Safety
/// `client` and `out_entries` must be non-NULL. If `paths_len > 0`, `paths` must point to at least
/// `paths_len` valid C strings.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_get_metadata(
    client: *mut KuksaClientV1,
    paths: *const *const c_char,
    paths_len: usize,
    out_entries: *mut KuksaV1DataEntryArray,
) -> KuksaStatus {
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client
        .runtime
        .block_on(async { client.inner.lock().await.get_metadata(path_vec).await })
    {
        Ok(entries) => {
            *out = v1_entries_to_c(entries);
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

// ---- SDVClientTraitV1 methods on KuksaClientV1 ----

/// Calls `SDVClientTraitV1::update_datapoints` on a `kuksa.val.v1` client.
///
/// Uses the underlying `ClientTraitV1` call directly so errors never panic across FFI.
/// Free `*out_errors` with `kuksa_sdv_id_error_array_free()`.
///
/// # Safety
/// `client` and `out_errors` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_sdv_update_datapoints(
    client: *mut KuksaClientV1,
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
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .set_current_values(map.convert_to_v1())
            .await
    }) {
        Ok(()) => {
            *out = sdv_id_errors_to_c(HashMap::new());
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Calls `SDVClientTraitV1::get_datapoints` on a `kuksa.val.v1` client.
///
/// Free `*out_datapoints` with `kuksa_sdv_named_datapoint_array_free()`.
///
/// # Safety
/// `client` and `out_datapoints` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_sdv_get_datapoints(
    client: *mut KuksaClientV1,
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
    let path_vec = match unsafe { collect_paths(paths, paths_len) } {
        Ok(v) => v,
        Err(status) => return fail(status, "Invalid paths array"),
    };
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .get_current_values(path_vec.convert_to_v1())
            .await
    }) {
        Ok(entries) => {
            *out = sdv_map_to_c(entries.convert_to_sdv());
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Calls `SDVClientTraitV1::set_datapoints` on a `kuksa.val.v1` client.
///
/// Free `*out_errors` with `kuksa_sdv_path_error_array_free()`.
///
/// # Safety
/// `client` and `out_errors` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_sdv_set_datapoints(
    client: *mut KuksaClientV1,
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
    match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .set_target_values(map.convert_to_v1())
            .await
    }) {
        Ok(()) => {
            *out = sdv_path_errors_to_c(HashMap::new());
            KuksaStatus::Ok
        }
        Err(err) => fail_client_error(&err),
    }
}

/// Calls `SDVClientTraitV1::get_metadata` on a `kuksa.val.v1` client.
///
/// Note: The underlying `ConvertToSDV` implementation for `MetadataResponseTypeV1` in
/// `kuksa-rust-sdk` is `unimplemented!()`; this function safely returns
/// `KUKSA_STATUS_UNIMPLEMENTED` instead of panicking.
///
/// # Safety
/// `client` and `out_metadata` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_sdv_get_metadata(
    _client: *mut KuksaClientV1,
    _paths: *const *const c_char,
    _paths_len: usize,
    out_metadata: *mut KuksaSdvMetadataArray,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_metadata.as_mut() } {
        *out = KuksaSdvMetadataArray::default();
    }
    fail(
        KuksaStatus::Unimplemented,
        "SDVClientTraitV1::get_metadata conversion is unimplemented in kuksa-rust-sdk; use kuksa_v1_client_get_metadata instead",
    )
}

/// Placeholder for `SDVClientTraitV1::subscribe` on `kuksa.val.v1::KuksaClient`.
///
/// Always returns `KUKSA_STATUS_UNIMPLEMENTED` because SQL queries are not supported by
/// `kuksa.val.v1`.
///
/// # Safety
/// `out_subscription` may be `NULL` or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_client_sdv_subscribe(
    _client: *mut KuksaClientV1,
    _query: *const c_char,
    out_subscription: *mut *mut KuksaSubscription,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_subscription.as_mut() } {
        *out = ptr::null_mut();
    }
    fail(
        KuksaStatus::Unimplemented,
        "SDVClientTraitV1::subscribe (SQL queries) is not supported on kuksa.val.v1",
    )
}

// ---- V1 free helpers ----

/// Frees heap memory owned by a `KuksaV1DataEntry`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `entry` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_data_entry_free(entry: *mut KuksaV1DataEntry) {
    if let Some(e) = unsafe { entry.as_mut() } {
        unsafe { free_v1_entry_inner(e) };
    }
}

/// Frees a `KuksaV1DataEntryArray`. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `array` must be `NULL` or populated by this library.
#[no_mangle]
pub unsafe extern "C" fn kuksa_v1_data_entry_array_free(array: *mut KuksaV1DataEntryArray) {
    if let Some(arr) = unsafe { array.as_mut() } {
        if !arr.data.is_null() && arr.len > 0 {
            let slice = unsafe { slice::from_raw_parts_mut(arr.data, arr.len) };
            for entry in slice.iter_mut() {
                unsafe { free_v1_entry_inner(entry) };
            }
            unsafe { free_raw_slice(arr.data, arr.len) };
        }
        *arr = KuksaV1DataEntryArray::default();
    }
}
