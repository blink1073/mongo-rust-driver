#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>


/**
 * Error type discriminator
 */
enum ErrorType
#if __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // __STDC_VERSION__ >= 202311L
 {
  Server = 0,
  InsertMany = 1,
  BulkWrite = 2,
  Io = 3,
  ServerSelection = 4,
  Timeout = 5,
  Auth = 6,
  InvalidArgument = 7,
  Transaction = 8,
  IncompatibleServer = 9,
  InvalidResponse = 10,
  ChangeStream = 11,
  Shutdown = 12,
};
#if __STDC_VERSION__ >= 202311L
typedef enum ErrorType ErrorType;
#else
typedef uint8_t ErrorType;
#endif // __STDC_VERSION__ >= 202311L

/**
 * Read preference mode constants.
 */
enum ReadPreferenceKind
#if __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // __STDC_VERSION__ >= 202311L
 {
  /**
   * Read from the primary only.
   */
  Primary = 0,
  /**
   * Read from the primary if available, otherwise a secondary.
   */
  PrimaryPreferred = 1,
  /**
   * Read from a secondary only.
   */
  Secondary = 2,
  /**
   * Read from a secondary if available, otherwise the primary.
   */
  SecondaryPreferred = 3,
  /**
   * Read from the nearest member.
   */
  Nearest = 4,
};
#if __STDC_VERSION__ >= 202311L
typedef enum ReadPreferenceKind ReadPreferenceKind;
#else
typedef uint8_t ReadPreferenceKind;
#endif // __STDC_VERSION__ >= 202311L

/**
 * A MongoDB client session. This struct represents a logical session used for ordering sequential
 * operations. To create a `ClientSession`, call `start_session` on a `Client`.
 *
 * `ClientSession` instances are not thread safe or fork safe. They can only be used by one thread
 * or process at a time.
 *
 * ## Transactions
 * Transactions are used to execute a series of operations across multiple documents and
 * collections atomically. For more information about when and how to use transactions in MongoDB,
 * see the [manual](https://www.mongodb.com/docs/manual/core/transactions/).
 *
 * Transactions are associated with a `ClientSession`. To begin a transaction, call
 * [`ClientSession::start_transaction`] on a `ClientSession`. The `ClientSession` must be passed to
 * operations to be executed within the transaction.
 *
 * ```rust
 * use mongodb::{
 *     bson::{doc, Document},
 *     error::{Result, TRANSIENT_TRANSACTION_ERROR, UNKNOWN_TRANSACTION_COMMIT_RESULT},
 *     options::{Acknowledgment, ReadConcern, TransactionOptions, WriteConcern},
 * #   Client,
 *     ClientSession,
 *     Collection,
 * };
 *
 * # async fn do_stuff() -> Result<()> {
 * # let client = Client::with_uri_str("mongodb://example.com").await?;
 * # let coll: Collection<Document> = client.database("foo").collection("bar");
 * let mut session = client.start_session().await?;
 * session
 *     .start_transaction()
 *     .read_concern(ReadConcern::majority())
 *     .write_concern(WriteConcern::majority())
 *     .await?;
 * // A "TransientTransactionError" label indicates that the entire transaction can be retried
 * // with a reasonable expectation that it will succeed.
 * while let Err(error) = execute_transaction(&coll, &mut session).await {
 *     if !error.contains_label(TRANSIENT_TRANSACTION_ERROR) {
 *         break;
 *     }
 * }
 * # Ok(())
 * # }
 *
 * async fn execute_transaction(coll: &Collection<Document>, session: &mut ClientSession) -> Result<()> {
 *     coll.insert_one(doc! { "x": 1 }).session(&mut *session).await?;
 *     coll.delete_one(doc! { "y": 2 }).session(&mut *session).await?;
 *     // An "UnknownTransactionCommitResult" label indicates that it is unknown whether the
 *     // commit has satisfied the write concern associated with the transaction. If an error
 *     // with this label is returned, it is safe to retry the commit until the write concern is
 *     // satisfied or an error without the label is returned.
 *     loop {
 *         let result = session.commit_transaction().await;
 *         if let Err(ref error) = result {
 *             if error.contains_label(UNKNOWN_TRANSACTION_COMMIT_RESULT) {
 *                 continue;
 *             }
 *         }
 *         result?
 *     }
 * }
 * ```
 */
typedef struct ClientSession ClientSession;

/**
 * A handle used to request batches of results from the server.
 */
typedef struct Cursor Cursor;

/**
 * Opaque pointer type for MongoClient.
 *
 * This wraps the Rust Client along with a reference to the shared global Tokio runtime.
 */
typedef struct MongoClient MongoClient;

/**
 * Raw BSON document.
 */
typedef struct Bson {
  /**
   * Pointer to the raw BSON data
   */
  const uint8_t *data;
  /**
   * Length of the BSON data in bytes
   */
  size_t len;
} Bson;

/**
 * Owned BSON document - frees memory on drop.
 */
typedef struct Bson OwnedBson;

/**
 * Server error (command or write errors)
 */
typedef struct ServerError {
  int32_t code;
  const char *code_name;
  const char *message;
  const char *const *labels;
  size_t labels_len;
  OwnedBson server_response;
} ServerError;

/**
 * Individual write error
 */
typedef struct WriteError {
  uint32_t index;
  int32_t code;
  const char *code_name;
  const char *message;
  OwnedBson details;
} WriteError;

/**
 * Write concern error
 */
typedef struct WriteConcernError {
  int32_t code;
  const char *code_name;
  const char *message;
  OwnedBson details;
  const char *const *labels;
  size_t labels_len;
} WriteConcernError;

/**
 * Error from insert_many with partial success info
 */
typedef struct InsertManyError {
  const struct WriteError *write_errors;
  size_t write_errors_len;
  const struct WriteConcernError *write_concern_error;
  OwnedBson inserted_ids;
} InsertManyError;

/**
 * Error from client.bulk_write or collection bulk operations
 */
typedef struct BulkWriteError {
  const struct WriteError *write_errors;
  size_t write_errors_len;
  const struct WriteConcernError *write_concern_error;
  const void *partial_result;
} BulkWriteError;

/**
 * IO error
 */
typedef struct IoError {
  const char *message;
} IoError;

/**
 * Server selection error
 */
typedef struct ServerSelectionError {
  const char *message;
  int64_t timeout_ms;
} ServerSelectionError;

/**
 * Timeout error
 */
typedef struct TimeoutError {
  const char *message;
  int64_t timeout_ms;
} TimeoutError;

/**
 * Authentication error
 */
typedef struct AuthError {
  const char *message;
} AuthError;

/**
 * Invalid argument error
 */
typedef struct InvalidArgumentError {
  const char *message;
} InvalidArgumentError;

/**
 * Transaction error
 */
typedef struct TransactionError {
  const char *message;
  const char *const *labels;
  size_t labels_len;
} TransactionError;

/**
 * Incompatible server error
 */
typedef struct IncompatibleServerError {
  const char *message;
} IncompatibleServerError;

/**
 * Invalid response error
 */
typedef struct InvalidResponseError {
  const char *message;
} InvalidResponseError;

/**
 * Change stream error
 */
typedef struct ChangeStreamError {
  const char *message;
  bool resumable;
} ChangeStreamError;

/**
 * Shutdown error
 */
typedef struct ShutdownError {

} ShutdownError;

/**
 * Error union - contains pointer to specific error type
 */
typedef union ErrorUnion {
  const struct ServerError *server;
  const struct InsertManyError *insert_many;
  const struct BulkWriteError *bulk_write;
  const struct IoError *io;
  const struct ServerSelectionError *server_selection;
  const struct TimeoutError *timeout;
  const struct AuthError *auth;
  const struct InvalidArgumentError *invalid_argument;
  const struct TransactionError *transaction;
  const struct IncompatibleServerError *incompatible_server;
  const struct InvalidResponseError *invalid_response;
  const struct ChangeStreamError *change_stream;
  const struct ShutdownError *shutdown;
} ErrorUnion;

/**
 * Tagged union for FFI errors
 */
typedef struct Error {
  uint8_t error_type;
  union ErrorUnion error;
} Error;

/**
 * Options for configuring read preference behavior.
 */
typedef struct ReadPreference {
  /**
   * ReadPreferenceKind constant: 0=primary, 1=primaryPreferred, 2=secondary,
   * 3=secondaryPreferred, 4=nearest
   */
  uint8_t kind;
  /**
   * Tag sets as BSON array wrapped in doc, nullable. Example: [{"dc": "east"}, {"dc": "west"}]
   */
  const struct Bson *tags;
  /**
   * Max staleness in seconds. -1 = not set
   */
  int64_t max_staleness_seconds;
  /**
   * Hedge options as BSON document, nullable. Example: {"enabled": true}
   */
  const struct Bson *hedge;
} ReadPreference;

/**
 * Options for creating a write concern.
 */
typedef struct WriteConcern {
  /**
   * W value. -1 = not set, 0 = unacknowledged, 1+ = w value
   * Use w_tag for string values like "majority"
   */
  int32_t w;
  /**
   * W tag (for w:"majority" etc), null-terminated, nullable
   * If set, w field is ignored
   */
  const char *w_tag;
  /**
   * Journal. -1 = not set, 0 = false, 1 = true
   */
  int8_t journal;
  /**
   * Write timeout in milliseconds. -1 = not set
   */
  int64_t w_timeout_ms;
} WriteConcern;

/**
 * Options for creating a read concern.
 */
typedef struct ReadConcern {
  /**
   * Level: null-terminated string (e.g., "local", "majority", "snapshot", "linearizable")
   */
  const char *level;
} ReadConcern;

/**
 * Context and options used in every operation.
 */
typedef struct OperationContext {
  /**
   * Session handle (null = no session)
   */
  struct ClientSession *session;
  /**
   * Read preference handle (null = use default/inherit from session)
   */
  const struct ReadPreference *read_preference;
  /**
   * Write concern handle (null = use default/inherit from session)
   */
  const struct WriteConcern *write_concern;
  /**
   * Read concern handle (null = use default/inherit from session)
   */
  const struct ReadConcern *read_concern;
  /**
   * Timeout in milliseconds (CSOT). -1 = not set (use client default)
   */
  int64_t timeout_ms;
} OperationContext;

/**
 * An array of pointers to BSON documents.
 */
typedef struct BsonArray {
  /**
   * Pointer array
   */
  const uint8_t *const *data;
  /**
   * Size of pointer array
   */
  size_t len;
} BsonArray;

/**
 * Any BSON value with explicit type byte.
 */
typedef struct BsonValue {
  /**
   * Pointer to the raw BSON value data
   */
  const uint8_t *data;
  /**
   * Length of the BSON value data in bytes
   */
  size_t len;
  /**
   * BSON type: 0x01=double, 0x02=string, 0x07=objectid, etc.
   */
  uint8_t bson_type;
} BsonValue;

/**
 * FFI-compatible aggregate options.
 *
 * Use -1 for "not set" on integer options, null for pointer options.
 * For tri-state booleans (i8): -1 = not set, 0 = false, 1 = true.
 */
typedef struct AggregateOptions {
  /**
   * Allow disk use for sorting large result sets. Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t allow_disk_use;
  /**
   * Number of documents per batch. -1 = not set.
   */
  int32_t batch_size;
  /**
   * Opt out of document-level validation. Tri-state.
   */
  int8_t bypass_document_validation;
  /**
   * Collation options. Nullable BSON document.
   */
  const struct Bson *collation;
  /**
   * Comment as a BSON value. Nullable.
   */
  const struct BsonValue *comment;
  /**
   * Index name hint. Nullable, takes precedence over hint_keys if set.
   */
  const char *hint_name;
  /**
   * Index keys hint as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Maximum query execution time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Variables for use in aggregation expressions. Nullable BSON document.
   */
  const struct Bson *let_vars;
} AggregateOptions;

/**
 * Common result for all cursor-returning operations
 */
typedef struct CursorResult {
  /**
   * null if exhausted with single batch
   */
  struct Cursor *cursor;
  /**
   * true if no more batches (cursor already closed)
   */
  bool exhausted;
  /**
   * raw BSON array of documents from initial response
   */
  struct BsonArray first_batch;
} CursorResult;

/**
 * Callback for asynchronous aggregate results.
 */
typedef void (*AggregateCallback)(void *userdata,
                                  const struct CursorResult *result,
                                  const struct Error *error);

/**
 * Callback invoked when client destruction is complete.
 *
 * After this callback fires, no more event callbacks (command, SDAM, CMAP) will be invoked
 * for this client. The caller may safely free event handler function pointers.
 */
typedef void (*DestroyCallback)(void *userdata);

/**
 * Connection settings for creating a MongoDB client.
 *
 * All string fields are null-terminated C strings. Nullable fields can be null pointers.
 * Integer fields use -1 to indicate "not set" (use default).
 */
typedef struct ConnectionSettings {
  /**
   * Hosts as comma-separated "host:port" pairs (null-terminated)
   */
  const char *hosts;
  /**
   * Application name (null-terminated, nullable)
   */
  const char *app_name;
  /**
   * Compressors as comma-separated list (null-terminated, nullable)
   */
  const char *compressors;
  /**
   * Direct connection flag
   */
  bool direct_connection;
  /**
   * Load balanced flag
   */
  bool load_balanced;
  /**
   * Max pool size (-1 = not set)
   */
  int32_t max_pool_size;
  /**
   * Min pool size (-1 = not set)
   */
  int32_t min_pool_size;
  /**
   * Max idle time in milliseconds (-1 = not set)
   */
  int64_t max_idle_time_ms;
  /**
   * Connect timeout in milliseconds (-1 = not set)
   */
  int64_t connect_timeout_ms;
  /**
   * Socket timeout in milliseconds (-1 = not set)
   */
  int64_t socket_timeout_ms;
  /**
   * Server selection timeout in milliseconds (-1 = not set)
   */
  int64_t server_selection_timeout_ms;
  /**
   * Local threshold in milliseconds (-1 = not set)
   */
  int64_t local_threshold_ms;
  /**
   * Heartbeat frequency in milliseconds (-1 = not set)
   */
  int64_t heartbeat_frequency_ms;
  /**
   * Replica set name (null-terminated, nullable)
   */
  const char *replica_set;
  /**
   * Read preference mode (0=primary, 1=primaryPreferred, etc.)
   */
  uint8_t read_preference_mode;
  /**
   * SRV service name (null-terminated, nullable)
   */
  const char *srv_service_name;
  /**
   * SRV max hosts (-1 = not set)
   */
  int32_t srv_max_hosts;
} ConnectionSettings;

/**
 * Authentication settings for MongoDB client.
 *
 * All fields are nullable (can be null pointers).
 */
typedef struct AuthSettings {
  /**
   * Auth mechanism (null-terminated, nullable: "SCRAM-SHA-1", "SCRAM-SHA-256", etc.)
   */
  const char *mechanism;
  /**
   * Username (null-terminated, nullable)
   */
  const char *username;
  /**
   * Password (null-terminated, nullable)
   */
  const char *password;
  /**
   * Auth source database (null-terminated, nullable)
   */
  const char *source;
} AuthSettings;

/**
 * TLS settings for MongoDB client.
 */
typedef struct TlsSettings {
  /**
   * Enable TLS
   */
  bool enabled;
  /**
   * Allow invalid certificates
   */
  bool allow_invalid_certificates;
  /**
   * Allow invalid hostnames
   */
  bool allow_invalid_hostnames;
  /**
   * CA file path (null-terminated, nullable)
   */
  const char *ca_file;
  /**
   * Certificate file path (null-terminated, nullable)
   */
  const char *cert_file;
  /**
   * Certificate key file path (null-terminated, nullable)
   */
  const char *cert_key_file;
} TlsSettings;

/**
 * C-visible representation of a CommandStartedEvent.
 *
 * All pointer fields (`command_name`, `db`, `connection_address`, `command`) are valid
 * only for the duration of the callback invocation. Copy any data you need before returning.
 */
typedef struct FfiCommandStartedEvent {
  /**
   * The name of the command, e.g. "find" or "insert". Valid during callback.
   */
  const char *command_name;
  /**
   * Driver-generated request identifier. Matches the corresponding succeeded/failed event.
   */
  int32_t request_id;
  /**
   * Driver-generated connection identifier.
   */
  uint32_t connection_id;
  /**
   * Server-generated connection identifier. -1 if not provided by the server.
   */
  int64_t connection_server_id;
  /**
   * Server address as "host:port" or "/unix/socket/path". Valid during callback.
   */
  const char *connection_address;
  /**
   * ObjectId bytes for the service_id, if the deployment is a load balancer.
   */
  uint8_t service_id[12];
  /**
   * True if service_id is populated; false if the deployment is not a load balancer.
   */
  bool has_service_id;
  /**
   * Database name. Valid during callback.
   */
  const char *db;
  /**
   * The command document as raw BSON. Valid during callback.
   */
  const struct Bson *command;
} FfiCommandStartedEvent;

/**
 * C-visible representation of a CommandSucceededEvent.
 *
 * All pointer fields are valid only for the duration of the callback invocation.
 */
typedef struct FfiCommandSucceededEvent {
  /**
   * The name of the command.
   */
  const char *command_name;
  /**
   * Driver-generated request identifier.
   */
  int32_t request_id;
  /**
   * Driver-generated connection identifier.
   */
  uint32_t connection_id;
  /**
   * Server-generated connection identifier. -1 if not set.
   */
  int64_t connection_server_id;
  /**
   * Server address. Valid during callback.
   */
  const char *connection_address;
  /**
   * ObjectId bytes for the service_id.
   */
  uint8_t service_id[12];
  /**
   * True if service_id is populated.
   */
  bool has_service_id;
  /**
   * Total round-trip duration of the command in nanoseconds.
   */
  uint64_t duration_nanos;
  /**
   * The server's reply document. Valid during callback.
   */
  const struct Bson *reply;
} FfiCommandSucceededEvent;

/**
 * C-visible representation of a CommandFailedEvent.
 *
 * All pointer fields are valid only for the duration of the callback invocation.
 */
typedef struct FfiCommandFailedEvent {
  /**
   * The name of the command.
   */
  const char *command_name;
  /**
   * Driver-generated request identifier.
   */
  int32_t request_id;
  /**
   * Driver-generated connection identifier.
   */
  uint32_t connection_id;
  /**
   * Server-generated connection identifier. -1 if not set.
   */
  int64_t connection_server_id;
  /**
   * Server address. Valid during callback.
   */
  const char *connection_address;
  /**
   * ObjectId bytes for the service_id.
   */
  uint8_t service_id[12];
  /**
   * True if service_id is populated.
   */
  bool has_service_id;
  /**
   * Total round-trip duration in nanoseconds.
   */
  uint64_t duration_nanos;
  /**
   * The error that caused the command to fail. Valid during callback; do not free.
   */
  const struct Error *failure;
} FfiCommandFailedEvent;

/**
 * C-compatible command event handler.
 *
 * Pass to `mongo_client_new` to receive command monitoring events. The struct may be
 * stack-allocated; `mongo_client_new` copies the function pointers and userdata before
 * returning.
 *
 * Any callback may be null — that event type is silently ignored.
 *
 * # Thread Safety
 *
 * Callbacks may be invoked concurrently from multiple threads (one per in-flight command).
 * The `userdata` object must be thread-safe. All function pointers must remain valid for
 * the lifetime of the `MongoClient`.
 */
typedef struct MongoCommandEventHandler {
  /**
   * Called when a command is sent to the server. May be null.
   */
  void (*started)(void*, const struct FfiCommandStartedEvent*);
  /**
   * Called when a command completes successfully. May be null.
   */
  void (*succeeded)(void*, const struct FfiCommandSucceededEvent*);
  /**
   * Called when a command fails. May be null.
   */
  void (*failed)(void*, const struct FfiCommandFailedEvent*);
  /**
   * Passed unchanged to every callback. May be null.
   */
  void *userdata;
} MongoCommandEventHandler;

/**
 * Opaque handle to a completed operation's callback and result.
 *
 * Created by the driver when an operation completes. The caller should
 * pass this to their event loop and call `mongo_pending_callback_invoke`
 * when ready to process it.
 */
typedef struct PendingCallback {
  void (*invoke_fn)(struct PendingCallback*);
} PendingCallback;

/**
 * Function pointer type for the dispatcher.
 *
 * When set, the driver calls this instead of invoking callbacks directly.
 * The dispatcher should post the `PendingCallback` to its event loop and
 * call `mongo_pending_callback_invoke` when ready.
 *
 * - `pending`: Handle to the completed operation (pass to invoke)
 * - `context`: User-provided context from `mongo_client_set_dispatcher`
 */
typedef void (*DispatchFn)(struct PendingCallback *pending, void *context);

/**
 * Options for `count_documents`.
 *
 * All pointer fields are nullable (null = not set).
 */
typedef struct CountOptions {
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Maximum number of documents to count. -1 = not set.
   */
  int64_t limit;
  /**
   * Number of documents to skip. -1 = not set.
   */
  int64_t skip;
  /**
   * Maximum time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} CountOptions;

/**
 * Callback for count results.
 * On error: `count` is 0 and `error` is non-null.
 * On success: `count` is the document count and `error` is null.
 */
typedef void (*CountCallback)(void *userdata, uint64_t count, const struct Error *error);

/**
 * Asynchronous result callback for `mongo_cursor_get_more`.
 */
typedef void (*GetMoreResultCallback)(void *userdata,
                                      bool exhausted,
                                      struct BsonArray data,
                                      const struct Error *error);

/**
 * Options for delete operations.
 *
 * All pointer fields are nullable (null = not set).
 * `write_concern` comes from `OperationContext`, not this struct.
 */
typedef struct DeleteOptions {
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} DeleteOptions;

/**
 * Result of a delete_one or delete_many operation.
 */
typedef struct DeleteResult {
  uint64_t deleted_count;
} DeleteResult;

/**
 * Callback for delete operation results.
 */
typedef void (*DeleteCallback)(void *userdata,
                               const struct DeleteResult *result,
                               const struct Error *error);

/**
 * Options for `mongo_distinct`.
 *
 * All pointer fields are nullable (null = not set).
 */
typedef struct DistinctOptions {
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Maximum time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} DistinctOptions;

/**
 * Owned BSON value - frees memory on drop.
 */
typedef struct BsonValue OwnedBsonValue;

/**
 * Result for `mongo_distinct`.
 *
 * On success, `values` points to an array of `len` BSON values.
 * The memory is owned by the driver and valid only for the duration of the callback.
 */
typedef struct DistinctResult {
  /**
   * Pointer to an array of distinct values.
   */
  const OwnedBsonValue *values;
  /**
   * Number of values in the array.
   */
  size_t len;
} DistinctResult;

/**
 * Callback for distinct results.
 * On error: `result` is null and `error` is non-null.
 * On success: `result` is non-null and `error` is null.
 */
typedef void (*DistinctCallback)(void *userdata,
                                 const struct DistinctResult *result,
                                 const struct Error *error);

/**
 * Callback type for drop operations.
 *
 * - `userdata`: The userdata pointer passed to the drop function
 * - `error`: Error details (null on success)
 */
typedef void (*DropCallback)(void *userdata, const struct Error *error);

/**
 * Options for `estimated_document_count`.
 *
 * All pointer fields are nullable (null = not set).
 */
typedef struct EstimatedDocumentCountOptions {
  /**
   * Maximum time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} EstimatedDocumentCountOptions;

/**
 * FFI-compatible find options.
 *
 * Use -1 for "not set" on integer options, null for pointer options.
 * For tri-state booleans (i8): -1 = not set, 0 = false, 1 = true.
 */
typedef struct FindOptions {
  /**
   * Allow disk use for sorting large result sets. Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t allow_disk_use;
  /**
   * Allow partial results from mongos if some shards are down. Tri-state.
   */
  int8_t allow_partial_results;
  /**
   * Number of documents per batch. -1 = not set.
   */
  int32_t batch_size;
  /**
   * Comment to attach to the query. Nullable BSON value wrapped in doc with empty key.
   */
  const struct Bson *comment;
  /**
   * Cursor type: -1 = not set, 0 = NonTailable, 1 = Tailable, 2 = TailableAwait.
   */
  int8_t cursor_type;
  /**
   * Index name hint. Nullable, takes precedence over hint_keys if set.
   */
  const char *hint_name;
  /**
   * Index keys hint as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Maximum number of documents to return. 0 = not set.
   */
  int64_t limit;
  /**
   * Exclusive upper bound for a specific index. Nullable BSON document.
   */
  const struct Bson *max;
  /**
   * Max time for tailable cursor to wait for new documents. -1 = not set.
   */
  int64_t max_await_time_ms;
  /**
   * Maximum query execution time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Inclusive lower bound for a specific index. Nullable BSON document.
   */
  const struct Bson *min;
  /**
   * Prevent cursor timeout after inactivity. Tri-state.
   */
  int8_t no_cursor_timeout;
  /**
   * Projection document. Nullable BSON document.
   */
  const struct Bson *projection;
  /**
   * Return only index keys, not full documents. Tri-state.
   */
  int8_t return_key;
  /**
   * Include record identifier in results. Tri-state.
   */
  int8_t show_record_id;
  /**
   * Number of documents to skip. -1 = not set.
   */
  int64_t skip;
  /**
   * Sort specification. Nullable BSON document.
   */
  const struct Bson *sort;
  /**
   * Collation options. Nullable BSON document (deserialized as Collation).
   */
  const struct Bson *collation;
  /**
   * Variables for use in aggregation expressions. Nullable BSON document.
   */
  const struct Bson *let_vars;
} FindOptions;

/**
 * Callback for asynchronous `mongo_find` results.
 */
typedef void (*FindCallback)(void *userdata,
                             const struct CursorResult *result,
                             const struct Error *error);

/**
 * Options for find_one_and_delete.
 */
typedef struct FindOneAndDeleteOptions {
  /**
   * Max query execution time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Projection as a serialized BSON document. Nullable.
   */
  const struct Bson *projection;
  /**
   * Sort order as a serialized BSON document. Nullable.
   */
  const struct Bson *sort;
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} FindOneAndDeleteOptions;

/**
 * Callback for find-and-modify results.
 * `result` is null when no document matched (success with no match) or on error.
 * Check `error` to distinguish the two cases.
 */
typedef void (*FindOneCallback)(void *userdata, const OwnedBson *result, const struct Error *error);

/**
 * Options for find_one_and_replace.
 */
typedef struct FindOneAndReplaceOptions {
  /**
   * Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t bypass_document_validation;
  /**
   * Max query execution time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Projection as a serialized BSON document. Nullable.
   */
  const struct Bson *projection;
  /**
   * Which document to return: -1 = not set, 0 = Before, 1 = After.
   */
  int8_t return_document;
  /**
   * Sort order as a serialized BSON document. Nullable.
   */
  const struct Bson *sort;
  /**
   * Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t upsert;
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} FindOneAndReplaceOptions;

/**
 * Options for find_one_and_update.
 */
typedef struct FindOneAndUpdateOptions {
  /**
   * Array filter documents for array update operators. Empty = not set.
   */
  struct BsonArray array_filters;
  /**
   * Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t bypass_document_validation;
  /**
   * Max query execution time in milliseconds. -1 = not set.
   */
  int64_t max_time_ms;
  /**
   * Projection as a serialized BSON document. Nullable.
   */
  const struct Bson *projection;
  /**
   * Which document to return: -1 = not set, 0 = Before, 1 = After.
   */
  int8_t return_document;
  /**
   * Sort order as a serialized BSON document. Nullable.
   */
  const struct Bson *sort;
  /**
   * Tri-state: -1 = not set, 0 = false, 1 = true.
   */
  int8_t upsert;
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
} FindOneAndUpdateOptions;

/**
 * A single inserted ID as part of a batch.
 */
typedef struct InsertedId {
  size_t index;
  OwnedBsonValue id;
} InsertedId;

/**
 * Result of an insert_many operation.
 */
typedef struct InsertManyResult {
  /**
   * The ids of the inserted documents.
   */
  const struct InsertedId *inserted_ids;
  /**
   * The length of the inserted_ids array.
   */
  size_t inserted_ids_len;
} InsertManyResult;

/**
 * Callback for `mongo_insert_many` results.
 */
typedef void (*InsertManyCallback)(void *userdata,
                                   const struct InsertManyResult *result,
                                   const struct Error *error);

/**
 * Result of an insert_one operation.
 */
typedef struct InsertOneResult {
  /**
   * The `_id` of the inserted document. Any BSON type (ObjectId, String, Int, etc.)
   */
  OwnedBsonValue inserted_id;
} InsertOneResult;

/**
 * Callback type for insert_one results.
 *
 * - `userdata`: The userdata pointer passed to `mongo_insert_one`
 * - `result`: The insert result (null on error)
 * - `error`: Error details (null on success)
 *
 * Result and error pointers are valid only during callback invocation.
 */
typedef void (*InsertOneCallback)(void *userdata,
                                  const struct InsertOneResult *result,
                                  const struct Error *error);

/**
 * Options for replace_one operations.
 */
typedef struct ReplaceOneOptions {
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
  /**
   * If true, insert a document if no matching document is found. -1 = not set.
   */
  int8_t upsert;
  /**
   * Opt out of document-level validation. -1 = not set.
   */
  int8_t bypass_document_validation;
  /**
   * Sort order to select which document to replace when multiple match. Nullable. MongoDB 8.0+.
   */
  const struct Bson *sort;
} ReplaceOneOptions;

/**
 * Result of an update_one, update_many, or replace_one operation.
 */
typedef struct UpdateResult {
  /**
   * Number of documents that matched the filter.
   */
  uint64_t matched_count;
  /**
   * Number of documents that were modified.
   */
  uint64_t modified_count;
  /**
   * The `_id` of the upserted document, or null/zero-type if no upsert occurred.
   */
  OwnedBsonValue upserted_id;
} UpdateResult;

/**
 * Callback for update/replace operation results.
 */
typedef void (*UpdateCallback)(void *userdata,
                               const struct UpdateResult *result,
                               const struct Error *error);

/**
 * Callback type for run_command results.
 *
 * - `userdata`: The userdata pointer passed to `mongo_run_command`
 * - `result`: The command result as a BSON document (null on error)
 * - `error`: Error details (null on success)
 *
 * Result and error pointers are valid only during callback invocation.
 * Copy any data you need before returning from the callback.
 */
typedef void (*RunCommandCallback)(void *userdata,
                                   const OwnedBson *result,
                                   const struct Error *error);

/**
 * Callback type for transaction operations (start, commit, abort).
 */
typedef void (*TransactionCallback)(void *userdata, const struct Error *error);

/**
 * Transaction options for FFI.
 */
typedef struct TransactionOptions {
  /**
   * Read concern level (null-terminated string, nullable)
   */
  const char *read_concern_level;
  /**
   * Write concern w value. -1 = not set, 0+ = w value
   */
  int32_t write_concern_w;
  /**
   * Write concern w tag (for w:"majority", null-terminated, nullable)
   */
  const char *write_concern_w_tag;
  /**
   * Write concern journal. -1 = not set, 0 = false, 1 = true
   */
  int8_t write_concern_j;
  /**
   * Write concern wtimeout in milliseconds. -1 = not set
   */
  int64_t write_concern_w_timeout_ms;
  /**
   * Read preference mode. 0=primary, 1=primaryPreferred, 2=secondary, etc. 255 = not set
   */
  uint8_t read_preference_mode;
  /**
   * Max commit time in milliseconds. -1 = not set
   */
  int64_t max_commit_time_ms;
} TransactionOptions;

/**
 * Session options for FFI.
 */
typedef struct SessionOptions {
  /**
   * Causal consistency. -1 = not set (use default), 0 = false, 1 = true
   */
  int8_t causal_consistency;
  /**
   * Snapshot reads. -1 = not set, 0 = false, 1 = true
   */
  int8_t snapshot;
  /**
   * Default transaction options (applied when starting transactions)
   */
  const struct TransactionOptions *default_transaction_options;
} SessionOptions;

/**
 * Options for update operations.
 *
 * All pointer fields are nullable (null = not set).
 */
typedef struct UpdateOneOptions {
  /**
   * Collation as a serialized BSON document. Nullable.
   */
  const struct Bson *collation;
  /**
   * Index hint by name. Nullable. Takes precedence over `hint_keys`.
   */
  const char *hint_name;
  /**
   * Index hint by key pattern as BSON document. Nullable.
   */
  const struct Bson *hint_keys;
  /**
   * Variables for MQL expressions (`$let`). Nullable BSON document.
   */
  const struct Bson *let_vars;
  /**
   * Comment BSON value. Nullable.
   */
  const struct BsonValue *comment;
  /**
   * Array filters as BSON array. Nullable.
   */
  const struct Bson *array_filters;
  /**
   * If true, insert a document if no matching document is found. -1 = not set.
   */
  int8_t upsert;
  /**
   * Opt out of document-level validation. -1 = not set.
   */
  int8_t bypass_document_validation;
  /**
   * Sort order to select which document to update when multiple match. Nullable. MongoDB 8.0+.
   */
  const struct Bson *sort;
} UpdateOneOptions;

/**
 * Free an Error and all its nested data.
 *
 * # Safety
 *
 * `error_ptr` must be a valid pointer created in Rust.
 * After calling this function, the pointer becomes invalid.
 */
void error_free(struct Error *error_ptr);

/**
 * Run an aggregation pipeline on a collection.
 */
void mongo_aggregate_collection(struct MongoClient *client,
                                const struct OperationContext *ctx,
                                const char *db_name,
                                const char *coll_name,
                                struct BsonArray pipeline,
                                const struct AggregateOptions *opts,
                                AggregateCallback callback,
                                void *userdata);

/**
 * Run an aggregation pipeline on a database.
 */
void mongo_aggregate_database(struct MongoClient *client,
                              const struct OperationContext *ctx,
                              const char *db_name,
                              struct BsonArray pipeline,
                              const struct AggregateOptions *opts,
                              AggregateCallback callback,
                              void *userdata);

/**
 * Destroy a MongoClient asynchronously.
 *
 * This function returns immediately. The client is logically dead after this call — no new
 * operations may be issued. Background cleanup runs asynchronously on the shared Tokio
 * runtime:
 *
 *   1. `endSessions` is sent for all pooled server sessions
 *   2. SDAM topology monitors are shut down
 *   3. `callback` is invoked to signal that all cleanup is complete
 *
 * After the callback fires, no more event callbacks (command, SDAM, CMAP) will be delivered
 * for this client. It is then safe for the caller to free event handler function pointers.
 *
 * # Safety
 *
 * - `client` must be a valid pointer returned from `mongo_client_new`
 * - `client` must not be used after this call
 * - This function must only be called once per client
 * - `callback` must be a valid function pointer that remains valid until invoked
 */
void mongo_client_destroy(struct MongoClient *client, DestroyCallback callback, void *userdata);

/**
 * Create a new MongoClient. Returns pointer on success, null on error.
 *
 * # Safety
 *
 * - `connection_settings` must be a valid pointer to a ConnectionSettings struct
 * - `auth_settings` can be null or a valid pointer to an AuthSettings struct
 * - `tls_settings` can be null or a valid pointer to a TlsSettings struct
 * - `command_event_handler` can be null (no monitoring) or a valid pointer to a MongoCommandEventHandler
 * - `error_out` can be null or a valid pointer to store error information
 * - All C string pointers in the settings structs must be valid null-terminated strings
 *
 * If the function returns null and `error_out` is not null, `*error_out` will be set to
 * a pointer to an Error that must be freed with `error_free()`.
 */
struct MongoClient *mongo_client_new(const struct ConnectionSettings *connection_settings,
                                     const struct AuthSettings *auth_settings,
                                     const struct TlsSettings *tls_settings,
                                     const struct MongoCommandEventHandler *command_event_handler,
                                     struct Error **error_out);

/**
 * Set a dispatcher for callback invocation.
 *
 * When set, operation callbacks will be dispatched through this function
 * instead of being invoked directly on Tokio threads.
 *
 * Pass null to clear the dispatcher and revert to direct invocation.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `dispatch_fn` can be null (to clear) or a valid function pointer
 * - `context` is passed to the dispatcher and can be any value
 */
void mongo_client_set_dispatcher(struct MongoClient *client, DispatchFn dispatch_fn, void *context);

/**
 * Count documents matching `filter` in the specified collection.
 *
 * If `filter` is null, all documents are counted (equivalent to `{}`).
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `filter` may be null (counts all documents) or a valid BSON document pointer
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no session/read concern)
 */
void mongo_count_documents(struct MongoClient *client,
                           const struct OperationContext *ctx,
                           const char *db_name,
                           const char *coll_name,
                           const struct Bson *filter,
                           const struct CountOptions *opts,
                           CountCallback callback,
                           void *userdata);

/**
 * Free a cursor and close it on the server in the background.
 */
void mongo_cursor_close(struct Cursor *cursor);

/**
 * Get more results from a cursor (async).
 */
void mongo_cursor_get_more(struct MongoClient *client,
                           struct Cursor *cursor,
                           struct ClientSession *session,
                           void *userdata,
                           GetMoreResultCallback callback);

/**
 * Delete all documents matching `filter`.
 *
 * # Safety
 *
 * Same safety requirements as `mongo_delete_one`.
 */
void mongo_delete_many(struct MongoClient *client,
                       const struct OperationContext *ctx,
                       const char *db_name,
                       const char *coll_name,
                       const struct Bson *filter,
                       const struct DeleteOptions *opts,
                       DeleteCallback callback,
                       void *userdata);

/**
 * Delete up to one document matching `filter`.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `filter` must be a valid BSON document pointer
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no session/write concern)
 */
void mongo_delete_one(struct MongoClient *client,
                      const struct OperationContext *ctx,
                      const char *db_name,
                      const char *coll_name,
                      const struct Bson *filter,
                      const struct DeleteOptions *opts,
                      DeleteCallback callback,
                      void *userdata);

/**
 * Find the distinct values for a specified field across a collection.
 *
 * If `filter` is null, all documents are considered (equivalent to `{}`).
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name`, `field_name` must be valid null-terminated C strings
 * - `filter` may be null (considers all documents) or a valid BSON document pointer
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no session/read concern)
 */
void mongo_distinct(struct MongoClient *client,
                    const struct OperationContext *ctx,
                    const char *db_name,
                    const char *coll_name,
                    const char *field_name,
                    const struct Bson *filter,
                    const struct DistinctOptions *opts,
                    DistinctCallback callback,
                    void *userdata);

/**
 * Drop a collection asynchronously.
 *
 * # Safety
 *
 * - `client` must be a valid pointer returned from `mongo_client_new`
 * - `db_name` must be a valid null-terminated C string
 * - `coll_name` must be a valid null-terminated C string
 * - `callback` must be a valid function pointer
 * - `userdata` can be any value and will be passed to the callback
 */
void mongo_drop_collection(struct MongoClient *client,
                           struct OperationContext *context,
                           const char *db_name,
                           const char *coll_name,
                           DropCallback callback,
                           void *userdata);

/**
 * Drop a database asynchronously.
 *
 * # Safety
 *
 * - `client` must be a valid pointer returned from `mongo_client_new`
 * - `db_name` must be a valid null-terminated C string
 * - `callback` must be a valid function pointer
 * - `userdata` can be any value and will be passed to the callback
 */
void mongo_drop_database(struct MongoClient *client,
                         struct OperationContext *context,
                         const char *db_name,
                         DropCallback callback,
                         void *userdata);

/**
 * Return an estimated document count for the specified collection.
 *
 * Uses collection metadata rather than scanning documents — does not support sessions.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no read concern/read preference)
 */
void mongo_estimated_document_count(struct MongoClient *client,
                                    const struct OperationContext *ctx,
                                    const char *db_name,
                                    const char *coll_name,
                                    const struct EstimatedDocumentCountOptions *opts,
                                    CountCallback callback,
                                    void *userdata);

/**
 * Find documents matching a filter.
 */
void mongo_find(struct MongoClient *client,
                const struct OperationContext *ctx,
                const char *db_name,
                const char *coll_name,
                const struct Bson *filter,
                const struct FindOptions *opts,
                FindCallback callback,
                void *userdata);

/**
 * Atomically find a document matching `filter` and delete it.
 *
 * Callback receives null result when no document matched.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `filter` must be a valid BSON document pointer
 * - `opts` and `ctx` may be null
 */
void mongo_find_one_and_delete(struct MongoClient *client,
                               const struct OperationContext *ctx,
                               const char *db_name,
                               const char *coll_name,
                               const struct Bson *filter,
                               const struct FindOneAndDeleteOptions *opts,
                               FindOneCallback callback,
                               void *userdata);

/**
 * Atomically find a document matching `filter` and replace it with `replacement`.
 *
 * Callback receives null result when no document matched.
 *
 * # Safety
 *
 * Same safety requirements as `mongo_find_one_and_delete`.
 */
void mongo_find_one_and_replace(struct MongoClient *client,
                                const struct OperationContext *ctx,
                                const char *db_name,
                                const char *coll_name,
                                const struct Bson *filter,
                                const struct Bson *replacement,
                                const struct FindOneAndReplaceOptions *opts,
                                FindOneCallback callback,
                                void *userdata);

/**
 * Atomically find a document matching `filter` and update it.
 *
 * Exactly one of `update_doc` (non-null) or `update_pipeline` (non-empty) must be provided.
 * Callback receives null result when no document matched.
 *
 * # Safety
 *
 * Same safety requirements as `mongo_find_one_and_delete`.
 */
void mongo_find_one_and_update(struct MongoClient *client,
                               const struct OperationContext *ctx,
                               const char *db_name,
                               const char *coll_name,
                               const struct Bson *filter,
                               const struct Bson *update_doc,
                               struct BsonArray update_pipeline,
                               const struct FindOneAndUpdateOptions *opts,
                               FindOneCallback callback,
                               void *userdata);

/**
 * Insert multiple documents into a collection.
 */
void mongo_insert_many(struct MongoClient *client,
                       const struct OperationContext *ctx,
                       const char *db_name,
                       const char *coll_name,
                       struct BsonArray documents,
                       int8_t bypass_document_validation,
                       bool ordered,
                       const struct BsonValue *comment,
                       InsertManyCallback callback,
                       void *userdata);

/**
 * Insert a single document asynchronously.
 *
 * # Safety
 *
 * - `client` must be a valid pointer returned from `mongo_client_new`
 * - `db_name` must be a valid null-terminated C string
 * - `coll_name` must be a valid null-terminated C string
 * - `document` must be a valid pointer to a BSON document
 * - `ctx` can be null (no session/options) or a valid pointer to OperationContext
 * - `comment` can be null or a valid pointer to a BsonValue
 * - `callback` must be a valid function pointer
 * - `userdata` can be any value and will be passed to the callback
 */
void mongo_insert_one(struct MongoClient *client,
                      const struct OperationContext *ctx,
                      const char *db_name,
                      const char *coll_name,
                      const struct Bson *document,
                      int8_t bypass_document_validation,
                      const struct BsonValue *comment,
                      InsertOneCallback callback,
                      void *userdata);

void mongo_noop(void);

void mongo_noop_callback(void (*cb)(void*), void *userdata);

/**
 * Invoke a pending callback.
 *
 * This should be called from the target thread (e.g., Java executor thread)
 * after the dispatcher has posted the work.
 *
 * After this call, the `pending` pointer is invalid.
 *
 * # Safety
 *
 * - `pending` must be a valid pointer received from a dispatcher callback
 * - `pending` must only be invoked once
 */
void mongo_pending_callback_invoke(struct PendingCallback *pending);

/**
 * Replace up to one document matching `filter` with `replacement`.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `filter` must be a valid BSON document pointer
 * - `replacement` must be a valid BSON document pointer
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no session/write concern)
 */
void mongo_replace_one(struct MongoClient *client,
                       const struct OperationContext *ctx,
                       const char *db_name,
                       const char *coll_name,
                       const struct Bson *filter,
                       const struct Bson *replacement,
                       const struct ReplaceOneOptions *opts,
                       UpdateCallback callback,
                       void *userdata);

/**
 * Run a database command asynchronously.
 *
 * # Safety
 *
 * - `client` must be a valid pointer returned from `mongo_client_new`
 * - `db_name` must be a valid null-terminated C string
 * - `command` must be a valid pointer to a BSON document
 * - `command` must remain valid until the callback is invoked
 * - `session` can be null (no session) or a valid pointer to a Session
 * - `callback` must be a valid function pointer
 * - `userdata` can be any value and will be passed to the callback
 *
 * The `read_preference_mode` parameter:
 * - 0 = Primary
 * - 1 = PrimaryPreferred
 * - 2 = Secondary
 * - 3 = SecondaryPreferred
 * - 4 = Nearest
 * - 255 = Not set (use default)
 */
void mongo_run_command(struct MongoClient *client,
                       struct OperationContext *context,
                       const char *db_name,
                       const struct Bson *command,
                       RunCommandCallback callback,
                       void *userdata);

/**
 * Abort the current transaction.
 *
 * # Safety
 *
 * - `client` must be a valid pointer to a MongoClient.
 * - `session` must be a valid pointer to a Session with an active transaction.
 * - `callback` will be invoked when the operation completes.
 * - `userdata` is passed to the callback.
 */
void mongo_session_abort_transaction(struct MongoClient *client,
                                     struct ClientSession *session,
                                     TransactionCallback callback,
                                     void *userdata);

/**
 * Commit the current transaction.
 *
 * # Safety
 *
 * - `client` must be a valid pointer to a MongoClient.
 * - `session` must be a valid pointer to a Session with an active transaction.
 * - `callback` will be invoked when the operation completes.
 * - `userdata` is passed to the callback.
 */
void mongo_session_commit_transaction(struct MongoClient *client,
                                      struct ClientSession *session,
                                      TransactionCallback callback,
                                      void *userdata);

/**
 * End a session.
 *
 * The session handle becomes invalid after this call.
 *
 * # Safety
 *
 * - `session` must be a valid pointer to a Session, or null (no-op).
 */
void mongo_session_end(struct ClientSession *session);

/**
 * Start a new session.
 *
 * Returns a session handle on success, or null on error.
 *
 * # Safety
 *
 * - `client` must be a valid pointer to a MongoClient.
 * - `options` can be null (use defaults) or a valid pointer to SessionOptionsFFI.
 * - `error_out` can be null (errors ignored) or a valid pointer to an error pointer.
 */
struct ClientSession *mongo_session_start(struct MongoClient *client,
                                          const struct SessionOptions *options,
                                          struct Error **error_out);

/**
 * Start a transaction on the session.
 *
 * # Safety
 *
 * - `client` must be a valid pointer to a MongoClient.
 * - `session` must be a valid pointer to a Session.
 * - `options` can be null (use defaults) or a valid pointer to TransactionOptionsFFI.
 * - `callback` will be invoked when the operation completes.
 * - `userdata` is passed to the callback.
 */
void mongo_session_start_transaction(struct MongoClient *client,
                                     struct ClientSession *session,
                                     const struct TransactionOptions *options,
                                     TransactionCallback callback,
                                     void *userdata);

/**
 * Update all documents matching `filter`.
 *
 * Exactly one of `update` (BSON document) or `pipeline` (non-empty array) must be provided.
 *
 * # Safety
 *
 * Same safety requirements as `mongo_update_one`.
 */
void mongo_update_many(struct MongoClient *client,
                       const struct OperationContext *ctx,
                       const char *db_name,
                       const char *coll_name,
                       const struct Bson *filter,
                       const struct Bson *update,
                       struct BsonArray pipeline,
                       const struct UpdateOneOptions *opts,
                       UpdateCallback callback,
                       void *userdata);

/**
 * Update up to one document matching `filter`.
 *
 * Exactly one of `update` (BSON document) or `pipeline` (non-empty array) must be provided.
 *
 * # Safety
 *
 * - `client` must be a valid pointer from `mongo_client_new`
 * - `db_name`, `coll_name` must be valid null-terminated C strings
 * - `filter` must be a valid BSON document pointer
 * - Exactly one of `update` or `pipeline` must be non-null/non-empty
 * - `opts` may be null (use defaults)
 * - `ctx` may be null (no session/write concern)
 */
void mongo_update_one(struct MongoClient *client,
                      const struct OperationContext *ctx,
                      const char *db_name,
                      const char *coll_name,
                      const struct Bson *filter,
                      const struct Bson *update,
                      struct BsonArray pipeline,
                      const struct UpdateOneOptions *opts,
                      UpdateCallback callback,
                      void *userdata);
