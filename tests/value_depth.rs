use json_patch::{CopyOperation, PatchOperation};
use serde_json::{json, Value};

fn nested(containers: usize) -> Value {
    (0..containers).fold(Value::Null, |child, _| Value::Array(vec![child]))
}
fn copy(from: &str, path: &str) -> PatchOperation {
    PatchOperation::Copy(CopyOperation {
        from: from.parse().unwrap(),
        path: path.parse().unwrap(),
    })
}
fn assert_depth_error(result: Result<(), json_patch::PatchError>) {
    let error = result.expect_err("copy must reject excessive nesting");
    assert_eq!(
        error.kind.to_string(),
        "value would exceed maximum container depth of 128"
    );
}

#[test]
fn root_copy_accepts_128_containers_and_rejects_129_before_mutation() {
    for height in [0, 1, 127, 128, 129] {
        let source = nested(height);
        let mut doc = json!({"source": source});
        let before = doc.clone();
        let result = json_patch::patch_unsafe(&mut doc, &[copy("/source", "")]);
        if height <= 128 {
            result.unwrap();
            assert_eq!(doc, before["source"]);
        } else {
            assert_depth_error(result);
            assert_eq!(doc, before);
        }
    }
}

#[test]
fn destination_ancestors_count_toward_container_limit() {
    for height in [126, 127, 128] {
        let mut doc = json!({"source": nested(height), "destination": null});
        let before = doc.clone();
        let result = json_patch::patch_unsafe(&mut doc, &[copy("/source", "/destination")]);
        if height <= 127 {
            result.unwrap();
            assert_eq!(doc["destination"], before["source"]);
        } else {
            assert_depth_error(result);
            assert_eq!(doc, before);
        }
    }
}

#[test]
fn escaped_tokens_count_as_single_ancestors() {
    for height in [126, 127] {
        let mut doc = json!({"source": nested(height), "a/b": {"~": null}});
        let before = doc.clone();
        let result = json_patch::patch_unsafe(&mut doc, &[copy("/source", "/a~1b/~0")]);
        if height == 126 {
            result.unwrap();
            assert_eq!(doc["a/b"]["~"], before["source"]);
        } else {
            assert_depth_error(result);
            assert_eq!(doc, before);
        }
    }
}

#[test]
fn scalar_copy_at_128_ancestors_is_allowed() {
    let path = format!("/d{}", "/0".repeat(127));
    let mut doc = json!({"source": 17, "d": nested(127)});
    json_patch::patch_unsafe(&mut doc, &[copy("/source", &path)]).unwrap();
    assert_eq!(doc.pointer(&path), Some(&json!(17)));

    let path = format!("/d{}", "/0".repeat(128));
    let mut doc = json!({"source": 17, "d": nested(128)});
    let before = doc.clone();
    assert_depth_error(json_patch::patch_unsafe(
        &mut doc,
        &[copy("/source", &path)],
    ));
    assert_eq!(doc, before);
}

#[test]
fn flat_feedback_copy_stops_and_atomic_patch_rolls_back() {
    let operations = vec![copy("", "/a"); 128];
    let original = json!({"a": null});
    let mut doc = original.clone();
    assert_depth_error(json_patch::patch(&mut doc, &operations));
    assert_eq!(doc, original);

    let mut doc = original;
    let error = json_patch::patch_unsafe(&mut doc, &operations).unwrap_err();
    assert_eq!(error.operation, 127);
    assert_eq!(
        error.kind.to_string(),
        "value would exceed maximum container depth of 128"
    );
    let mut current = &doc;
    let mut count = 0;
    while let Value::Object(object) = current {
        count += 1;
        assert_eq!(object.len(), 1);
        current = &object["a"];
    }
    assert_eq!(count, 128);
    assert!(current.is_null());
}

#[test]
fn shallow_wide_copy_and_unicode_serialization_are_preserved() {
    let width = if cfg!(miri) { 12 } else { 2048 };
    let source = Value::Array(
        (0..width)
            .map(|n| json!({"number": n, "text": "é🙂/~"}))
            .collect(),
    );
    let mut doc = json!({"source": source, "destination": null});
    let operation = copy("/source", "/destination");
    let formatted = operation.to_string();
    let decoded: PatchOperation = serde_json::from_str(&formatted).unwrap();
    assert_eq!(decoded, operation);
    json_patch::patch(&mut doc, &[operation]).unwrap();
    assert_eq!(doc["source"], doc["destination"]);
}

#[test]
fn invalid_from_and_shallow_destination_errors_are_preserved() {
    let original = json!({"source": 1});
    let mut doc = original.clone();
    let error = json_patch::patch(&mut doc, &[copy("/missing", "/target")]).unwrap_err();
    assert!(matches!(
        error.kind,
        json_patch::PatchErrorKind::InvalidFromPointer
    ));
    assert_eq!(doc, original);
    let error = json_patch::patch(&mut doc, &[copy("/source", "/missing/target")]).unwrap_err();
    assert!(matches!(
        error.kind,
        json_patch::PatchErrorKind::InvalidPointer
    ));
    assert_eq!(doc, original);
}

#[test]
fn empty_objects_and_arrays_still_count_as_containers() {
    for leaf in [json!({}), json!([])] {
        for height in [128, 129] {
            let source = (1..height).fold(leaf.clone(), |child, _| Value::Array(vec![child]));
            let mut doc = json!({"source": source});
            let before = doc.clone();
            let result = json_patch::patch_unsafe(&mut doc, &[copy("/source", "")]);
            if height == 128 {
                result.unwrap();
                assert_eq!(doc, before["source"]);
            } else {
                assert_depth_error(result);
                assert_eq!(doc, before);
            }
        }
    }
}

#[test]
fn empty_key_array_append_and_typed_error_contract() {
    let mut doc = json!({"source": [1, 2], "": null, "array": []});
    json_patch::patch(
        &mut doc,
        &[copy("/source", "/"), copy("/source", "/array/-")],
    )
    .unwrap();
    assert_eq!(doc[""], json!([1, 2]));
    assert_eq!(doc["array"], json!([[1, 2]]));

    let mut doc = json!({"source": nested(129)});
    let before = doc.clone();
    let error = json_patch::patch(&mut doc, &[copy("/source", "")]).unwrap_err();
    assert!(matches!(
        error.kind,
        json_patch::PatchErrorKind::DepthLimitExceeded { limit: 128 }
    ));
    assert_eq!(doc, before);

    // Excessive copy depth is checked before validating the destination.
    let error = json_patch::patch(&mut doc, &[copy("/source", "/missing/target")]).unwrap_err();
    assert!(matches!(
        error.kind,
        json_patch::PatchErrorKind::DepthLimitExceeded { limit: 128 }
    ));
    assert_eq!(doc, before);
}

#[test]
fn add_and_replace_check_before_cloning_or_mutating() {
    for height in [127, 128] {
        for replace in [false, true] {
            let operation = if replace {
                PatchOperation::Replace(json_patch::ReplaceOperation {
                    path: "/target".parse().unwrap(),
                    value: nested(height),
                })
            } else {
                PatchOperation::Add(json_patch::AddOperation {
                    path: "/target".parse().unwrap(),
                    value: nested(height),
                })
            };
            let mut doc = json!({"target": "unchanged"});
            let before = doc.clone();
            let result = json_patch::patch(&mut doc, &[operation]);
            if height == 127 {
                result.unwrap();
                assert_eq!(doc["target"], nested(height));
            } else {
                assert_depth_error(result);
                assert_eq!(doc, before);
            }
        }
    }
}

#[test]
fn move_depth_rejection_keeps_source_and_target() {
    for height in [127, 128] {
        let mut doc = json!({"source": nested(height), "target": "unchanged"});
        let before = doc.clone();
        let operation = PatchOperation::Move(json_patch::MoveOperation {
            from: "/source".parse().unwrap(),
            path: "/target".parse().unwrap(),
        });
        let result = json_patch::patch_unsafe(&mut doc, &[operation]);
        if height == 127 {
            result.unwrap();
            assert!(doc.get("source").is_none());
            assert_eq!(doc["target"], before["source"]);
        } else {
            assert_depth_error(result);
            assert_eq!(doc, before);
        }
    }
    let mut existing_deep = nested(129);
    let operation = PatchOperation::Move(json_patch::MoveOperation {
        from: "".parse().unwrap(),
        path: "".parse().unwrap(),
    });
    json_patch::patch(&mut existing_deep, &[operation]).unwrap();
    assert_eq!(existing_deep, nested(129));
}

#[test]
fn alternating_move_feedback_is_bounded_with_atomic_rollback() {
    let original = Value::Array(vec![json!({}); 130]);
    let operations: Vec<_> = (0..128)
        .map(|index| {
            PatchOperation::Move(json_patch::MoveOperation {
                from: if index % 2 == 0 { "/0" } else { "/1" }.parse().unwrap(),
                path: if index % 2 == 0 { "/1/a" } else { "/0/a" }
                    .parse()
                    .unwrap(),
            })
        })
        .collect();
    let mut doc = original.clone();
    assert_depth_error(json_patch::patch(&mut doc, &operations));
    assert_eq!(doc, original);

    let mut doc = original;
    let error = json_patch::patch_unsafe(&mut doc, &operations).unwrap_err();
    assert_eq!(error.operation, 126);
    assert!(matches!(
        error.kind,
        json_patch::PatchErrorKind::DepthLimitExceeded { limit: 128 }
    ));
    assert_eq!(doc.as_array().unwrap().len(), 4);
}
