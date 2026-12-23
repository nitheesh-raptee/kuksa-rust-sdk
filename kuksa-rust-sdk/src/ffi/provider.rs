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

//! C FFI bindings for `kuksa.val.v2` bidirectional `OpenProviderStream`.

use crate::ffi::error::{clear_last_error, fail, fail_client_error, KuksaStatus};
use crate::ffi::types::{
    c_slice, c_str_to_string, c_value_to_proto, free_c_string, free_raw_slice, free_value_inner,
    proto_value_to_c, string_to_c, vec_into_raw_parts, KuksaDatapoint, KuksaTimestamp, KuksaValue,
};
use crate::ffi::{KuksaClient, SendUserData};
use crate::kuksa::common::ClientTraitV2;
use crate::v2_proto::{
    self, open_provider_stream_request, open_provider_stream_response, signal_id,
    BatchActuateStreamResponse, Datapoint, Error as ProtoError, GetProviderValueResponse,
    GetValueResponse, OpenProviderStreamRequest, ProvideActuationRequest, ProvideSignalRequest,
    ProviderErrorIndication, PublishValuesRequest, SampleInterval, SignalId, UpdateFilterResponse,
};
use prost_types::Timestamp;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr;
use std::slice;
use std::sync::mpsc;
use tokio::runtime::Handle;
use tokio::sync::{mpsc as tokio_mpsc, oneshot};

/// Error code matching `kuksa.val.v2.ErrorCode`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaErrorCode {
    Unspecified = 0,
    Ok = 1,
    InvalidArgument = 2,
    NotFound = 3,
    PermissionDenied = 4,
}

impl KuksaErrorCode {
    fn from_proto(raw: i32) -> Self {
        match v2_proto::ErrorCode::try_from(raw) {
            Ok(v2_proto::ErrorCode::Ok) => Self::Ok,
            Ok(v2_proto::ErrorCode::InvalidArgument) => Self::InvalidArgument,
            Ok(v2_proto::ErrorCode::NotFound) => Self::NotFound,
            Ok(v2_proto::ErrorCode::PermissionDenied) => Self::PermissionDenied,
            _ => Self::Unspecified,
        }
    }
}

/// Filter error matching `kuksa.val.v2.FilterError`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaFilterError {
    Unspecified = 0,
    UnknownSignalId = 1,
}

/// Provider error matching `kuksa.val.v2.ProviderError`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaProviderError {
    Unspecified = 0,
    NetworkError = 1,
    Overload = 2,
}

/// Discriminant for `KuksaSignalId`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaSignalIdKind {
    None = 0,
    Id = 1,
    Path = 2,
}

/// Signal identifier matching `kuksa.val.v2.SignalID`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSignalId {
    pub kind: KuksaSignalIdKind,
    pub id: i32,
    pub path: *mut c_char,
}

impl Default for KuksaSignalId {
    fn default() -> Self {
        Self {
            kind: KuksaSignalIdKind::None,
            id: 0,
            path: ptr::null_mut(),
        }
    }
}

/// Input signal identifier borrowed from C callers.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaSignalIdInput {
    pub kind: KuksaSignalIdKind,
    pub id: i32,
    pub path: *const c_char,
}

/// Input `(id, datapoint)` pair for `kuksa_provider_stream_publish_values`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaIdDatapointInput {
    pub id: i32,
    pub timestamp: KuksaTimestamp,
    pub value: KuksaValue,
}

/// Input `(id, min_sample_interval_ms)` pair for `kuksa_provider_stream_provide_signal`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaSignalSampleInterval {
    pub id: i32,
    pub interval_ms: u32,
}

/// Error message matching `kuksa.val.v2.Error`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaV2Error {
    pub code: KuksaErrorCode,
    pub message: *mut c_char,
}

/// `(id, error)` entry delivered in `PublishValuesResponse`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaPublishValueStatusEntry {
    pub id: i32,
    pub error: KuksaV2Error,
}

/// Actuate request delivered in `BatchActuateStreamRequest`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaActuateRequestItem {
    pub signal_id: KuksaSignalId,
    pub value: KuksaValue,
}

/// Filter update entry delivered in `UpdateFilterRequest`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KuksaFilterUpdateEntry {
    pub id: i32,
    pub duration_ms: u32,
    pub has_min_sample_interval: bool,
    pub min_sample_interval_ms: u32,
}

/// Kind of event delivered by `KuksaProviderStreamCallback`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuksaProviderEventKind {
    Error = 0,
    ProvideActuationResponse = 1,
    PublishValuesResponse = 2,
    BatchActuateStreamRequest = 3,
    ProvideSignalResponse = 4,
    UpdateFilterRequest = 5,
    GetProviderValueRequest = 6,
}

/// Event delivered to `KuksaProviderStreamCallback`.
///
/// All pointers inside this event are owned by the library and valid only for the duration of the
/// callback invocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KuksaProviderStreamEvent {
    pub kind: KuksaProviderEventKind,
    pub status: KuksaStatus,
    pub error_message: *const c_char,
    pub request_id: u32,
    pub publish_statuses: *mut KuksaPublishValueStatusEntry,
    pub publish_statuses_len: usize,
    pub actuate_requests: *mut KuksaActuateRequestItem,
    pub actuate_requests_len: usize,
    pub filter_updates: *mut KuksaFilterUpdateEntry,
    pub filter_updates_len: usize,
    pub has_get_value_signal_id: bool,
    pub get_value_signal_id: KuksaSignalId,
}

impl Default for KuksaProviderStreamEvent {
    fn default() -> Self {
        Self {
            kind: KuksaProviderEventKind::Error,
            status: KuksaStatus::Ok,
            error_message: ptr::null(),
            request_id: 0,
            publish_statuses: ptr::null_mut(),
            publish_statuses_len: 0,
            actuate_requests: ptr::null_mut(),
            actuate_requests_len: 0,
            filter_updates: ptr::null_mut(),
            filter_updates_len: 0,
            has_get_value_signal_id: false,
            get_value_signal_id: KuksaSignalId::default(),
        }
    }
}

/// Callback invoked for events received on an open provider stream.
///
/// Invoked on a background thread; implementations must be thread-safe and must NOT call
/// `kuksa_provider_stream_free()` on the owning stream from inside the callback.
pub type KuksaProviderStreamCallback =
    Option<extern "C" fn(event: *const KuksaProviderStreamEvent, user_data: *mut c_void)>;

/// Opaque handle to an active `kuksa.val.v2.VAL/OpenProviderStream`.
pub struct KuksaProviderStream {
    handle: Handle,
    sender: tokio_mpsc::Sender<OpenProviderStreamRequest>,
    stop_tx: Option<oneshot::Sender<()>>,
    done_rx: Option<mpsc::Receiver<()>>,
}

impl Drop for KuksaProviderStream {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(rx) = self.done_rx.take() {
            let _ = rx.recv();
        }
    }
}

fn proto_signal_id_to_c(sig: Option<SignalId>) -> KuksaSignalId {
    match sig.and_then(|s| s.signal) {
        Some(signal_id::Signal::Id(id)) => KuksaSignalId {
            kind: KuksaSignalIdKind::Id,
            id,
            path: ptr::null_mut(),
        },
        Some(signal_id::Signal::Path(path)) => KuksaSignalId {
            kind: KuksaSignalIdKind::Path,
            id: 0,
            path: string_to_c(path),
        },
        None => KuksaSignalId::default(),
    }
}

unsafe fn c_signal_id_to_proto(sig: &KuksaSignalIdInput) -> Result<Option<SignalId>, KuksaStatus> {
    match sig.kind {
        KuksaSignalIdKind::None => Ok(None),
        KuksaSignalIdKind::Id => Ok(Some(SignalId {
            signal: Some(signal_id::Signal::Id(sig.id)),
        })),
        KuksaSignalIdKind::Path => {
            let p = unsafe { c_str_to_string(sig.path) }?;
            Ok(Some(SignalId {
                signal: Some(signal_id::Signal::Path(p)),
            }))
        }
    }
}

fn c_timestamp_to_proto(ts: KuksaTimestamp) -> Option<Timestamp> {
    ts.has_value.then_some(Timestamp {
        seconds: ts.seconds,
        nanos: ts.nanos,
    })
}

unsafe fn free_signal_id(sig: &mut KuksaSignalId) {
    if sig.kind == KuksaSignalIdKind::Path {
        unsafe { free_c_string(sig.path) };
    }
    *sig = KuksaSignalId::default();
}

unsafe fn free_provider_event(event: &mut KuksaProviderStreamEvent) {
    if !event.publish_statuses.is_null() && event.publish_statuses_len > 0 {
        let slice = unsafe {
            slice::from_raw_parts_mut(event.publish_statuses, event.publish_statuses_len)
        };
        for item in slice.iter_mut() {
            unsafe { free_c_string(item.error.message) };
        }
        unsafe { free_raw_slice(event.publish_statuses, event.publish_statuses_len) };
    }
    if !event.actuate_requests.is_null() && event.actuate_requests_len > 0 {
        let slice = unsafe {
            slice::from_raw_parts_mut(event.actuate_requests, event.actuate_requests_len)
        };
        for item in slice.iter_mut() {
            unsafe { free_signal_id(&mut item.signal_id) };
            unsafe { free_value_inner(&mut item.value) };
        }
        unsafe { free_raw_slice(event.actuate_requests, event.actuate_requests_len) };
    }
    if !event.filter_updates.is_null() && event.filter_updates_len > 0 {
        unsafe { free_raw_slice(event.filter_updates, event.filter_updates_len) };
    }
    if event.has_get_value_signal_id {
        unsafe { free_signal_id(&mut event.get_value_signal_id) };
    }
    *event = KuksaProviderStreamEvent::default();
}

fn send_request(
    stream: &KuksaProviderStream,
    action: open_provider_stream_request::Action,
) -> KuksaStatus {
    let req = OpenProviderStreamRequest {
        action: Some(action),
    };
    match stream.handle.block_on(stream.sender.send(req)) {
        Ok(()) => KuksaStatus::Ok,
        Err(err) => fail(
            KuksaStatus::ConnectionError,
            format!("Provider stream closed: {err}"),
        ),
    }
}

/// Opens a bidirectional provider stream (`kuksa.val.v2.VAL/OpenProviderStream`).
///
/// Pass `0` for `buffer_size` to use the SDK default channel capacity. Incoming server messages
/// are delivered to `callback` on a background thread. Free `*out_stream` with
/// `kuksa_provider_stream_free()`.
///
/// # Safety
/// `client`, `callback`, and `out_stream` must be non-NULL. `user_data` must remain valid and
/// thread-safe until `kuksa_provider_stream_free()` returns.
#[no_mangle]
pub unsafe extern "C" fn kuksa_client_open_provider_stream(
    client: *mut KuksaClient,
    buffer_size: usize,
    callback: KuksaProviderStreamCallback,
    user_data: *mut c_void,
    out_stream: *mut *mut KuksaProviderStream,
) -> KuksaStatus {
    clear_last_error();
    if let Some(out) = unsafe { out_stream.as_mut() } {
        *out = ptr::null_mut();
    }
    let Some(client) = (unsafe { client.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "Client pointer is null");
    };
    let Some(out) = (unsafe { out_stream.as_mut() }) else {
        return fail(KuksaStatus::NullPointer, "out_stream pointer is null");
    };
    let Some(cb) = callback else {
        return fail(KuksaStatus::NullPointer, "callback pointer is null");
    };

    let buf_opt = (buffer_size > 0).then_some(buffer_size);
    let mut provider_stream = match client.runtime.block_on(async {
        client
            .inner
            .lock()
            .await
            .open_provider_stream(buf_opt)
            .await
    }) {
        Ok(s) => s,
        Err(err) => return fail_client_error(&err),
    };

    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let ud = SendUserData(user_data);
    let sender = provider_stream.sender;
    let handle = client.runtime.handle().clone();

    client.runtime.spawn(async move {
        let user_data = ud;
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                msg = provider_stream.receiver_stream.message() => match msg {
                    Ok(Some(response)) => {
                        let Some(action) = response.action else {
                            continue;
                        };
                        let mut event = KuksaProviderStreamEvent::default();
                        match action {
                            open_provider_stream_response::Action::ProvideActuationResponse(_) => {
                                event.kind = KuksaProviderEventKind::ProvideActuationResponse;
                            }
                            open_provider_stream_response::Action::PublishValuesResponse(resp) => {
                                event.kind = KuksaProviderEventKind::PublishValuesResponse;
                                event.request_id = resp.request_id;
                                let items: Vec<KuksaPublishValueStatusEntry> = resp
                                    .status
                                    .into_iter()
                                    .map(|(id, err)| KuksaPublishValueStatusEntry {
                                        id,
                                        error: KuksaV2Error {
                                            code: KuksaErrorCode::from_proto(err.code),
                                            message: string_to_c(err.message),
                                        },
                                    })
                                    .collect();
                                let (ptr, len) = vec_into_raw_parts(items);
                                event.publish_statuses = ptr;
                                event.publish_statuses_len = len;
                            }
                            open_provider_stream_response::Action::BatchActuateStreamRequest(req) => {
                                event.kind = KuksaProviderEventKind::BatchActuateStreamRequest;
                                let items: Vec<KuksaActuateRequestItem> = req
                                    .actuate_requests
                                    .into_iter()
                                    .map(|ar| KuksaActuateRequestItem {
                                        signal_id: proto_signal_id_to_c(ar.signal_id),
                                        value: proto_value_to_c(ar.value),
                                    })
                                    .collect();
                                let (ptr, len) = vec_into_raw_parts(items);
                                event.actuate_requests = ptr;
                                event.actuate_requests_len = len;
                            }
                            open_provider_stream_response::Action::ProvideSignalResponse(_) => {
                                event.kind = KuksaProviderEventKind::ProvideSignalResponse;
                            }
                            open_provider_stream_response::Action::UpdateFilterRequest(req) => {
                                event.kind = KuksaProviderEventKind::UpdateFilterRequest;
                                event.request_id = req.request_id;
                                let items: Vec<KuksaFilterUpdateEntry> = req
                                    .filters_update
                                    .into_iter()
                                    .map(|(id, filter)| {
                                        let (has_min, min_ms) = match filter.min_sample_interval {
                                            Some(si) => (true, si.interval_ms),
                                            None => (false, 0),
                                        };
                                        KuksaFilterUpdateEntry {
                                            id,
                                            duration_ms: filter.duration_ms,
                                            has_min_sample_interval: has_min,
                                            min_sample_interval_ms: min_ms,
                                        }
                                    })
                                    .collect();
                                let (ptr, len) = vec_into_raw_parts(items);
                                event.filter_updates = ptr;
                                event.filter_updates_len = len;
                            }
                            open_provider_stream_response::Action::GetProviderValueRequest(req) => {
                                event.kind = KuksaProviderEventKind::GetProviderValueRequest;
                                event.request_id = req.request_id;
                                if let Some(inner_req) = req.request {
                                    event.has_get_value_signal_id = true;
                                    event.get_value_signal_id =
                                        proto_signal_id_to_c(inner_req.signal_id);
                                }
                            }
                        }
                        cb(&event, user_data.0);
                        unsafe { free_provider_event(&mut event) };
                    }
                    Ok(None) => break,
                    Err(status) => {
                        let c_err = CString::new(status.to_string().replace('\0', " "))
                            .unwrap_or_else(|_| CString::default());
                        let event = KuksaProviderStreamEvent {
                            kind: KuksaProviderEventKind::Error,
                            status: KuksaStatus::from_tonic_code(status.code()),
                            error_message: c_err.as_ptr(),
                            ..KuksaProviderStreamEvent::default()
                        };
                        cb(&event, user_data.0);
                        break;
                    }
                }
            }
        }
        let _ = done_tx.send(());
    });

    *out = Box::into_raw(Box::new(KuksaProviderStream {
        handle,
        sender,
        stop_tx: Some(stop_tx),
        done_rx: Some(done_rx),
    }));
    KuksaStatus::Ok
}

/// Sends a `ProvideActuationRequest` on an open provider stream.
///
/// # Safety
/// `stream` must be non-NULL. If `identifiers_len > 0`, `identifiers` must point to at least
/// `identifiers_len` valid `KuksaSignalIdInput` values.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_provide_actuation(
    stream: *mut KuksaProviderStream,
    identifiers: *const KuksaSignalIdInput,
    identifiers_len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    let slice = match unsafe { c_slice(identifiers, identifiers_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "identifiers pointer is null"),
    };
    let mut actuator_identifiers = Vec::with_capacity(slice.len());
    for item in slice {
        match unsafe { c_signal_id_to_proto(item) } {
            Ok(Some(sig)) => actuator_identifiers.push(sig),
            Ok(None) => {
                return fail(
                    KuksaStatus::InvalidArgument,
                    "Signal identifier kind cannot be NONE",
                );
            }
            Err(status) => return fail(status, "Invalid signal identifier"),
        }
    }
    send_request(
        stream,
        open_provider_stream_request::Action::ProvideActuationRequest(ProvideActuationRequest {
            actuator_identifiers,
        }),
    )
}

/// Sends a `PublishValuesRequest` on an open provider stream.
///
/// # Safety
/// `stream` must be non-NULL. If `data_points_len > 0`, `data_points` must point to at least
/// `data_points_len` valid `KuksaIdDatapointInput` values.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_publish_values(
    stream: *mut KuksaProviderStream,
    request_id: u32,
    data_points: *const KuksaIdDatapointInput,
    data_points_len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    let slice = match unsafe { c_slice(data_points, data_points_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "data_points pointer is null"),
    };
    let mut map = HashMap::with_capacity(slice.len());
    for item in slice {
        let value = match unsafe { c_value_to_proto(&item.value) } {
            Ok(v) => v,
            Err(status) => return fail(status, "Invalid datapoint value"),
        };
        map.insert(
            item.id,
            Datapoint {
                timestamp: c_timestamp_to_proto(item.timestamp),
                value: Some(value),
            },
        );
    }
    send_request(
        stream,
        open_provider_stream_request::Action::PublishValuesRequest(PublishValuesRequest {
            request_id,
            data_points: map,
        }),
    )
}

/// Sends a `BatchActuateStreamResponse` acknowledging an actuation request.
///
/// # Safety
/// `stream` and `signal_id` must be non-NULL. `error_message` may be `NULL`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_send_actuate_response(
    stream: *mut KuksaProviderStream,
    signal_id: *const KuksaSignalIdInput,
    error_code: KuksaErrorCode,
    error_message: *const c_char,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    let Some(sig_ref) = (unsafe { signal_id.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "signal_id pointer is null");
    };
    let sig_proto = match unsafe { c_signal_id_to_proto(sig_ref) } {
        Ok(s) => s,
        Err(status) => return fail(status, "Invalid signal identifier"),
    };
    let error = if error_code == KuksaErrorCode::Unspecified && error_message.is_null() {
        None
    } else {
        let msg = if error_message.is_null() {
            String::new()
        } else {
            match unsafe { c_str_to_string(error_message) } {
                Ok(s) => s,
                Err(status) => return fail(status, "Invalid error message string"),
            }
        };
        Some(ProtoError {
            code: error_code as i32,
            message: msg,
        })
    };
    send_request(
        stream,
        open_provider_stream_request::Action::BatchActuateStreamResponse(
            BatchActuateStreamResponse {
                signal_id: sig_proto,
                error,
            },
        ),
    )
}

/// Sends a `ProvideSignalRequest` registering provider ownership of signals.
///
/// # Safety
/// `stream` must be non-NULL. If `signals_len > 0`, `signals` must point to at least `signals_len`
/// valid `KuksaSignalSampleInterval` values.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_provide_signal(
    stream: *mut KuksaProviderStream,
    signals: *const KuksaSignalSampleInterval,
    signals_len: usize,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    let slice = match unsafe { c_slice(signals, signals_len) } {
        Ok(s) => s,
        Err(status) => return fail(status, "signals pointer is null"),
    };
    let mut map = HashMap::with_capacity(slice.len());
    for item in slice {
        map.insert(
            item.id,
            SampleInterval {
                interval_ms: item.interval_ms,
            },
        );
    }
    send_request(
        stream,
        open_provider_stream_request::Action::ProvideSignalRequest(ProvideSignalRequest {
            signals_sample_intervals: map,
        }),
    )
}

/// Sends an `UpdateFilterResponse` on an open provider stream.
///
/// # Safety
/// `stream` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_send_update_filter_response(
    stream: *mut KuksaProviderStream,
    request_id: u32,
    filter_error: KuksaFilterError,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    send_request(
        stream,
        open_provider_stream_request::Action::UpdateFilterResponse(UpdateFilterResponse {
            request_id,
            filter_error: filter_error as i32,
        }),
    )
}

/// Sends a `GetProviderValueResponse` on an open provider stream.
///
/// `datapoint` may be `NULL` to send an empty response.
///
/// # Safety
/// `stream` must be non-NULL. `datapoint` may be `NULL` or point to a valid `KuksaDatapoint`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_send_get_value_response(
    stream: *mut KuksaProviderStream,
    request_id: u32,
    datapoint: *const KuksaDatapoint,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    let data_point = if let Some(dp_ref) = unsafe { datapoint.as_ref() } {
        let value = match unsafe { c_value_to_proto(&dp_ref.value) } {
            Ok(v) => v,
            Err(status) => return fail(status, "Invalid datapoint value"),
        };
        Some(Datapoint {
            timestamp: c_timestamp_to_proto(dp_ref.timestamp),
            value: Some(value),
        })
    } else {
        None
    };
    send_request(
        stream,
        open_provider_stream_request::Action::GetProviderValueResponse(GetProviderValueResponse {
            request_id,
            response: Some(GetValueResponse { data_point }),
        }),
    )
}

/// Sends a `ProviderErrorIndication` on an open provider stream.
///
/// # Safety
/// `stream` must be non-NULL.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_send_error_indication(
    stream: *mut KuksaProviderStream,
    provider_error: KuksaProviderError,
) -> KuksaStatus {
    clear_last_error();
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return fail(KuksaStatus::NullPointer, "stream pointer is null");
    };
    send_request(
        stream,
        open_provider_stream_request::Action::ProviderErrorIndication(ProviderErrorIndication {
            provider_error: provider_error as i32,
        }),
    )
}

/// Cancels an active provider stream, waits for its background listener task to exit, and frees
/// the handle.
///
/// Must NOT be called from inside the stream's own callback. Passing `NULL` is a safe no-op.
///
/// # Safety
/// `stream` must be `NULL` or a pointer returned by `kuksa_client_open_provider_stream()`.
#[no_mangle]
pub unsafe extern "C" fn kuksa_provider_stream_free(stream: *mut KuksaProviderStream) {
    if !stream.is_null() {
        drop(unsafe { Box::from_raw(stream) });
    }
}
