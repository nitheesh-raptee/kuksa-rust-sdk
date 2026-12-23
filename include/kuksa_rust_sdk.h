#ifndef KUKSA_RUST_SDK_H
#define KUKSA_RUST_SDK_H

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef enum KuksaStatus {
  KuksaStatus_Ok = 0,
  KuksaStatus_InvalidArgument = 1,
  KuksaStatus_ClientError = 2,
  KuksaStatus_UnsupportedValue = 3,
} KuksaStatus;

typedef enum KuksaValueKind {
  KuksaValueKind_None = 0,
  KuksaValueKind_Bool = 1,
  KuksaValueKind_Int32 = 2,
  KuksaValueKind_Int64 = 3,
  KuksaValueKind_Uint32 = 4,
  KuksaValueKind_Uint64 = 5,
  KuksaValueKind_Float = 6,
  KuksaValueKind_Double = 7,
  KuksaValueKind_String = 8,
} KuksaValueKind;

typedef struct KuksaClient KuksaClient;

typedef union KuksaValueData {
  bool boolean;
  int32_t int32_value;
  int64_t int64_value;
  uint32_t uint32_value;
  uint64_t uint64_value;
  float float_value;
  double double_value;
  char *string_value;
} KuksaValueData;

typedef struct KuksaValue {
  enum KuksaValueKind kind;
  union KuksaValueData data;
} KuksaValue;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Create a v2 client handle for a server URI.
 *
 * # Safety
 * `host` must be a valid NUL-terminated string. `output` and a non-null `error`
 * must point to writable pointer storage.
 */
enum KuksaStatus kuksa_client_new(const char *host, struct KuksaClient **output, char **error);

/**
 * Destroy a client handle returned by `kuksa_client_new`.
 *
 * # Safety
 * `client` must be null or a live handle returned by `kuksa_client_new`.
 */
void kuksa_client_destroy(struct KuksaClient *client);

/**
 * Connect the client to its configured server.
 *
 * # Safety
 * `client` must be null or a live handle returned by `kuksa_client_new`. A
 * non-null `error` must point to writable pointer storage.
 */
enum KuksaStatus kuksa_client_connect(struct KuksaClient *client, char **error);

/**
 * Configure the bearer access token used by this client.
 *
 * # Safety
 * `client` must be null or a live handle returned by `kuksa_client_new`.
 * `token` must be a valid NUL-terminated string. A non-null `error` must point
 * to writable pointer storage.
 */
enum KuksaStatus kuksa_client_set_access_token(struct KuksaClient *client,
                                               const char *token,
                                               char **error);

/**
 * Read a v2 signal value.
 *
 * # Safety
 * `client` must be null or a live handle returned by `kuksa_client_new`.
 * `path` must be a valid NUL-terminated string. A non-null `output` and
 * non-null `error` must point to writable storage.
 */
enum KuksaStatus kuksa_client_get_value(struct KuksaClient *client,
                                        const char *path,
                                        struct KuksaValue *output,
                                        char **error);

/**
 * Publish a scalar v2 signal value.
 *
 * # Safety
 * `client` must be null or a live handle returned by `kuksa_client_new`.
 * `path` must be a valid NUL-terminated string. If `value.kind` is `String`,
 * its string pointer must be a valid NUL-terminated string. A non-null `error`
 * must point to writable pointer storage.
 */
enum KuksaStatus kuksa_client_publish_value(struct KuksaClient *client,
                                            const char *path,
                                            struct KuksaValue value,
                                            char **error);

/**
 * Release a string owned by a value returned from `kuksa_client_get_value`.
 *
 * # Safety
 * `value` must be null or point to a live value returned by
 * `kuksa_client_get_value`.
 */
void kuksa_value_destroy(struct KuksaValue *value);

/**
 * Release an error string allocated by a C API function.
 *
 * # Safety
 * `value` must be null or a string pointer returned by a C API function that
 * has not already been freed.
 */
void kuksa_string_free(char *value);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* KUKSA_RUST_SDK_H */
