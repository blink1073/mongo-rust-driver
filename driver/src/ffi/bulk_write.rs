//! FFI bulk write operations.
//!
//! This module provides a C-compatible API for the server-side `bulkWrite`
//! command (MongoDB 8.0+), wrapping [`crate::Client::bulk_write`]. Unlike the
//! collection-level bulk helpers, it takes mixed, cross-namespace operations
//! in a single request (PYTHON-6301 F3).
//!
//! # Model contract
//!
//! Each element of the models array is a BSON document in the server
//! bulkWrite op shape, plus a `ns` string ("db.coll"):
//!
//! - insert: `{ "ns": "db.coll", "insert": -1, "document": { ... } }`
//! - update: `{ "ns": ..., "update": -1, "filter": { ... }, "updateMods": <doc or pipeline>,
//!   "multi": <bool, default false>, "upsert"?, "arrayFilters"?, "collation"?, "hint"?, "sort"? }`
//! - replace: `{ "ns": ..., "replace": -1, "filter": { ... }, "replacement": { ... }, "upsert"?,
//!   "collation"?, "hint"?, "sort"? }`
//! - delete: `{ "ns": ..., "delete": -1, "filter": { ... }, "multi": <bool, default false>,
//!   "collation"?, "hint"? }`
//!
//! The numeric op key is ignored (the array position is the op index); it is
//! accepted so callers can pass the server-shaped op documents unchanged.

#[cfg(test)]
mod tests;

use std::ffi::c_void;

use crate::{
    bson::{Document, RawDocument},
    ffi::{
        types::{BsonArray, ContextExt},
        utils::with_err_callback,
    },
    options::{UpdateModifications, WriteModel},
};

use super::{
    client::MongoClient,
    error::Error,
    types::{Bson, BsonValue, OperationContext},
};

/// Callback type for bulk_write results.
///
/// - `userdata`: The userdata pointer passed to `mongo_bulk_write`
/// - `result`: The summary result (null on error)
/// - `error`: Error details (null on success)
///
/// Result and error pointers are valid only during callback invocation.
pub type BulkWriteCallback = extern "C" fn(
    userdata: *mut c_void,
    result: *const BulkWriteResult, // null on error
    error: *const Error,            // null on success
);

/// Summary result of a bulk_write operation.
#[repr(C)]
pub struct BulkWriteResult {
    /// The total number of documents inserted across all operations.
    pub inserted_count: i64,
    /// The total number of documents matched across all operations.
    pub matched_count: i64,
    /// The total number of documents modified across all operations.
    pub modified_count: i64,
    /// The total number of documents upserted across all operations.
    pub upserted_count: i64,
    /// The total number of documents deleted across all operations.
    pub deleted_count: i64,
}

/// Parse a "db.coll" namespace string.
fn parse_ns(ns: &str) -> crate::error::Result<crate::Namespace> {
    let (db, coll) = ns.split_once('.').ok_or_else(|| {
        crate::error::Error::invalid_argument("ns must be a \"db.coll\" namespace string")
    })?;
    Ok(crate::Namespace::new(db, coll))
}

/// Parse an update modification: either an update-operator document or an
/// aggregation pipeline array.
fn parse_update_mods(mods: &crate::bson::Bson) -> crate::error::Result<UpdateModifications> {
    match mods {
        crate::bson::Bson::Document(doc) => Ok(UpdateModifications::Document(doc.clone())),
        crate::bson::Bson::Array(pipeline) => {
            let mut stages = vec![];
            for stage in pipeline {
                match stage {
                    crate::bson::Bson::Document(doc) => stages.push(doc.clone()),
                    other => {
                        return Err(crate::error::Error::invalid_argument(format!(
                            "update pipeline stages must be documents, got {other:?}"
                        )));
                    }
                }
            }
            Ok(UpdateModifications::Pipeline(stages))
        }
        other => Err(crate::error::Error::invalid_argument(format!(
            "updateMods must be a document or an array, got {other:?}"
        ))),
    }
}

/// Apply the optional fields shared by the update models (sort is
/// UpdateOneModel-only: a many-update has no single document to pick).
macro_rules! apply_update_optional_fields {
    ($model:expr, $upsert:expr, $array_filters:expr, $collation:expr, $hint:expr, $sort:expr) => {{
        let mut model = $model;
        model.array_filters = $array_filters;
        model.collation = $collation;
        model.hint = $hint;
        model.upsert = $upsert;
        model.sort = $sort;
        model
    }};
}

/// Apply the optional fields shared by all non-sort update models.
macro_rules! apply_many_optional_fields {
    ($model:expr, $upsert:expr, $array_filters:expr, $collation:expr, $hint:expr) => {{
        let mut model = $model;
        model.array_filters = $array_filters;
        model.collation = $collation;
        model.hint = $hint;
        model.upsert = $upsert;
        model
    }};
}

/// Parse one op document into a WriteModel.
fn parse_model(raw: &RawDocument) -> crate::error::Result<WriteModel> {
    let op: Document = raw.try_into()?;
    let namespace = parse_ns(op.get_str("ns")?)?;

    if op.get("insert").is_some() {
        let document = op.get_document("document")?.clone();
        Ok(WriteModel::from(
            crate::options::InsertOneModel::builder()
                .namespace(namespace)
                .document(document)
                .build(),
        ))
    } else if op.get("update").is_some() {
        let filter = op.get_document("filter")?.clone();
        let update = parse_update_mods(op.get("updateMods").ok_or_else(|| {
            crate::error::Error::invalid_argument("update op requires updateMods")
        })?)?;
        let upsert = op.get_bool("upsert").ok();
        let array_filters = op.get_array("arrayFilters").ok().cloned();
        let collation = op.get_document("collation").ok().cloned();
        let hint = op.get("hint").cloned();
        let sort = op.get_document("sort").ok().cloned();
        if op.get_bool("multi").unwrap_or(false) {
            let model = apply_many_optional_fields!(
                crate::options::UpdateManyModel::builder()
                    .namespace(namespace)
                    .filter(filter)
                    .update(update)
                    .build(),
                upsert,
                array_filters,
                collation,
                hint
            );
            Ok(WriteModel::from(model))
        } else {
            let model = apply_update_optional_fields!(
                crate::options::UpdateOneModel::builder()
                    .namespace(namespace)
                    .filter(filter)
                    .update(update)
                    .build(),
                upsert,
                array_filters,
                collation,
                hint,
                sort
            );
            Ok(WriteModel::from(model))
        }
    } else if op.get("replace").is_some() {
        let filter = op.get_document("filter")?.clone();
        // Accept "replacement" or the server's "updateMods" alias.
        let replacement = match op.get("replacement").or_else(|| op.get("updateMods")) {
            Some(crate::bson::Bson::Document(doc)) => doc.clone(),
            Some(other) => {
                return Err(crate::error::Error::invalid_argument(format!(
                    "replacement must be a document, got {other:?}"
                )));
            }
            None => {
                return Err(crate::error::Error::invalid_argument(
                    "replace op requires replacement",
                ));
            }
        };
        let mut model = crate::options::ReplaceOneModel::builder()
            .namespace(namespace)
            .filter(filter)
            .replacement(replacement)
            .build();
        model.collation = op.get_document("collation").ok().cloned();
        model.hint = op.get("hint").cloned();
        model.upsert = op.get_bool("upsert").ok();
        model.sort = op.get_document("sort").ok().cloned();
        Ok(WriteModel::from(model))
    } else if op.get("delete").is_some() {
        let filter = op.get_document("filter")?.clone();
        let collation = op.get_document("collation").ok().cloned();
        let hint = op.get("hint").cloned();
        if op.get_bool("multi").unwrap_or(false) {
            let mut model = crate::options::DeleteManyModel::builder()
                .namespace(namespace)
                .filter(filter)
                .build();
            model.collation = collation;
            model.hint = hint;
            Ok(WriteModel::from(model))
        } else {
            let mut model = crate::options::DeleteOneModel::builder()
                .namespace(namespace)
                .filter(filter)
                .build();
            model.collation = collation;
            model.hint = hint;
            Ok(WriteModel::from(model))
        }
    } else {
        Err(crate::error::Error::invalid_argument(
            "op document must carry one of: insert, update, replace, delete",
        ))
    }
}

/// Execute a server-side bulkWrite command (MongoDB 8.0+) asynchronously.
///
/// The models carry mixed, cross-namespace operations; see the module docs
/// for the op document contract.
///
/// # Safety
///
/// - `client` must be a valid pointer returned from `mongo_client_new`
/// - `models` must be a valid BsonArray of op documents (see the module docs)
/// - `ctx` can be null (no session/options) or a valid pointer to OperationContext
/// - `comment` can be null or a valid pointer to a BsonValue
/// - `let_vars` can be null or a valid pointer to a BSON document
/// - `callback` must be a valid function pointer
/// - `userdata` can be any value and will be passed to the callback
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mongo_bulk_write(
    client: *mut MongoClient,
    ctx: *const OperationContext,
    models: BsonArray,
    ordered: i8,                    // -1 = default (true), 0 = false, 1 = true
    bypass_document_validation: i8, // -1 = None, 0 = false, 1 = true
    comment: *const BsonValue,
    let_vars: *const Bson,
    callback: BulkWriteCallback,
    userdata: *mut c_void,
) {
    let (models_vec, comment_bson, let_vars_doc) = with_err_callback!(callback, userdata, || {
        use crate::error::Error;

        if client.is_null() {
            return Err(Error::invalid_argument("client cannot be null"));
        }
        if models.is_empty() {
            return Err(Error::invalid_argument("models cannot be empty"));
        }

        // Parse the op documents into WriteModels: the spawned task below
        // outlives this call, and the caller's bytes are only pinned by its
        // frame for the duration of a blocking wait (PYTHON-6301).
        let mut models_vec = vec![];
        for raw in models.to_raw_docs() {
            models_vec.push(parse_model(raw)?);
        }

        let comment_bson = if comment.is_null() {
            None
        } else {
            unsafe { (&*comment).to_bson() }?
        };
        let let_vars_doc = if let_vars.is_null() {
            None
        } else {
            Some(unsafe { (&*let_vars).as_raw_doc() }?.try_into()?)
        };

        Ok((models_vec, comment_bson, let_vars_doc))
    });

    let session_ref = ctx.session();
    let userdata_ptr = userdata as usize;
    let client_ref = &*client;
    client_ref.runtime.spawn(async move {
        let mut action = client_ref.client.bulk_write(models_vec);
        if ordered >= 0 {
            action = action.ordered(ordered != 0);
        }
        if bypass_document_validation >= 0 {
            action = action.bypass_document_validation(bypass_document_validation != 0);
        }
        if let Some(comment) = comment_bson {
            action = action.comment(comment);
        }
        if let Some(let_vars) = let_vars_doc {
            action = action.let_vars(let_vars);
        }
        if let Some(session) = session_ref {
            action = action.session(session);
        }
        let result = action.await;

        let userdata = userdata_ptr as *mut c_void;
        with_err_callback!(callback, userdata, || {
            let result: crate::results::SummaryBulkWriteResult = result?;
            let out = BulkWriteResult {
                inserted_count: result.inserted_count,
                matched_count: result.matched_count,
                modified_count: result.modified_count,
                upserted_count: result.upserted_count,
                deleted_count: result.deleted_count,
            };
            callback(userdata, &out, std::ptr::null());
            Ok(())
        });
    });
}
