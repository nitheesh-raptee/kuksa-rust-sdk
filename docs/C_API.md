# `kuksa-rust-sdk` C / C++ API Reference

Complete reference for the C FFI bindings generated via `cbindgen` in [`kuksa-rust-sdk/include/kuksa.h`](../kuksa-rust-sdk/include/kuksa.h).

The bindings expose the full `kuksa-rust-sdk` surface:
- **`kuksa.common`** — URI normalization (TCP and Unix domain sockets), error reporting, connection state notifications.
- **`kuksa.val.v2`** (`KuksaClient`) — unary RPCs, path/ID subscriptions, bidirectional `OpenProviderStream` (`KuksaProviderStream`), `ClientTraitV1` compatibility wrappers, protobuf descriptor set.
- **`kuksa.val.v1`** (`KuksaClientV1`) — `ClientTraitV1`, `SDVClientTraitV1`, string/value parsers, protobuf descriptor set.
- **`sdv.databroker.v1`** (`KuksaSdvClient`, deprecated) — `SDVClientTraitV1`, SQL query subscriptions, protobuf descriptor set.

The header is C11/C99-compatible and wrapped in `#ifdef __cplusplus extern "C"` guards for C++ consumers.

---

## Table of Contents
1. [Building and Linking](#building-and-linking)
2. [Connection URIs (TCP and Unix Sockets)](#connection-uris-tcp-and-unix-sockets)
3. [Ownership, Memory, and Thread Safety](#ownership-memory-and-thread-safety)
4. [Quick-Start Examples](#quick-start-examples)
5. [Opaque Handles](#opaque-handles)
6. [Enumerations](#enumerations)
7. [Shared Types and Callbacks](#shared-types-and-callbacks)
8. [Common Functions and Error Handling](#common-functions-and-error-handling)
9. [Memory Management Functions](#memory-management-functions)
10. [`kuksa.val.v2` API (`KuksaClient`)](#kuksavalv2-api-kuksaclient)
11. [`kuksa.val.v2` Provider Stream API (`KuksaProviderStream`)](#kuksavalv2-provider-stream-api-kuksaproviderstream)
12. [`kuksa.val.v1` API (`KuksaClientV1`)](#kuksavalv1-api-kuksaclientv1)
13. [`sdv.databroker.v1` API (`KuksaSdvClient`, deprecated)](#sdvdatabrokerv1-api-kuksasdvclient-deprecated)
14. [Unimplemented Endpoints](#unimplemented-endpoints)

---

## Building and Linking

Ensure submodules (`kuksa-rust-sdk/kuksa-proto`) are initialized:

```bash
git submodule update --init --recursive
```

### Cargo Features

| Feature | Effect |
| --- | --- |
| `ffi` | Enables the C FFI module (`src/ffi/`), Tokio multi-thread runtime, and `cbindgen` header generation into `kuksa-rust-sdk/include/kuksa.h`. |
| `tls` | Enables `tonic/tls-ring` and exports the `*_set_tls_ca_pem` / `*_set_tls_ca_path` functions. Compile C/C++ code with `-DKUKSA_TLS` when linking a TLS-enabled build. |

### Build Commands

```bash
# Release build without TLS (sufficient for Unix domain sockets / plaintext TCP)
cargo build --release -p kuksa-rust-sdk --features ffi

# Release build with TLS
cargo build --release -p kuksa-rust-sdk --features ffi,tls

# Static archive only (useful when cross-compiling for a CMake project)
cargo rustc --release --target aarch64-unknown-linux-gnu \
  -p kuksa-rust-sdk --features ffi --crate-type staticlib
```

Outputs:
- Header: `kuksa-rust-sdk/include/kuksa.h`
- Shared library: `target/<profile>/libkuksa_rust_sdk.so` (native deps: `libgcc_s`, `libm`, `libc`)
- Static archive: `target/<profile>/libkuksa_rust_sdk.a` (link with `-lpthread -ldl -lm -lgcc_s` on Linux)

### Linking with `gcc`

```bash
# Dynamic (add -DKUKSA_TLS if built with --features ffi,tls)
gcc -std=c11 -I kuksa-rust-sdk/include main.c \
    -L target/release -lkuksa_rust_sdk -Wl,-rpath,"$(pwd)/target/release" \
    -o main

# Static (Linux)
gcc -std=c11 -I kuksa-rust-sdk/include main.c \
    target/release/libkuksa_rust_sdk.a -lpthread -ldl -lm -lgcc_s \
    -o main
```

---

## Connection URIs (TCP and Unix Sockets)

All client constructors (`kuksa_client_new`, `kuksa_v1_client_new`, `kuksa_sdv_client_new`), `*_connect_to`, and `kuksa_to_uri` accept both TCP and Unix domain socket URIs (on Unix platforms):

| Input | Accepted | Normalized Form |
| --- | --- | --- |
| `"http://127.0.0.1:55555"` | Yes | `"http://127.0.0.1:55555/"` |
| `"https://broker.example:55555"` | Yes (with `tls`) | `"https://broker.example:55555/"` |
| `"127.0.0.1:55555"` | Yes (defaults to `http`) | `"http://127.0.0.1:55555/"` |
| `"unix:///run/kuksa/databroker.sock"` | Yes | `"unix://localhost/run/kuksa/databroker.sock"` |
| `"unix:/run/kuksa/databroker.sock"` | Yes | `"unix://localhost/run/kuksa/databroker.sock"` |
| `"unix://localhost/run/kuksa/databroker.sock"` | Yes | `"unix://localhost/run/kuksa/databroker.sock"` |
| `"unix://"`, `"unix:///"`, `"unix:relative.sock"` | No (`KUKSA_STATUS_INVALID_ARGUMENT`) | — |

Connections are established lazily on the first RPC unless you call `*_connect()` / `*_connect_to()` explicitly.

---

## Ownership, Memory, and Thread Safety

1. **Error handling:** Fallible functions return `enum KuksaStatus`. `KUKSA_STATUS_OK` (`0`) indicates success. On any non-zero status (or `NULL` returned by `*_new`), call `kuksa_last_error_message()` on the **same thread** to retrieve a human-readable detail string.
2. **Thread-local error string:** The pointer returned by `kuksa_last_error_message()` is owned by the library and remains valid only until the next `kuksa_*` call on the same thread. Do **not** free it.
3. **Static pointers:** Strings from `kuksa_status_string()` and byte slices from `kuksa_*_file_descriptor_set()` are static. Do **not** free them.
4. **Borrowed inputs:** Functions accepting `const` pointers (e.g., `kuksa_client_publish_value`, `kuksa_client_actuate`, `kuksa_client_batch_actuate`, `kuksa_provider_stream_*`) borrow caller data only for the duration of the call. Never call `kuksa_value_free()` on caller-owned stack literals.
5. **Library-allocated outputs:** Every heap allocation returned by the library must be released with its matching `kuksa_*_free()` helper. All `kuksa_*_free()` functions treat `NULL` as a safe no-op and reset struct fields (`kind = NONE`, `data = NULL`, `len = 0`) to prevent accidental double-frees.
6. **Out-parameter reset:** Functions with out-parameters reset every non-`NULL` out-parameter to its empty/default state before validating other arguments (even when returning `KUKSA_STATUS_NULL_POINTER`).
7. **Callbacks and background threads:**
   - Subscription callbacks, connection-state callbacks, and provider-stream callbacks are invoked on a background Tokio worker thread.
   - `user_data` must be thread-safe and remain valid until `kuksa_subscription_free()` or `kuksa_provider_stream_free()` returns.
   - Event payloads passed to callbacks are owned by the library and valid **only during the callback invocation**. Copy any data you need to keep.
   - Do **not** call `kuksa_subscription_free()` or `kuksa_provider_stream_free()` from inside that handle's own callback (would deadlock).
   - Free all `KuksaSubscription` and `KuksaProviderStream` handles before calling `kuksa_*_client_free()`.
8. **No panics across FFI:** Input pointers are null-checked, strings are UTF-8-validated, and SDK methods that are `todo!()` / `unimplemented!()` return `KUKSA_STATUS_UNIMPLEMENTED` cleanly.
9. **Client thread safety:** Each client owns a multi-threaded Tokio runtime and guards its internal client with an async mutex, so concurrent calls on the same client pointer are serialized safely.

---

## Quick-Start Examples

### Publish `Vehicle.Speed` over a Unix Socket (`kuksa.val.v2`)

```c
#include <stdio.h>
#include "kuksa.h"

int main(void) {
    KuksaClient *client = kuksa_client_new("unix:///run/kuksa/databroker.sock");
    if (!client) {
        fprintf(stderr, "kuksa_client_new failed: %s\n", kuksa_last_error_message());
        return 1;
    }

    // Set a JWT only if authentication is enabled on the databroker:
    // kuksa_client_set_access_token(client, "<jwt-token>");

    // Vehicle.Speed is a VSS float (NOT double).
    KuksaValue speed = {
        .kind = KUKSA_VALUE_KIND_FLOAT,
        .data = { .float_val = 42.5f },
    };

    KuksaStatus status = kuksa_client_publish_value(client, "Vehicle.Speed", &speed);
    if (status != KUKSA_STATUS_OK) {
        fprintf(stderr, "publish failed (%s): %s\n",
                kuksa_status_string(status), kuksa_last_error_message());
    } else {
        printf("Published Vehicle.Speed = 42.5\n");
    }

    kuksa_client_free(client);
    return status == KUKSA_STATUS_OK ? 0 : 1;
}
```

### Read a Single Value and Inspect Metadata (`kuksa.val.v2`)

```c
KuksaDatapoint dp;
bool has_dp = false;
KuksaStatus st = kuksa_client_get_value(client, "Vehicle.Speed", &dp, &has_dp);
if (st == KUKSA_STATUS_OK && has_dp) {
    if (dp.value.kind == KUKSA_VALUE_KIND_FLOAT) {
        printf("Speed = %f (ts=%lld.%09d)\n",
               dp.value.data.float_val,
               (long long)dp.timestamp.seconds,
               dp.timestamp.nanos);
    }
    kuksa_datapoint_free(&dp);
}

KuksaMetadataArray meta = {0};
st = kuksa_client_list_metadata(client, "Vehicle", NULL /* defaults to "*" */, &meta);
if (st == KUKSA_STATUS_OK) {
    for (size_t i = 0; i < meta.len; ++i) {
        printf("id=%d path=%s unit=%s\n",
               meta.data[i].id, meta.data[i].path, meta.data[i].unit);
    }
    kuksa_metadata_array_free(&meta);
}
```

### Subscribe by Path (`kuksa.val.v2`)

```c
static void on_update(const KuksaSubscribeEvent *event, void *user_data) {
    (void)user_data;
    if (event->status != KUKSA_STATUS_OK) {
        fprintf(stderr, "stream error (%s): %s\n",
                kuksa_status_string(event->status),
                event->error_message ? event->error_message : "");
        return;
    }
    for (size_t i = 0; i < event->len; ++i) {
        const KuksaSubscribeEntry *e = &event->entries[i];
        if (e->datapoint.value.kind == KUKSA_VALUE_KIND_FLOAT) {
            printf("%s = %f\n", e->path, e->datapoint.value.data.float_val);
        }
    }
}

const char *paths[] = { "Vehicle.Speed", "Vehicle.AverageSpeed" };
KuksaSubscription *sub = NULL;
KuksaStatus st = kuksa_client_subscribe(
    client, paths, 2,
    0 /* default buffer_size */,
    0 /* default min_sample_interval_ms */,
    on_update, NULL, &sub
);
/* ... wait / run application loop ... */
kuksa_subscription_free(sub);
```

### High-Frequency Provider Stream (`kuksa.val.v2`)

```c
static void on_provider_event(const KuksaProviderStreamEvent *ev, void *user_data) {
    (void)user_data;
    switch (ev->kind) {
        case KUKSA_PROVIDER_EVENT_KIND_PROVIDE_SIGNAL_RESPONSE:
            printf("Signal ownership registered\n");
            break;
        case KUKSA_PROVIDER_EVENT_KIND_PUBLISH_VALUES_RESPONSE:
            printf("Publish ack for req=%u (errors=%zu)\n",
                   ev->request_id, ev->publish_statuses_len);
            break;
        case KUKSA_PROVIDER_EVENT_KIND_BATCH_ACTUATE_STREAM_REQUEST:
            printf("Received %zu actuation requests\n", ev->actuate_requests_len);
            break;
        case KUKSA_PROVIDER_EVENT_KIND_ERROR:
            fprintf(stderr, "Provider stream error (%s): %s\n",
                    kuksa_status_string(ev->status),
                    ev->error_message ? ev->error_message : "");
            break;
        default:
            break;
    }
}

const char *paths[] = { "Vehicle.Speed" };
KuksaSignalIdArray ids = {0};
if (kuksa_client_resolve_ids_for_paths(client, paths, 1, &ids) == KUKSA_STATUS_OK && ids.len == 1) {
    int32_t speed_id = ids.data[0].id;
    KuksaProviderStream *stream = NULL;
    if (kuksa_client_open_provider_stream(client, 0, on_provider_event, NULL, &stream) == KUKSA_STATUS_OK) {
        KuksaSignalSampleInterval sig = { .id = speed_id, .interval_ms = 50 };
        kuksa_provider_stream_provide_signal(stream, &sig, 1);

        KuksaIdDatapointInput dp = {
            .id = speed_id,
            .timestamp = { .has_value = false, .seconds = 0, .nanos = 0 },
            .value = { .kind = KUKSA_VALUE_KIND_FLOAT, .data = { .float_val = 55.0f } },
        };
        kuksa_provider_stream_publish_values(stream, 1, &dp, 1);
        kuksa_provider_stream_free(stream);
    }
    kuksa_signal_id_array_free(&ids);
}
```

### TLS Configuration (Requires `--features ffi,tls` and `-DKUKSA_TLS`)

```c
#ifdef KUKSA_TLS
// Pass NULL for domain_name to verify against the URI host.
kuksa_client_set_tls_ca_path(client, "/etc/kuksa/CA.pem", NULL);
// Or from an in-memory PEM string:
// kuksa_client_set_tls_ca_pem(client, pem_str, "localhost");
#endif
```

---

## Opaque Handles

| Handle | Description | Free Function |
| --- | --- | --- |
| `struct KuksaClient` | `kuksa.val.v2` client (`KuksaClientV2`) + Tokio runtime | `kuksa_client_free` |
| `struct KuksaClientV1` | `kuksa.val.v1` client (`kuksa::val::v1::KuksaClient`) + Tokio runtime | `kuksa_v1_client_free` |
| `struct KuksaSdvClient` | Deprecated `sdv.databroker.v1` client (`SDVClient`) + Tokio runtime | `kuksa_sdv_client_free` |
| `struct KuksaSubscription` | Active stream subscription (signal, SQL, or connection-state) | `kuksa_subscription_free` |
| `struct KuksaProviderStream` | Bidirectional `kuksa.val.v2.VAL/OpenProviderStream` | `kuksa_provider_stream_free` |

---

## Enumerations

### `enum KuksaStatus`
- `KUKSA_STATUS_OK = 0`
- `KUKSA_STATUS_NULL_POINTER = 1`
- `KUKSA_STATUS_INVALID_UTF8 = 2`
- `KUKSA_STATUS_INVALID_ARGUMENT = 3`
- `KUKSA_STATUS_CONNECTION_ERROR = 4`
- `KUKSA_STATUS_GRPC_ERROR = 5`
- `KUKSA_STATUS_FUNCTION_ERROR = 6`
- `KUKSA_STATUS_TLS_ERROR = 7`
- `KUKSA_STATUS_NOT_FOUND = 8`
- `KUKSA_STATUS_UNAUTHENTICATED = 9`
- `KUKSA_STATUS_PERMISSION_DENIED = 10`
- `KUKSA_STATUS_UNAVAILABLE = 11`
- `KUKSA_STATUS_INTERNAL_ERROR = 12`
- `KUKSA_STATUS_UNIMPLEMENTED = 13`

### `enum KuksaConnectionState`
- `KUKSA_CONNECTION_STATE_CONNECTED = 0`
- `KUKSA_CONNECTION_STATE_DISCONNECTED = 1`

### `enum KuksaValueKind`
- `KUKSA_VALUE_KIND_NONE = 0`
- `KUKSA_VALUE_KIND_STRING = 1` (`data.string_val`)
- `KUKSA_VALUE_KIND_BOOL = 2` (`data.bool_val`)
- `KUKSA_VALUE_KIND_INT32 = 3` (`data.int32_val`)
- `KUKSA_VALUE_KIND_INT64 = 4` (`data.int64_val`)
- `KUKSA_VALUE_KIND_UINT32 = 5` (`data.uint32_val`)
- `KUKSA_VALUE_KIND_UINT64 = 6` (`data.uint64_val`)
- `KUKSA_VALUE_KIND_FLOAT = 7` (`data.float_val`)
- `KUKSA_VALUE_KIND_DOUBLE = 8` (`data.double_val`)
- `KUKSA_VALUE_KIND_STRING_ARRAY = 9` (`data.string_array`)
- `KUKSA_VALUE_KIND_BOOL_ARRAY = 10` (`data.bool_array`)
- `KUKSA_VALUE_KIND_INT32_ARRAY = 11` (`data.int32_array`)
- `KUKSA_VALUE_KIND_INT64_ARRAY = 12` (`data.int64_array`)
- `KUKSA_VALUE_KIND_UINT32_ARRAY = 13` (`data.uint32_array`)
- `KUKSA_VALUE_KIND_UINT64_ARRAY = 14` (`data.uint64_array`)
- `KUKSA_VALUE_KIND_FLOAT_ARRAY = 15` (`data.float_array`)
- `KUKSA_VALUE_KIND_DOUBLE_ARRAY = 16` (`data.double_array`)

### `enum KuksaDataType` (`kuksa.val.v1` and `kuksa.val.v2`)
- `KUKSA_DATA_TYPE_UNSPECIFIED = 0`
- `KUKSA_DATA_TYPE_STRING = 1`, `BOOLEAN = 2`, `INT8 = 3`, `INT16 = 4`, `INT32 = 5`, `INT64 = 6`
- `KUKSA_DATA_TYPE_UINT8 = 7`, `UINT16 = 8`, `UINT32 = 9`, `UINT64 = 10`, `FLOAT = 11`, `DOUBLE = 12`, `TIMESTAMP = 13`
- `KUKSA_DATA_TYPE_STRING_ARRAY = 20`, `BOOLEAN_ARRAY = 21`, `INT8_ARRAY = 22`, `INT16_ARRAY = 23`, `INT32_ARRAY = 24`, `INT64_ARRAY = 25`
- `KUKSA_DATA_TYPE_UINT8_ARRAY = 26`, `UINT16_ARRAY = 27`, `UINT32_ARRAY = 28`, `UINT64_ARRAY = 29`, `FLOAT_ARRAY = 30`, `DOUBLE_ARRAY = 31`, `TIMESTAMP_ARRAY = 32`

### `enum KuksaEntryType` (`kuksa.val.v1` and `kuksa.val.v2`)
- `KUKSA_ENTRY_TYPE_UNSPECIFIED = 0`
- `KUKSA_ENTRY_TYPE_ATTRIBUTE = 1`
- `KUKSA_ENTRY_TYPE_SENSOR = 2`
- `KUKSA_ENTRY_TYPE_ACTUATOR = 3`

### Provider Stream Enums (`kuksa.val.v2`)
- **`KuksaErrorCode`:** `UNSPECIFIED = 0`, `OK = 1`, `INVALID_ARGUMENT = 2`, `NOT_FOUND = 3`, `PERMISSION_DENIED = 4`
- **`KuksaFilterError`:** `UNSPECIFIED = 0`, `UNKNOWN_SIGNAL_ID = 1`
- **`KuksaProviderError`:** `UNSPECIFIED = 0`, `NETWORK_ERROR = 1`, `OVERLOAD = 2`
- **`KuksaSignalIdKind`:** `NONE = 0`, `ID = 1`, `PATH = 2`
- **`KuksaProviderEventKind`:** `ERROR = 0`, `PROVIDE_ACTUATION_RESPONSE = 1`, `PUBLISH_VALUES_RESPONSE = 2`, `BATCH_ACTUATE_STREAM_REQUEST = 3`, `PROVIDE_SIGNAL_RESPONSE = 4`, `UPDATE_FILTER_REQUEST = 5`, `GET_PROVIDER_VALUE_REQUEST = 6`

### `kuksa.val.v1` Enums
- **`KuksaV1View`:** `UNSPECIFIED = 0`, `CURRENT_VALUE = 1`, `TARGET_VALUE = 2`, `METADATA = 3`, `FIELDS = 10`, `ALL = 20`
- **`KuksaV1Field`:** `UNSPECIFIED = 0`, `PATH = 1`, `VALUE = 2`, `ACTUATOR_TARGET = 3`, `METADATA = 10`, `METADATA_DATA_TYPE = 11`, `METADATA_DESCRIPTION = 12`, `METADATA_ENTRY_TYPE = 13`, `METADATA_COMMENT = 14`, `METADATA_DEPRECATION = 15`, `METADATA_UNIT = 16`, `METADATA_VALUE_RESTRICTION = 17`, `METADATA_ACTUATOR = 20`, `METADATA_SENSOR = 30`, `METADATA_ATTRIBUTE = 40`
- **`KuksaV1EntrySpecificKind`:** `NONE = 0`, `ACTUATOR = 1`, `SENSOR = 2`, `ATTRIBUTE = 3`
- **`KuksaV1ValueRestrictionKind`:** `NONE = 0`, `STRING = 1`, `SIGNED = 2`, `UNSIGNED = 3`, `FLOATING_POINT = 4`

### `sdv.databroker.v1` Enums (note distinct numbering from v1/v2)
- **`KuksaSdvDataType`:** `STRING = 0`, `BOOL = 1`, `INT8 = 2`, `INT16 = 3`, `INT32 = 4`, `INT64 = 5`, `UINT8 = 6`, `UINT16 = 7`, `UINT32 = 8`, `UINT64 = 9`, `FLOAT = 10`, `DOUBLE = 11`, `STRING_ARRAY = 20`, `BOOL_ARRAY = 21`, `INT8_ARRAY = 22`, `INT16_ARRAY = 23`, `INT32_ARRAY = 24`, `INT64_ARRAY = 25`, `UINT8_ARRAY = 26`, `UINT16_ARRAY = 27`, `UINT32_ARRAY = 28`, `UINT64_ARRAY = 29`, `FLOAT_ARRAY = 30`, `DOUBLE_ARRAY = 31`
- **`KuksaSdvEntryType`:** `UNSPECIFIED = 0`, `SENSOR = 1`, `ACTUATOR = 2`, `ATTRIBUTE = 3`
- **`KuksaSdvChangeType`:** `STATIC = 0`, `ON_CHANGE = 1`, `CONTINUOUS = 2`
- **`KuksaSdvDatapointError`:** `UNKNOWN_DATAPOINT = 0`, `INVALID_TYPE = 1`, `ACCESS_DENIED = 2`, `INTERNAL_ERROR = 3`, `OUT_OF_BOUNDS = 4`
- **`KuksaSdvFailure`:** `INVALID_VALUE = 0`, `NOT_AVAILABLE = 1`, `UNKNOWN_DATAPOINT = 2`, `ACCESS_DENIED = 3`, `INTERNAL_ERROR = 4`

---

## Shared Types and Callbacks

- **`KuksaByteSlice`** — `{ const uint8_t *data; size_t len; }` (static read-only view; do not free).
- **`KuksaTimestamp`** — `{ bool has_value; int64_t seconds; int32_t nanos; }`.
- **Typed arrays** — `{ T *data; size_t len; }` for `KuksaStringArray` (`char **`), `KuksaBoolArray`, `KuksaInt32Array`, `KuksaInt64Array`, `KuksaUint32Array`, `KuksaUint64Array`, `KuksaFloatArray`, `KuksaDoubleArray`.
- **`KuksaValue`** — `{ enum KuksaValueKind kind; union KuksaValueData data; }`.
- **`KuksaDatapoint`** — `{ struct KuksaTimestamp timestamp; struct KuksaValue value; }`.
- **`KuksaDatapointArray`** — `{ struct KuksaDatapoint *data; size_t len; }`.

### Callback Typedefs

```c
typedef void (*KuksaConnectionStateCallback)(enum KuksaConnectionState state, void *user_data);
typedef void (*KuksaSubscribeCallback)(const struct KuksaSubscribeEvent *event, void *user_data);
typedef void (*KuksaSubscribeByIdCallback)(const struct KuksaSubscribeByIdEvent *event, void *user_data);
typedef void (*KuksaProviderStreamCallback)(const struct KuksaProviderStreamEvent *event, void *user_data);
typedef void (*KuksaV1SubscribeCallback)(const struct KuksaV1SubscribeEvent *event, void *user_data);
typedef void (*KuksaSdvSubscribeCallback)(const struct KuksaSdvSubscribeEvent *event, void *user_data);
```

---

## Common Functions and Error Handling

```c
const char *kuksa_last_error_message(void);
const char *kuksa_status_string(enum KuksaStatus status);
enum KuksaStatus kuksa_to_uri(const char *uri, char **out_uri);
```

- `kuksa_last_error_message`: returns the thread-local error detail from the most recent failing `kuksa_*` call on this thread, or `NULL`.
- `kuksa_status_string`: returns a static description string for `status`.
- `kuksa_to_uri`: parses and normalizes a TCP or `unix:` URI; free `*out_uri` with `kuksa_string_free()`.

---

## Memory Management Functions

All functions accept `NULL` safely as a no-op.

```c
void kuksa_string_free(char *s);
void kuksa_value_free(struct KuksaValue *value);
void kuksa_datapoint_free(struct KuksaDatapoint *datapoint);
void kuksa_datapoint_array_free(struct KuksaDatapointArray *array);
void kuksa_metadata_free(struct KuksaMetadata *metadata);
void kuksa_metadata_array_free(struct KuksaMetadataArray *array);
void kuksa_server_info_free(struct KuksaServerInfo *info);
void kuksa_signal_id_array_free(struct KuksaSignalIdArray *array);
void kuksa_subscription_free(struct KuksaSubscription *subscription);
void kuksa_provider_stream_free(struct KuksaProviderStream *stream);
void kuksa_v1_data_entry_free(struct KuksaV1DataEntry *entry);
void kuksa_v1_data_entry_array_free(struct KuksaV1DataEntryArray *array);
void kuksa_sdv_datapoint_free(struct KuksaSdvDatapoint *dp);
void kuksa_sdv_named_datapoint_array_free(struct KuksaSdvNamedDatapointArray *array);
void kuksa_sdv_id_error_array_free(struct KuksaSdvIdErrorArray *array);
void kuksa_sdv_path_error_array_free(struct KuksaSdvPathErrorArray *array);
void kuksa_sdv_metadata_array_free(struct KuksaSdvMetadataArray *array);
```

---

## `kuksa.val.v2` API (`KuksaClient`)

### Descriptor, Lifecycle, and Configuration

```c
struct KuksaByteSlice kuksa_v2_file_descriptor_set(void);
struct KuksaClient *kuksa_client_new(const char *uri);
void kuksa_client_free(struct KuksaClient *client);
char *kuksa_client_get_uri(const struct KuksaClient *client);
enum KuksaStatus kuksa_client_set_access_token(struct KuksaClient *client, const char *token);
bool kuksa_client_is_connected(const struct KuksaClient *client);
enum KuksaStatus kuksa_client_connect(struct KuksaClient *client);
enum KuksaStatus kuksa_client_connect_to(struct KuksaClient *client, const char *uri);
enum KuksaStatus kuksa_client_subscribe_to_connection_state(
    struct KuksaClient *client,
    KuksaConnectionStateCallback callback,
    void *user_data,
    struct KuksaSubscription **out_subscription);

#if defined(KUKSA_TLS)
enum KuksaStatus kuksa_client_set_tls_ca_pem(
    struct KuksaClient *client, const char *ca_pem, const char *domain_name);
enum KuksaStatus kuksa_client_set_tls_ca_path(
    struct KuksaClient *client, const char *ca_path, const char *domain_name);
#endif
```

- Free `kuksa_client_get_uri()` with `kuksa_string_free()`.
- Free `*out_subscription` with `kuksa_subscription_free()`.

### Unary RPCs and Subscriptions (`ClientTraitV2`)

```c
enum KuksaStatus kuksa_client_get_value(
    struct KuksaClient *client,
    const char *path,
    struct KuksaDatapoint *out_datapoint,
    bool *out_has_datapoint);

enum KuksaStatus kuksa_client_get_values(
    struct KuksaClient *client,
    const char *const *paths,
    size_t paths_len,
    struct KuksaDatapointArray *out_datapoints);

enum KuksaStatus kuksa_client_publish_value(
    struct KuksaClient *client,
    const char *path,
    const struct KuksaValue *value);

enum KuksaStatus kuksa_client_actuate(
    struct KuksaClient *client,
    const char *path,
    const struct KuksaValue *value);

enum KuksaStatus kuksa_client_batch_actuate(
    struct KuksaClient *client,
    const struct KuksaActuateEntry *entries,
    size_t entries_len);

enum KuksaStatus kuksa_client_list_metadata(
    struct KuksaClient *client,
    const char *root,
    const char *filter, /* NULL defaults to "*" */
    struct KuksaMetadataArray *out_metadata);

enum KuksaStatus kuksa_client_resolve_ids_for_paths(
    struct KuksaClient *client,
    const char *const *paths,
    size_t paths_len,
    struct KuksaSignalIdArray *out_ids);

enum KuksaStatus kuksa_client_get_server_info(
    struct KuksaClient *client,
    struct KuksaServerInfo *out_info);

enum KuksaStatus kuksa_client_subscribe(
    struct KuksaClient *client,
    const char *const *paths,
    size_t paths_len,
    uint32_t buffer_size,            /* 0 = server default */
    uint32_t min_sample_interval_ms, /* 0 = no filter */
    KuksaSubscribeCallback callback,
    void *user_data,
    struct KuksaSubscription **out_subscription);

enum KuksaStatus kuksa_client_subscribe_by_id(
    struct KuksaClient *client,
    const int32_t *signal_ids,
    size_t signal_ids_len,
    uint32_t buffer_size,            /* 0 = server default */
    uint32_t min_sample_interval_ms, /* 0 = no filter */
    KuksaSubscribeByIdCallback callback,
    void *user_data,
    struct KuksaSubscription **out_subscription);

enum KuksaStatus kuksa_client_provide_actuation(
    struct KuksaClient *_client, const char *_path); /* Always returns UNIMPLEMENTED */
```

Output structs & matching free helpers:
- `KuksaDatapoint` (`kuksa_client_get_value`, only when `*out_has_datapoint == true`) → `kuksa_datapoint_free()`.
- `KuksaDatapointArray` (`kuksa_client_get_values`) → `kuksa_datapoint_array_free()`.
- `KuksaMetadataArray` (`kuksa_client_list_metadata`) → `kuksa_metadata_array_free()`.
  - Fields of `KuksaMetadata`: `path`, `id`, `data_type`, `entry_type`, `description`, `comment`, `deprecation`, `unit`, `allowed_values`, `min`, `max`, `has_min_sample_interval`, `min_sample_interval_ms`.
- `KuksaSignalIdArray` (`kuksa_client_resolve_ids_for_paths`) → `kuksa_signal_id_array_free()`.
  - Fields of `KuksaSignalIdEntry`: `path`, `id`.
- `KuksaServerInfo` (`kuksa_client_get_server_info`) → `kuksa_server_info_free()`.
  - Fields: `name`, `version`, `commit_hash`.
- `KuksaSubscribeEvent` / `KuksaSubscribeByIdEvent` — library-owned during callback only.
- `KuksaActuateEntry` — input `{ const char *path; struct KuksaValue value; }`.

### `ClientTraitV1` Compatibility Methods on `KuksaClient`

```c
enum KuksaStatus kuksa_client_v1_set_current_values(
    struct KuksaClient *client,
    const struct KuksaV1NamedDatapointInput *datapoints,
    size_t len);

enum KuksaStatus kuksa_client_v1_get_current_values(
    struct KuksaClient *client,
    const char *const *paths,
    size_t paths_len,
    struct KuksaV1DataEntryArray *out_entries);

enum KuksaStatus kuksa_client_v1_set_target_values(
    struct KuksaClient *client,
    const struct KuksaV1NamedDatapointInput *datapoints,
    size_t len);

enum KuksaStatus kuksa_client_v1_get_metadata(
    struct KuksaClient *client,
    const char *const *paths,
    size_t paths_len,
    struct KuksaV1DataEntryArray *out_entries);

/* Always return KUKSA_STATUS_UNIMPLEMENTED — see "Unimplemented Endpoints" below. */
enum KuksaStatus kuksa_client_v1_get_target_values(
    struct KuksaClient *_client, const char *const *_paths, size_t _paths_len,
    struct KuksaV1DataEntryArray *out_entries);
enum KuksaStatus kuksa_client_v1_subscribe_target_values(
    struct KuksaClient *_client, const char *const *_paths, size_t _paths_len,
    KuksaV1SubscribeCallback _callback, void *_user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_client_v1_subscribe_current_values(
    struct KuksaClient *_client, const char *const *_paths, size_t _paths_len,
    KuksaV1SubscribeCallback _callback, void *_user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_client_v1_subscribe(
    struct KuksaClient *_client, const char *const *_paths, size_t _paths_len,
    KuksaV1SubscribeCallback _callback, void *_user_data,
    struct KuksaSubscription **out_subscription);
```

---

## `kuksa.val.v2` Provider Stream API (`KuksaProviderStream`)

Full bidirectional streaming interface for registering actuators/signals, publishing high-frequency updates, and responding to databroker requests.

```c
enum KuksaStatus kuksa_client_open_provider_stream(
    struct KuksaClient *client,
    size_t buffer_size, /* 0 = SDK default */
    KuksaProviderStreamCallback callback,
    void *user_data,
    struct KuksaProviderStream **out_stream);

enum KuksaStatus kuksa_provider_stream_provide_actuation(
    struct KuksaProviderStream *stream,
    const struct KuksaSignalIdInput *identifiers,
    size_t identifiers_len);

enum KuksaStatus kuksa_provider_stream_publish_values(
    struct KuksaProviderStream *stream,
    uint32_t request_id,
    const struct KuksaIdDatapointInput *data_points,
    size_t data_points_len);

enum KuksaStatus kuksa_provider_stream_send_actuate_response(
    struct KuksaProviderStream *stream,
    const struct KuksaSignalIdInput *signal_id,
    enum KuksaErrorCode error_code,
    const char *error_message /* may be NULL */);

enum KuksaStatus kuksa_provider_stream_provide_signal(
    struct KuksaProviderStream *stream,
    const struct KuksaSignalSampleInterval *signals,
    size_t signals_len);

enum KuksaStatus kuksa_provider_stream_send_update_filter_response(
    struct KuksaProviderStream *stream,
    uint32_t request_id,
    enum KuksaFilterError filter_error);

enum KuksaStatus kuksa_provider_stream_send_get_value_response(
    struct KuksaProviderStream *stream,
    uint32_t request_id,
    const struct KuksaDatapoint *datapoint /* NULL sends empty response */);

enum KuksaStatus kuksa_provider_stream_send_error_indication(
    struct KuksaProviderStream *stream,
    enum KuksaProviderError provider_error);

void kuksa_provider_stream_free(struct KuksaProviderStream *stream);
```

Key structs:
- `KuksaSignalIdInput`: `{ kind, id, const char *path }` (input).
- `KuksaSignalId`: `{ kind, id, char *path }` (output inside events).
- `KuksaIdDatapointInput`: `{ int32_t id; KuksaTimestamp timestamp; KuksaValue value; }`.
- `KuksaSignalSampleInterval`: `{ int32_t id; uint32_t interval_ms; }`.
- `KuksaProviderStreamEvent`: tagged by `kind` (`KuksaProviderEventKind`):
  - `ERROR`: inspect `status` and `error_message`.
  - `PROVIDE_ACTUATION_RESPONSE` / `PROVIDE_SIGNAL_RESPONSE`: acknowledgment only.
  - `PUBLISH_VALUES_RESPONSE`: `request_id`, `publish_statuses[publish_statuses_len]` (`{ id, error: { code, message } }`).
  - `BATCH_ACTUATE_STREAM_REQUEST`: `actuate_requests[actuate_requests_len]` (`{ signal_id, value }`).
  - `UPDATE_FILTER_REQUEST`: `request_id`, `filter_updates[filter_updates_len]` (`{ id, duration_ms, has_min_sample_interval, min_sample_interval_ms }`).
  - `GET_PROVIDER_VALUE_REQUEST`: `request_id`, `has_get_value_signal_id`, `get_value_signal_id`.

---

## `kuksa.val.v1` API (`KuksaClientV1`)

### Descriptor and Value Parsers

```c
struct KuksaByteSlice kuksa_v1_file_descriptor_set(void);
enum KuksaStatus kuksa_v1_data_type_from_str(
    const char *type_name, enum KuksaDataType *out_data_type);
enum KuksaStatus kuksa_v1_value_parse(
    enum KuksaDataType data_type, const char *value_str, struct KuksaValue *out_value);
```

- `kuksa_v1_data_type_from_str` accepts VSS names such as `"string"`, `"bool"`, `"int32"`, `"float"`, `"double"`, and `"[]"` array forms (case-insensitive).
- Free `*out_value` from `kuksa_v1_value_parse()` with `kuksa_value_free()`.

### Lifecycle and Configuration

```c
struct KuksaClientV1 *kuksa_v1_client_new(const char *uri);
void kuksa_v1_client_free(struct KuksaClientV1 *client);
char *kuksa_v1_client_get_uri(const struct KuksaClientV1 *client);
enum KuksaStatus kuksa_v1_client_set_access_token(struct KuksaClientV1 *client, const char *token);
bool kuksa_v1_client_is_connected(const struct KuksaClientV1 *client);
enum KuksaStatus kuksa_v1_client_connect(struct KuksaClientV1 *client);
enum KuksaStatus kuksa_v1_client_connect_to(struct KuksaClientV1 *client, const char *uri);
enum KuksaStatus kuksa_v1_client_subscribe_to_connection_state(
    struct KuksaClientV1 *client,
    KuksaConnectionStateCallback callback,
    void *user_data,
    struct KuksaSubscription **out_subscription);

#if defined(KUKSA_TLS)
enum KuksaStatus kuksa_v1_client_set_tls_ca_pem(
    struct KuksaClientV1 *client, const char *ca_pem, const char *domain_name);
enum KuksaStatus kuksa_v1_client_set_tls_ca_path(
    struct KuksaClientV1 *client, const char *ca_path, const char *domain_name);
#endif
```

### `ClientTraitV1` Methods

```c
enum KuksaStatus kuksa_v1_client_set_current_values(
    struct KuksaClientV1 *client,
    const struct KuksaV1NamedDatapointInput *datapoints, size_t len);
enum KuksaStatus kuksa_v1_client_get_current_values(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    struct KuksaV1DataEntryArray *out_entries);
enum KuksaStatus kuksa_v1_client_get_target_values(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    struct KuksaV1DataEntryArray *out_entries);
enum KuksaStatus kuksa_v1_client_set_target_values(
    struct KuksaClientV1 *client,
    const struct KuksaV1NamedDatapointInput *datapoints, size_t len);
enum KuksaStatus kuksa_v1_client_subscribe_target_values(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    KuksaV1SubscribeCallback callback, void *user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_v1_client_subscribe_current_values(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    KuksaV1SubscribeCallback callback, void *user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_v1_client_subscribe(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    KuksaV1SubscribeCallback callback, void *user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_v1_client_get_metadata(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    struct KuksaV1DataEntryArray *out_entries);
```

### `SDVClientTraitV1` Methods on `KuksaClientV1`

```c
enum KuksaStatus kuksa_v1_client_sdv_update_datapoints(
    struct KuksaClientV1 *client,
    const struct KuksaSdvNamedDatapointInput *datapoints, size_t len,
    struct KuksaSdvIdErrorArray *out_errors);
enum KuksaStatus kuksa_v1_client_sdv_get_datapoints(
    struct KuksaClientV1 *client,
    const char *const *paths, size_t paths_len,
    struct KuksaSdvNamedDatapointArray *out_datapoints);
enum KuksaStatus kuksa_v1_client_sdv_set_datapoints(
    struct KuksaClientV1 *client,
    const struct KuksaSdvNamedDatapointInput *datapoints, size_t len,
    struct KuksaSdvPathErrorArray *out_errors);

/* Always return KUKSA_STATUS_UNIMPLEMENTED — see "Unimplemented Endpoints" below. */
enum KuksaStatus kuksa_v1_client_sdv_get_metadata(
    struct KuksaClientV1 *_client, const char *const *_paths, size_t _paths_len,
    struct KuksaSdvMetadataArray *out_metadata);
enum KuksaStatus kuksa_v1_client_sdv_subscribe(
    struct KuksaClientV1 *_client, const char *_query,
    struct KuksaSubscription **out_subscription);
```

Key structs:
- `KuksaV1DataEntry`: `path`, `has_value`, `value`, `has_actuator_target`, `actuator_target`, `has_metadata`, `metadata`. Free with `kuksa_v1_data_entry_free()` / `kuksa_v1_data_entry_array_free()`.
- `KuksaV1Metadata`: `data_type`, `entry_type`, nullable `description`/`comment`/`deprecation`/`unit`, `value_restriction` (`KuksaV1ValueRestriction`), `entry_specific`.
- `KuksaV1EntryUpdate`: `has_entry`, `entry`, `fields[fields_len]`.

---

## `sdv.databroker.v1` API (`KuksaSdvClient`, deprecated)

Note: The `sdv.databroker.v1` protocol is deprecated and requires starting Databroker with `--enable-databroker-v1`.

```c
struct KuksaByteSlice kuksa_sdv_file_descriptor_set(void);
struct KuksaSdvClient *kuksa_sdv_client_new(const char *uri);
void kuksa_sdv_client_free(struct KuksaSdvClient *client);
char *kuksa_sdv_client_get_uri(const struct KuksaSdvClient *client);
enum KuksaStatus kuksa_sdv_client_set_access_token(struct KuksaSdvClient *client, const char *token);
bool kuksa_sdv_client_is_connected(const struct KuksaSdvClient *client);
enum KuksaStatus kuksa_sdv_client_connect(struct KuksaSdvClient *client);
enum KuksaStatus kuksa_sdv_client_connect_to(struct KuksaSdvClient *client, const char *uri);
enum KuksaStatus kuksa_sdv_client_subscribe_to_connection_state(
    struct KuksaSdvClient *client,
    KuksaConnectionStateCallback callback,
    void *user_data,
    struct KuksaSubscription **out_subscription);

#if defined(KUKSA_TLS)
enum KuksaStatus kuksa_sdv_client_set_tls_ca_pem(
    struct KuksaSdvClient *client, const char *ca_pem, const char *domain_name);
enum KuksaStatus kuksa_sdv_client_set_tls_ca_path(
    struct KuksaSdvClient *client, const char *ca_path, const char *domain_name);
#endif

enum KuksaStatus kuksa_sdv_client_update_datapoints(
    struct KuksaSdvClient *client,
    const struct KuksaSdvNamedDatapointInput *datapoints, size_t len,
    struct KuksaSdvIdErrorArray *out_errors);
enum KuksaStatus kuksa_sdv_client_get_datapoints(
    struct KuksaSdvClient *client,
    const char *const *paths, size_t paths_len,
    struct KuksaSdvNamedDatapointArray *out_datapoints);
enum KuksaStatus kuksa_sdv_client_subscribe(
    struct KuksaSdvClient *client,
    const char *query, /* e.g. "SELECT Vehicle.Speed" */
    KuksaSdvSubscribeCallback callback, void *user_data,
    struct KuksaSubscription **out_subscription);
enum KuksaStatus kuksa_sdv_client_set_datapoints(
    struct KuksaSdvClient *client,
    const struct KuksaSdvNamedDatapointInput *datapoints, size_t len,
    struct KuksaSdvPathErrorArray *out_errors);
enum KuksaStatus kuksa_sdv_client_get_metadata(
    struct KuksaSdvClient *client,
    const char *const *paths, size_t paths_len,
    struct KuksaSdvMetadataArray *out_metadata);
```

Key structs & free helpers:
- `KuksaSdvDatapoint`: `timestamp`, `has_failure`, `failure` (`KuksaSdvFailure`), `value` (`KuksaValue`) → `kuksa_sdv_datapoint_free()`.
- `KuksaSdvNamedDatapointArray` (`get_datapoints`) → `kuksa_sdv_named_datapoint_array_free()`.
- `KuksaSdvIdErrorArray` (`update_datapoints`) → `kuksa_sdv_id_error_array_free()`.
- `KuksaSdvPathErrorArray` (`set_datapoints`) → `kuksa_sdv_path_error_array_free()`.
- `KuksaSdvMetadataArray` (`get_metadata`) → `kuksa_sdv_metadata_array_free()`.

---

## Unimplemented Endpoints

The following functions mirror trait methods that are `todo!()` or `unimplemented!()` in `kuksa-rust-sdk`. Rather than panicking across the FFI boundary, they always return `KUKSA_STATUS_UNIMPLEMENTED` with a descriptive error message:

| Function | Reason | Alternative |
| --- | --- | --- |
| `kuksa_client_provide_actuation` | `ClientTraitV2::provide_actuation` is `todo!()` in SDK | `kuksa_client_open_provider_stream` + `kuksa_provider_stream_provide_actuation` |
| `kuksa_client_v1_get_target_values` | Target values are not stored in `kuksa.val.v2` | Use `kuksa_v1_client_get_target_values` on `KuksaClientV1` |
| `kuksa_client_v1_subscribe_target_values` | Target values are not stored in `kuksa.val.v2` | Use `kuksa_v1_client_subscribe_target_values` on `KuksaClientV1` |
| `kuksa_client_v1_subscribe_current_values` | `ConvertToV1` for v2 streams is `unimplemented!()` | `kuksa_client_subscribe` |
| `kuksa_client_v1_subscribe` | `ConvertToV1` for v2 streams is `unimplemented!()` | `kuksa_client_subscribe` |
| `kuksa_v1_client_sdv_get_metadata` | `ConvertToSDV` for v1 metadata is `unimplemented!()` | `kuksa_v1_client_get_metadata` |
| `kuksa_v1_client_sdv_subscribe` | SQL queries are not supported by `kuksa.val.v1` | `kuksa_v1_client_subscribe` or `kuksa_sdv_client_subscribe` |
