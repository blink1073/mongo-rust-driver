//! Synchronous (blocking) FFI entry points for simple single-round-trip
//! operations (PYTHON-6301).
//!
//! The callback-based entry points force the calling Python thread to
//! allocate a bridge, park on a condition variable, and be unparked from
//! a runtime thread that must re-acquire the GIL to run the callback.
//! Profiling the sync suite (native-stack-profile) attributed ~74% of
//! native-arm samples to futex parking. These entry points block the
//! calling thread directly — cffi releases the GIL for the call, and the
//! future is driven inline on that thread — and return results through
//! caller-owned out-parameters: no bridge, no callback, no cross-thread
//! GIL handoff.
//!
//! Contract:
//! - Return 0 on success with the out-result written; the transferred
//!   buffers are owned by the caller and freed via
//!   `mongo_result_buffer_free` / `mongo_owned_bson_value_free`.
//! - Return -1 on error with `*out_error` set to a boxed [`Error`] the
//!   caller frees via `error_free`.

use std::os::raw::c_char;

use futures_util::stream::StreamExt;

use crate::{
    bson::RawDocumentBuf,
    error::{Error as RustError, Result},
    ffi::{
        cursor::FfiCursor,
        find::parse_find_options,
        utils::c_char_to_str,
    },
    options::{InsertOneOptions, RunCommandOptions},
};

use super::{
    client::MongoClient,
    error::Error,
    find::FindOptions,
    insert::InsertOneResult,
    types::{Bson, BsonValue, ContextExt, OperationContext, OwnedBson, OwnedBsonValue},
};

/// Free a result buffer transferred by a `_sync` entry point.
///
/// # Safety
///
/// `data` must be a pointer returned in an out-parameter by a `_sync`
/// entry point (or null), and `len` its accompanying length. After this
/// call the pointer is invalid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mongo_result_buffer_free(data: *const u8, len: usize) {
    if data.is_null() || len == 0 {
        return;
    }
    // Same reconstruction as OwnedBson's Drop: the bytes live in a boxed
    // slice allocated by `OwnedBson::from_doc`.
    drop(unsafe { Vec::from_raw_parts(data as *mut u8, len, len) });
}

/// Free an `OwnedBsonValue` written into a caller-allocated out-parameter
/// by `mongo_insert_one_sync`, releasing its serialized bytes.
///
/// # Safety
///
/// `value` must point to a struct written by `mongo_insert_one_sync` (or
/// be null). After this call the struct's bytes are freed; the struct
/// itself is caller-owned memory and remains valid but logically empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mongo_owned_bson_value_free(value: *mut OwnedBsonValue) {
    if value.is_null() {
        return;
    }
    // The struct lives in caller (cffi) memory, not a Rust box: read a
    // copy and drop it so OwnedBsonValue's Drop frees the bytes.
    let owned = unsafe { std::ptr::read(value) };
    drop(owned);
}

/// Run `fut` on the runtime and block the calling thread on a oneshot
/// receiver (PYTHON-6301).
///
/// `Runtime::block_on` would drive the future on this foreign (Python)
/// thread, paying a cross-thread park/unpark at EVERY await point (pool
/// checkout, socket write, socket read) through tokio's foreign-thread
/// parker — measured ~28% slower per op than the callback path on
/// loopback. Spawning instead runs the whole operation on a runtime
/// worker with a local I/O driver, and the calling thread parks exactly
/// once on the oneshot: no bridge, no callback, no GIL handoff.
///
/// Two env-gated experiment modes (PYTHON-6301, read once per process):
/// - `MONGODB_FFI_SYNC_BLOCK_ON=1`: drive the future on the calling
///   thread via the multi-thread runtime's handle (the workers' driver
///   watches the socket; the caller's park is woken directly). No
///   spawn, no oneshot.
/// - `MONGODB_FFI_SYNC_SPIN_US=<micros>`: busy-poll the oneshot for
///   that long before parking (a hybrid between the full spin that F7
///   measured at -14% and the plain park).
fn block_on_result<T, F>(runtime: &tokio::runtime::Runtime, fut: F) -> Result<T>
where
    F: std::future::Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    static BLOCK_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static SPIN_US: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let block_on = *BLOCK_ON.get_or_init(|| std::env::var("MONGODB_FFI_SYNC_BLOCK_ON").is_ok());
    if block_on {
        return runtime.handle().block_on(fut);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    runtime.spawn(async move {
        let _ = tx.send(fut.await);
    });
    let spin_us = *SPIN_US.get_or_init(|| {
        std::env::var("MONGODB_FFI_SYNC_SPIN_US")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    });
    if spin_us > 0 {
        let deadline = std::time::Instant::now() + std::time::Duration::from_micros(spin_us);
        let mut rx = rx;
        while std::time::Instant::now() < deadline {
            match rx.try_recv() {
                Ok(result) => return result,
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => std::hint::spin_loop(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                    panic!("runtime dropped before operation completed")
                }
            }
        }
        return rx
            .blocking_recv()
            .expect("runtime dropped before operation completed");
    }
    // The client holds the runtime's Arc, so the send always happens
    // before the runtime can be dropped.
    rx.blocking_recv()
        .expect("runtime dropped before operation completed")
}

fn boxed_error(out_error: *mut *mut Error, error: &RustError) {
    if !out_error.is_null() {
        unsafe {
            *out_error = Box::into_raw(Box::new(Error::from(error)));
        }
    }
}

/// Run a database command and block the calling thread until it completes.
///
/// Synchronous counterpart of `mongo_run_command`: no callback, the
/// calling thread (a Python thread with the GIL released by cffi) drives
/// the operation inline via the client's runtime.
///
/// # Safety
///
/// - `client` must be a valid pointer returned from `mongo_client_new`
/// - `db_name` must be a valid null-terminated C string
/// - `command` must be a valid pointer to a BSON document
/// - `context.session` can be null (no session) or a valid Session
/// - On success (0), `*out_data`/`*out_len` own a buffer the caller must
///   free with `mongo_result_buffer_free`
/// - On failure (-1), `*out_error` owns an Error the caller must free
///   with `error_free`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mongo_run_command_sync(
    client: *mut MongoClient,
    context: *mut OperationContext,
    db_name: *const c_char,
    command: *const Bson,
    out_data: *mut *const u8,
    out_len: *mut usize,
    out_error: *mut *mut Error,
) -> i32 {
    if out_data.is_null() || out_len.is_null() || out_error.is_null() {
        return -1;
    }

    let client_ref = match (!client.is_null()).then(|| unsafe { &*client }) {
        Some(client_ref) => client_ref,
        None => {
            boxed_error(
                out_error,
                &RustError::invalid_argument("client cannot be null"),
            );
            return -1;
        }
    };

    // The synchronous socket fast path prototype (FINDINGS F19): raw
    // blocking sockets, env-gated, noauth/nossl clients, no session, no
    // read preference. Anything the fast path does not cover falls
    // through to the normal spawned path.
    static SYNC_FAST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *SYNC_FAST.get_or_init(|| std::env::var("MONGODB_FFI_SYNC_FAST").is_ok()) {
        if let Some(pool) = &client_ref.fast_pool {
            let has_session = !context.is_null() && context.session().is_some();
            let has_rp = if context.is_null() {
                false
            } else {
                context.read_preference().map_or(true, |rp| rp.is_some())
            };
            if !has_session && !has_rp && !db_name.is_null() && !command.is_null() {
                if let Ok(Some(db_str)) = unsafe { c_char_to_str(db_name) } {
                    let command_bson = unsafe { &*command };
                    let bytes = unsafe {
                        std::slice::from_raw_parts(command_bson.data, command_bson.len)
                    };
                    match super::sync_fast::run_command(pool, db_str, bytes) {
                        Ok(reply) => {
                            match crate::bson::RawDocument::from_bytes(&reply) {
                                Ok(raw) => {
                                    let owned = OwnedBson::from_raw(raw);
                                    unsafe {
                                        *out_data = owned.0.data;
                                        *out_len = owned.0.len;
                                    }
                                    // Transfer buffer ownership to the caller.
                                    std::mem::forget(owned);
                                    return 0;
                                }
                                Err(e) => {
                                    boxed_error(
                                        out_error,
                                        &RustError::invalid_argument(e.to_string()),
                                    );
                                    return -1;
                                }
                            }
                        }
                        Err(e) => {
                            boxed_error(out_error, &e);
                            return -1;
                        }
                    }
                }
            }
        }
    }

    let outcome: Result<crate::bson::RawDocumentBuf> = (|| {
        if command.is_null() {
            return Err(RustError::invalid_argument("command cannot be null"));
        }

        let db_name_str = c_char_to_str(db_name)?
            .ok_or_else(|| RustError::invalid_argument("db_name cannot be null"))?;
        let db = client_ref.client.database(db_name_str);

        let mut options = RunCommandOptions::default();
        options.selection_criteria = context
            .read_preference()?
            .map(crate::selection_criteria::SelectionCriteria::ReadPreference);

        let command_bson = unsafe { &*command };
        let command_bytes =
            unsafe { std::slice::from_raw_parts(command_bson.data, command_bson.len) };
        let command_doc = RawDocumentBuf::from_bytes(command_bytes.to_vec())?;

        let session_ref = context.session();
        Ok((db, options, command_doc, session_ref))
    })()
    .and_then(|(db, options, command_doc, session_ref)| {
        block_on_result(&client_ref.runtime, async move {
            let mut action = db.run_raw_command(command_doc).with_options(options);
            if let Some(session) = session_ref {
                action = action.session(session);
            }
            // Keep the reply raw end to end: parsing into a Document tree
            // (the default RunCommand action) only to re-serialize in
            // OwnedBson::from_doc doubles the per-reply conversion work
            // (cf. mongo-c-driver PR 2620).
            action.as_raw().await
        })
    });

    match outcome {
        Ok(result) => {
            let owned = OwnedBson::from_raw(&result);
            unsafe {
                *out_data = owned.0.data;
                *out_len = owned.0.len;
            }
            // Transfer buffer ownership to the caller: the wrapper must
            // not drop, or it would free the bytes just handed out.
            std::mem::forget(owned);
            0
        }
        Err(e) => {
            boxed_error(out_error, &e);
            -1
        }
    }
}

/// Find a single document and block the calling thread until it completes.
///
/// Synchronous counterpart of iterating `find(limit=1)`: one round trip,
/// the server exhausts the cursor in the first response (limit = 1), so
/// no killCursors follows and the Python side never touches cursor
/// machinery or the callback bridge.
///
/// # Safety
///
/// - `client` must be a valid pointer returned from `mongo_client_new`
/// - `db_name`/`coll_name` must be valid null-terminated C strings
/// - `filter` can be null (match everything) or a valid BSON document
/// - `opts` must be a valid FindOptions (its `limit` is forced to 1)
/// - On success (0), `*out_data`/`*out_len` own a buffer the caller must
///   free with `mongo_result_buffer_free`; a null `*out_data` with
///   `*out_len == 0` means no document matched
/// - On failure (-1), `*out_error` owns an Error the caller must free
///   with `error_free`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mongo_find_one_sync(
    client: *mut MongoClient,
    ctx: *const OperationContext,
    db_name: *const c_char,
    coll_name: *const c_char,
    filter: *const Bson,
    opts: *const FindOptions,
    out_data: *mut *const u8,
    out_len: *mut usize,
    out_error: *mut *mut Error,
) -> i32 {
    if out_data.is_null() || out_len.is_null() || out_error.is_null() {
        return -1;
    }

    let client_ref = match (!client.is_null()).then(|| unsafe { &*client }) {
        Some(client_ref) => client_ref,
        None => {
            boxed_error(
                out_error,
                &RustError::invalid_argument("client cannot be null"),
            );
            return -1;
        }
    };

    let outcome: Result<Option<(usize, usize)>> = (|| {
        let db_name_str = c_char_to_str(db_name)?
            .ok_or_else(|| RustError::invalid_argument("db_name cannot be null"))?;
        let coll_name_str = c_char_to_str(coll_name)?
            .ok_or_else(|| RustError::invalid_argument("coll_name cannot be null"))?;
        let coll = client_ref
            .client
            .database(db_name_str)
            .collection::<crate::bson::Document>(coll_name_str);

        // filter can be null: match everything (mirrors mongo_find).
        let filter_doc = if filter.is_null() {
            crate::bson::doc! {}
        } else {
            let filter_ref = unsafe { &*filter };
            filter_ref.as_raw_doc()?.try_into()?
        };

        if opts.is_null() {
            return Err(RustError::invalid_argument(
                "find options cannot be null",
            ));
        }
        // Bitwise copy of the POD options struct (no Drop), then force
        // limit = 1: the server marks the cursor exhausted in the first
        // response.
        let mut opts_copy = unsafe { std::ptr::read(opts) };
        opts_copy.limit = 1;
        let options = parse_find_options(&opts_copy, ctx)?;

        let mut session_ref = ctx.session();
        Ok((coll, filter_doc, options, session_ref))
    })()
    .and_then(|(coll, filter_doc, options, mut session_ref)| {
        block_on_result(&client_ref.runtime, async move {
            let action = coll.find(filter_doc).with_options(options);
            let mut cursor = match session_ref.as_deref_mut() {
                None => FfiCursor::Base(action.batch().await?),
                Some(session) => {
                    FfiCursor::Session(action.session(session).batch().await?)
                }
            };
            let first = match &mut cursor {
                FfiCursor::Base(c) => c.next().await,
                FfiCursor::Session(c) => {
                    c.stream(session_ref.as_deref_mut().expect("session present"))
                        .next()
                        .await
                }
            };
            match first {
                Some(raw_batch) => {
                    let raw_batch = raw_batch?;
                    // RawArray iterates by reference (see
                    // BsonArray::from_batch); take the first document.
                    for bson_ref in raw_batch.doc_slices()? {
                        let bson_ref = bson_ref?;
                        let Some(doc) = bson_ref.as_document() else {
                            return Err(RustError::invalid_response(
                                "unexpected non-document in cursor batch array",
                            ));
                        };
                        // Copy the document bytes out; the source batch
                        // dies with the cursor at the end of this block.
                        let owned = OwnedBson::from_raw(doc);
                        // Pack as usizes: OwnedBson holds a raw pointer,
                        // which is not Send.
                        let parts = (owned.0.data as usize, owned.0.len);
                        std::mem::forget(owned);
                        return Ok(Some(parts));
                    }
                    Ok(None)
                }
                None => Ok(None),
            }
        })
    });

    match outcome {
        Ok(Some((data, len))) => {
            unsafe {
                *out_data = data as *const u8;
                *out_len = len;
            }
            0
        }
        Ok(None) => {
            unsafe {
                *out_data = std::ptr::null();
                *out_len = 0;
            }
            0
        }
        Err(e) => {
            boxed_error(out_error, &e);
            -1
        }
    }
}

/// Insert a single document and block the calling thread until it completes.
///
/// Synchronous counterpart of `mongo_insert_one`.
///
/// # Safety
///
/// - `client` must be a valid pointer returned from `mongo_client_new`
/// - `db_name`/`coll_name` must be valid null-terminated C strings
/// - `document` must be a valid pointer to a BSON document
/// - `comment` can be null (no comment) or a valid BsonValue
/// - On success (0), `*out_inserted_id` owns its bytes; the caller frees
///   them with `mongo_owned_bson_value_free`
/// - On failure (-1), `*out_error` owns an Error the caller must free
///   with `error_free`
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn mongo_insert_one_sync(
    client: *mut MongoClient,
    ctx: *const OperationContext,
    db_name: *const c_char,
    coll_name: *const c_char,
    document: *const Bson,
    bypass_document_validation: i8, // -1 = None, 0 = false, 1 = true
    comment: *const BsonValue,
    out_inserted_id: *mut OwnedBsonValue,
    out_error: *mut *mut Error,
) -> i32 {
    if out_inserted_id.is_null() || out_error.is_null() {
        return -1;
    }

    let client_ref = match (!client.is_null()).then(|| unsafe { &*client }) {
        Some(client_ref) => client_ref,
        None => {
            boxed_error(
                out_error,
                &RustError::invalid_argument("client cannot be null"),
            );
            return -1;
        }
    };

    let outcome: Result<()> = (|| {
        if document.is_null() {
            return Err(RustError::invalid_argument("document cannot be null"));
        }

        let db_name_str = c_char_to_str(db_name)?
            .ok_or_else(|| RustError::invalid_argument("db_name cannot be null"))?;
        let coll_name_str = c_char_to_str(coll_name)?
            .ok_or_else(|| RustError::invalid_argument("coll_name cannot be null"))?;
        let coll = client_ref
            .client
            .database(db_name_str)
            .collection::<crate::bson::Document>(coll_name_str);

        let doc_bson = unsafe { &*document };
        // Copy the document into an owned buffer: the future below may
        // outlive the caller's bytes once block_on hands control to the
        // runtime (PYTHON-6301).
        let raw_doc_buf = doc_bson.as_raw_doc()?.to_owned();

        let mut options = InsertOneOptions::default();
        if bypass_document_validation >= 0 {
            options.bypass_document_validation = Some(bypass_document_validation != 0);
        }
        if !comment.is_null() {
            let comment_val = unsafe { &*comment };
            options.comment = comment_val.to_bson()?;
        }
        options.write_concern = ctx.write_concern()?;

        let session_ref = ctx.session();
        Ok((coll, raw_doc_buf, options, session_ref))
    })()
    .and_then(|(coll, raw_doc_buf, options, session_ref)| {
        block_on_result(&client_ref.runtime, async move {
            coll.insert_one_raw(&raw_doc_buf, Some(options), session_ref).await
        })
        .and_then(|result| {
                let owned_id =
                    std::mem::ManuallyDrop::new(OwnedBsonValue::from_bson(&result.inserted_id)?);
                unsafe {
                    // OwnedBsonValue is #[repr(transparent)] over
                    // BsonValue and the destination is caller-allocated
                    // uninitialized memory: copy the bytes. The
                    // ManuallyDrop source never drops, so the bytes are
                    // transferred, not duplicated.
                    std::ptr::copy_nonoverlapping(
                        &*owned_id as *const OwnedBsonValue as *const u8,
                        out_inserted_id as *mut u8,
                        std::mem::size_of::<OwnedBsonValue>(),
                    );
                }
                Ok(())
            })
    });

    match outcome {
        Ok(()) => 0,
        Err(e) => {
            boxed_error(out_error, &e);
            -1
        }
    }
}
