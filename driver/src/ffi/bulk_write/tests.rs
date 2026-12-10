use std::{
    ffi::{c_void, CString},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    bson::doc,
    ffi::{
        bulk_write::{mongo_bulk_write, BulkWriteResult},
        client::{mongo_client_destroy, mongo_client_new},
        error::{Error, ErrorType},
        types::{BsonArray, ConnectionSettings},
    },
};

extern "C" fn noop_callback(_userdata: *mut c_void) {}

extern "C" fn bulk_write_callback(
    userdata: *mut c_void,
    result: *const BulkWriteResult,
    error: *const Error,
) {
    unsafe {
        let callback_invoked = &*(userdata as *const AtomicBool);
        callback_invoked.store(true, Ordering::SeqCst);

        // For invalid-input tests, we expect an error
        if !error.is_null() {
            let error_ref = &*error;
            assert_eq!(
                error_ref.error_type,
                ErrorType::InvalidArgument as u8,
                "Error should be InvalidArgument for invalid inputs"
            );
            assert!(result.is_null(), "Result should be null when error is set");
        }
    }
}

fn test_conn_settings(hosts: &CString) -> ConnectionSettings {
    ConnectionSettings {
        hosts: hosts.as_ptr(),
        app_name: ptr::null(),
        compressors: ptr::null(),
        direct_connection: false,
        load_balanced: false,
        max_pool_size: -1,
        min_pool_size: -1,
        max_idle_time_ms: -1,
        connect_timeout_ms: -1,
        socket_timeout_ms: -1,
        server_selection_timeout_ms: -1,
        local_threshold_ms: -1,
        heartbeat_frequency_ms: -1,
        replica_set: ptr::null(),
        read_preference_mode: 0,
        srv_service_name: ptr::null(),
        srv_max_hosts: -1,
    }
}

/// Encode a BsonArray of op documents for the FFI call. The encoded bytes
/// and pointer vec must outlive the call; the callbacks for validation
/// errors fire synchronously before `mongo_bulk_write` returns.
fn models_array(op_docs: Vec<crate::bson::Document>) -> (BsonArray, Vec<Vec<u8>>, Vec<*const u8>) {
    let mut encoded = vec![];
    for doc in op_docs {
        let mut bytes = Vec::new();
        doc.to_writer(&mut bytes).expect("encode should work");
        encoded.push(bytes);
    }
    let ptrs: Vec<*const u8> = encoded.iter().map(|bytes| bytes.as_ptr()).collect();
    let array = BsonArray {
        data: ptrs.as_ptr(),
        len: ptrs.len(),
    };
    (array, encoded, ptrs)
}

#[test]
fn test_bulk_write_null_client() {
    let (array, _encoded, _ptrs) =
        models_array(vec![doc! { "insert": -1, "document": doc! { "a": 1 } }]);
    let callback_invoked = AtomicBool::new(false);

    unsafe {
        mongo_bulk_write(
            ptr::null_mut(), // null client
            ptr::null(),     // no context
            array,
            -1,          // ordered: default
            -1,          // bypass_document_validation: None
            ptr::null(), // no comment
            ptr::null(), // no let_vars
            bulk_write_callback,
            &callback_invoked as *const AtomicBool as *mut c_void,
        );
    }

    assert!(
        callback_invoked.load(Ordering::SeqCst),
        "Callback should be invoked for null client"
    );
}

#[test]
fn test_bulk_write_empty_models() {
    let hosts = CString::new("localhost:27017").unwrap();
    let conn_settings = test_conn_settings(&hosts);

    unsafe {
        let client = mongo_client_new(
            &conn_settings,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
        );
        assert!(!client.is_null(), "Client should be created");

        let (array, _encoded, _ptrs) = models_array(vec![]);
        let callback_invoked = AtomicBool::new(false);

        mongo_bulk_write(
            client,
            ptr::null(),
            array,
            -1,
            -1,
            ptr::null(),
            ptr::null(),
            bulk_write_callback,
            &callback_invoked as *const AtomicBool as *mut c_void,
        );

        assert!(
            callback_invoked.load(Ordering::SeqCst),
            "Callback should be invoked for empty models"
        );

        mongo_client_destroy(client, noop_callback, ptr::null_mut());
    }
}

#[test]
fn test_bulk_write_unparseable_op() {
    // An op document with no insert/update/replace/delete key must surface
    // an InvalidArgument error through the callback.
    let hosts = CString::new("localhost:27017").unwrap();
    let conn_settings = test_conn_settings(&hosts);

    unsafe {
        let client = mongo_client_new(
            &conn_settings,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
        );
        assert!(!client.is_null(), "Client should be created");

        let (array, _encoded, _ptrs) = models_array(vec![doc! { "ns": "db.coll" }]);
        let callback_invoked = AtomicBool::new(false);

        mongo_bulk_write(
            client,
            ptr::null(),
            array,
            -1,
            -1,
            ptr::null(),
            ptr::null(),
            bulk_write_callback,
            &callback_invoked as *const AtomicBool as *mut c_void,
        );

        assert!(
            callback_invoked.load(Ordering::SeqCst),
            "Callback should be invoked for an unparseable op"
        );

        mongo_client_destroy(client, noop_callback, ptr::null_mut());
    }
}
