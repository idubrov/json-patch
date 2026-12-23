use json_patch::{
    AddOperation, CopyOperation, MoveOperation, Patch, PatchOperation, RemoveOperation,
    ReplaceOperation, TestOperation,
};
use serde_json::{from_str, from_value, json, Value};

#[test]
fn parse_from_value() {
    let json = json!([{"op": "add", "path": "/a/b", "value": 1}, {"op": "remove", "path": "/c"}]);
    let patch: Patch = from_value(json).unwrap();

    assert_eq!(
        patch,
        Patch(vec![
            PatchOperation::Add(AddOperation {
                path: "/a/b".parse().unwrap(),
                value: Value::from(1),
            }),
            PatchOperation::Remove(RemoveOperation {
                path: "/c".parse().unwrap(),
            }),
        ])
    );

    let _patch: Patch =
        from_str(r#"[{"op": "add", "path": "/a/b", "value": 1}, {"op": "remove", "path": "/c"}]"#)
            .unwrap();
}

#[test]
fn parse_from_string() {
    let patch: Patch =
        from_str(r#"[{"op": "add", "path": "/a/b", "value": 1}, {"op": "remove", "path": "/c"}]"#)
            .unwrap();

    assert_eq!(
        patch,
        Patch(vec![
            PatchOperation::Add(AddOperation {
                path: "/a/b".parse().unwrap(),
                value: Value::from(1),
            }),
            PatchOperation::Remove(RemoveOperation {
                path: "/c".parse().unwrap(),
            }),
        ])
    );
}

#[test]
fn serialize_patch() {
    let s = r#"[{"op":"add","path":"/a/b","value":1},{"op":"remove","path":"/c"}]"#;
    let patch: Patch = from_str(s).unwrap();

    let serialized = serde_json::to_string(&patch).unwrap();
    assert_eq!(serialized, s);
}

#[test]
fn display_add_operation() {
    let op = PatchOperation::Add(AddOperation {
        path: "/a/b/c".parse().unwrap(),
        value: json!(["hello", "bye"]),
    });
    assert_eq!(
        op.to_string(),
        r#"{"op":"add","path":"/a/b/c","value":["hello","bye"]}"#
    );
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "add",
  "path": "/a/b/c",
  "value": [
    "hello",
    "bye"
  ]
}"#
    );
}

#[test]
fn display_remove_operation() {
    let op = PatchOperation::Remove(RemoveOperation {
        path: "/a/b/c".parse().unwrap(),
    });
    assert_eq!(op.to_string(), r#"{"op":"remove","path":"/a/b/c"}"#);
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "remove",
  "path": "/a/b/c"
}"#
    );
}

#[test]
fn display_replace_operation() {
    let op = PatchOperation::Replace(ReplaceOperation {
        path: "/a/b/c".parse().unwrap(),
        value: json!(42),
    });
    assert_eq!(
        op.to_string(),
        r#"{"op":"replace","path":"/a/b/c","value":42}"#
    );
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "replace",
  "path": "/a/b/c",
  "value": 42
}"#
    );
}

#[test]
fn display_move_operation() {
    let op = PatchOperation::Move(MoveOperation {
        from: "/a/b/c".parse().unwrap(),
        path: "/a/b/d".parse().unwrap(),
    });
    assert_eq!(
        op.to_string(),
        r#"{"op":"move","from":"/a/b/c","path":"/a/b/d"}"#
    );
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "move",
  "from": "/a/b/c",
  "path": "/a/b/d"
}"#
    );
}

#[test]
fn display_copy_operation() {
    let op = PatchOperation::Copy(CopyOperation {
        from: "/a/b/d".parse().unwrap(),
        path: "/a/b/e".parse().unwrap(),
    });
    assert_eq!(
        op.to_string(),
        r#"{"op":"copy","from":"/a/b/d","path":"/a/b/e"}"#
    );
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "copy",
  "from": "/a/b/d",
  "path": "/a/b/e"
}"#
    );
}

#[test]
fn display_test_operation() {
    let op = PatchOperation::Test(TestOperation {
        path: "/a/b/c".parse().unwrap(),
        value: json!("hello"),
    });
    assert_eq!(
        op.to_string(),
        r#"{"op":"test","path":"/a/b/c","value":"hello"}"#
    );
    assert_eq!(
        format!("{:#}", op),
        r#"{
  "op": "test",
  "path": "/a/b/c",
  "value": "hello"
}"#
    );
}

#[test]
fn display_patch() {
    let patch = Patch(vec![
        PatchOperation::Add(AddOperation {
            path: "/a/b/c".parse().unwrap(),
            value: json!(["hello", "bye"]),
        }),
        PatchOperation::Remove(RemoveOperation {
            path: "/a/b/c".parse().unwrap(),
        }),
    ]);

    assert_eq!(
        patch.to_string(),
        r#"[{"op":"add","path":"/a/b/c","value":["hello","bye"]},{"op":"remove","path":"/a/b/c"}]"#
    );
    assert_eq!(
        format!("{:#}", patch),
        r#"[
  {
    "op": "add",
    "path": "/a/b/c",
    "value": [
      "hello",
      "bye"
    ]
  },
  {
    "op": "remove",
    "path": "/a/b/c"
  }
]"#
    );
}

#[test]
fn display_patch_default() {
    let patch = Patch::default();
    assert_eq!(patch.to_string(), r#"[]"#);
}

#[test]
fn display_patch_operation_default() {
    let op = PatchOperation::default();
    assert_eq!(op.to_string(), r#"{"op":"test","path":"","value":null}"#);
}

#[test]
fn test_operation_numeric_equality_rfc6902() {
    let mut doc: Value = from_str(
        r#"{
            "int": 1,
            "float_int": 1.0,
            "exp": 1e2,
            "zero": 0,
            "neg_zero": -0.0,
            "neg": -42,
            "large_exact_2p53": 9007199254740992,
            "large_odd": 9007199254740993,
            "i64_min": -9223372036854775808,
            "i64_max": 9223372036854775807,
            "u64_max": 18446744073709551615,
            "nested": { "arr": [1, -0.0, { "k": 100.0 }] }
        }"#,
    )
    .unwrap();

    // RFC 6902 Section 4.6: numbers are equal if their values are numerically equal,
    // including recursively inside arrays and objects.
    let ok_patch: Patch = from_str(
        r#"[
            { "op": "test", "path": "/int", "value": 1.0 },
            { "op": "test", "path": "/int", "value": 1e0 },
            { "op": "test", "path": "/float_int", "value": 1 },
            { "op": "test", "path": "/exp", "value": 100 },
            { "op": "test", "path": "/zero", "value": 0.0 },
            { "op": "test", "path": "/zero", "value": -0.0 },
            { "op": "test", "path": "/neg_zero", "value": 0 },
            { "op": "test", "path": "/neg_zero", "value": 0.0 },
            { "op": "test", "path": "/neg", "value": -42.0 },
            { "op": "test", "path": "/large_exact_2p53", "value": 9007199254740992.0 },
            { "op": "test", "path": "/i64_min", "value": -9223372036854775808.0 },
            { "op": "test", "path": "/nested", "value": { "arr": [1.0, 0, { "k": 1e2 }] } }
        ]"#,
    )
    .unwrap();
    json_patch::patch(&mut doc, &ok_patch).unwrap();

    // Distinct numeric values (including >2^53 precision boundaries) and non-number types must fail.
    for failing in [
        r#"[{ "op": "test", "path": "/int", "value": 1.5 }]"#,
        r#"[{ "op": "test", "path": "/int", "value": 1.0000000000000002 }]"#,
        r#"[{ "op": "test", "path": "/neg", "value": -0.0 }]"#,
        r#"[{ "op": "test", "path": "/neg_zero", "value": -1 }]"#,
        r#"[{ "op": "test", "path": "/int", "value": "1" }]"#,
        r#"[{ "op": "test", "path": "/large_odd", "value": 9007199254740992.0 }]"#,
        r#"[{ "op": "test", "path": "/i64_max", "value": 9223372036854775808.0 }]"#,
        r#"[{ "op": "test", "path": "/u64_max", "value": 18446744073709551616.0 }]"#,
        r#"[{ "op": "test", "path": "/nested", "value": { "arr": [1.0, 1, { "k": 1e2 }] } }]"#,
    ] {
        let bad_patch: Patch = from_str(failing).unwrap();
        let err = json_patch::patch(&mut doc, &bad_patch).unwrap_err();
        assert!(
            matches!(err.kind, json_patch::PatchErrorKind::TestFailed),
            "expected TestFailed for {failing}, got {err:?}"
        );
    }
}

/// Run with `--features serde_json/arbitrary_precision`, otherwise the numbers are rounded by the
/// parser already.
#[test]
fn test_operation_arbitrary_precision() {
    if from_str::<Value>("0.10").unwrap().to_string() != "0.10" {
        return;
    }

    for (left, right, equal) in [
        ("100000000000000000001", "100000000000000000002", false),
        ("100000000000000000000", "1e20", true),
        ("0.1", "0.10000000000000000001", false),
        ("0.1", "0.10", true),
        ("1", "1.00000000000000000001", false),
        ("1", "1.00000000000000000000", true),
        ("-1", "-1.00000000000000000001", false),
        ("18446744073709551615", "1.8446744073709551615e19", true),
        ("9223372036854775808", "9.223372036854776e18", false),
        ("1200", "1.2E+3", true),
        ("1e400", "10e399", true),
        ("1e400", "-1e400", false),
        ("0", "1e-400", false),
        ("0", "-0.0e5", true),
    ] {
        for (left, right) in [(left, right), (right, left)] {
            let mut doc: Value = from_str(left).unwrap();
            let patch: Patch = from_str(&format!(
                r#"[{{ "op": "test", "path": "", "value": {right} }}]"#
            ))
            .unwrap();
            assert_eq!(
                json_patch::patch(&mut doc, &patch).is_ok(),
                equal,
                "{left} and {right}"
            );
        }
    }
}
