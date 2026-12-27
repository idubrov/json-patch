//! A [JSON Patch (RFC 6902)](https://tools.ietf.org/html/rfc6902) and
//! [JSON Merge Patch (RFC 7396)](https://tools.ietf.org/html/rfc7396) implementation for Rust.
//!
//! # Usage
//!
//! Add this to your *Cargo.toml*:
//! ```toml
//! [dependencies]
//! json-patch = "*"
//! ```
//!
//! # Examples
//! Create and patch document using JSON Patch:
//!
//! ```rust
//! #[macro_use]
//! use json_patch::{Patch, patch};
//! use serde_json::{from_value, json};
//!
//! # pub fn main() {
//! let mut doc = json!([
//!     { "name": "Andrew" },
//!     { "name": "Maxim" }
//! ]);
//!
//! let p: Patch = from_value(json!([
//!   { "op": "test", "path": "/0/name", "value": "Andrew" },
//!   { "op": "add", "path": "/0/happy", "value": true }
//! ])).unwrap();
//!
//! patch(&mut doc, &p).unwrap();
//! assert_eq!(doc, json!([
//!   { "name": "Andrew", "happy": true },
//!   { "name": "Maxim" }
//! ]));
//!
//! # }
//! ```
//!
//! Create and patch document using JSON Merge Patch:
//!
//! ```rust
//! #[macro_use]
//! use json_patch::merge;
//! use serde_json::json;
//!
//! # pub fn main() {
//! let mut doc = json!({
//!   "title": "Goodbye!",
//!   "author" : {
//!     "givenName" : "John",
//!     "familyName" : "Doe"
//!   },
//!   "tags":[ "example", "sample" ],
//!   "content": "This will be unchanged"
//! });
//!
//! let patch = json!({
//!   "title": "Hello!",
//!   "phoneNumber": "+01-123-456-7890",
//!   "author": {
//!     "familyName": null
//!   },
//!   "tags": [ "example" ]
//! });
//!
//! merge(&mut doc, &patch);
//! assert_eq!(doc, json!({
//!   "title": "Hello!",
//!   "author" : {
//!     "givenName" : "John"
//!   },
//!   "tags": [ "example" ],
//!   "content": "This will be unchanged",
//!   "phoneNumber": "+01-123-456-7890"
//! }));
//! # }
//! ```
//!
//! ## Value depth limit
//!
//! `patch` and `patch_unsafe` reject an `add`, `replace`, nontrivial `move`, or
//! `copy` when destination pointer token depth plus the inserted value's object/array
//! nesting would exceed 128 containers. `PatchErrorKind::DepthLimitExceeded` is
//! returned before cloning the input value or removing a move source. This prevents
//! flat transformation sequences from building values whose recursive cloning or
//! ordinary cleanup can overflow a worker thread's stack.
//!
//! This intentionally rejects some formerly accepted, RFC-valid operations,
//! including insertion of existing deep values. An over-limit operation may report
//! this error before an invalid destination is checked. An identity move that
//! changes nothing retains its existing behavior. Ordinary `patch` rolls back
//! preceding changes; `patch_unsafe` retains preceding successful operations.
//!
//! Successful insertion adds an O(value nodes) depth-first preflight and O(depth)
//! auxiliary memory. In particular, moving a large value now also scans its subtree.
//! Applications accepting untrusted patches still need request, operation,
//! document-size and work budgets. This limit does not validate every preexisting
//! document branch, bound merge/diff, width/aggregate work/undo memory/OOM, or
//! guarantee safety on every caller-selected stack.
#![warn(missing_docs)]

use jsonptr::{index::Index, Pointer, PointerBuf};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt::{self, Display, Formatter};
use thiserror::Error;

// So users can instance `jsonptr::PointerBuf` and others without
// having to explicitly match our `jsonptr` version.
pub use jsonptr;

#[cfg(feature = "diff")]
mod diff;

#[cfg(feature = "diff")]
pub use self::diff::diff;

struct WriteAdapter<'a>(&'a mut dyn fmt::Write);

impl std::io::Write for WriteAdapter<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, std::io::Error> {
        let s = std::str::from_utf8(buf).unwrap();
        self.0
            .write_str(s)
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), std::io::Error> {
        Ok(())
    }
}

macro_rules! impl_display {
    ($name:ident) => {
        impl Display for $name {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                let alternate = f.alternate();
                if alternate {
                    serde_json::to_writer_pretty(WriteAdapter(f), self)
                        .map_err(|_| std::fmt::Error)?;
                } else {
                    serde_json::to_writer(WriteAdapter(f), self).map_err(|_| std::fmt::Error)?;
                }
                Ok(())
            }
        }
    };
}

/// Representation of JSON Patch (list of patch operations)
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Patch(pub Vec<PatchOperation>);

impl_display!(Patch);

impl std::ops::Deref for Patch {
    type Target = [PatchOperation];

    fn deref(&self) -> &[PatchOperation] {
        &self.0
    }
}

/// JSON Patch 'add' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AddOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
    /// Value to add to the target location.
    pub value: Value,
}

impl_display!(AddOperation);

/// JSON Patch 'remove' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RemoveOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
}

impl_display!(RemoveOperation);

/// JSON Patch 'replace' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ReplaceOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
    /// Value to replace with.
    pub value: Value,
}

impl_display!(ReplaceOperation);

/// JSON Patch 'move' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct MoveOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// to move value from.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub from: PointerBuf,
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
}

impl_display!(MoveOperation);

/// JSON Patch 'copy' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CopyOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// to copy value from.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub from: PointerBuf,
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
}

impl_display!(CopyOperation);

/// JSON Patch 'test' operation representation
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct TestOperation {
    /// JSON-Pointer value [RFC6901](https://tools.ietf.org/html/rfc6901) that references a location
    /// within the target document where the operation is performed.
    #[cfg_attr(feature = "schemars", schemars(schema_with = "String::json_schema"))]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub path: PointerBuf,
    /// Value to test against.
    pub value: Value,
}

impl_display!(TestOperation);

/// JSON Patch single patch operation
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "op")]
#[serde(rename_all = "lowercase")]
pub enum PatchOperation {
    /// 'add' operation
    Add(AddOperation),
    /// 'remove' operation
    Remove(RemoveOperation),
    /// 'replace' operation
    Replace(ReplaceOperation),
    /// 'move' operation
    Move(MoveOperation),
    /// 'copy' operation
    Copy(CopyOperation),
    /// 'test' operation
    Test(TestOperation),
}

impl_display!(PatchOperation);

impl PatchOperation {
    /// Returns a reference to the path the operation applies to.
    pub fn path(&self) -> &Pointer {
        match self {
            Self::Add(op) => &op.path,
            Self::Remove(op) => &op.path,
            Self::Replace(op) => &op.path,
            Self::Move(op) => &op.path,
            Self::Copy(op) => &op.path,
            Self::Test(op) => &op.path,
        }
    }
}

impl Default for PatchOperation {
    fn default() -> Self {
        PatchOperation::Test(TestOperation::default())
    }
}

/// This type represents all possible errors that can occur when applying JSON patch
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PatchErrorKind {
    /// `test` operation failed because values did not match.
    #[error("value did not match")]
    TestFailed,
    /// `from` JSON pointer in a `move` or a `copy` operation was incorrect.
    #[error("\"from\" path is invalid")]
    InvalidFromPointer,
    /// `path` JSON pointer is incorrect.
    #[error("path is invalid")]
    InvalidPointer,
    /// `move` operation failed because target is inside the `from` location.
    #[error("cannot move the value inside itself")]
    CannotMoveInsideItself,
    /// An inserted or moved value would exceed the maximum container depth of 128.
    #[error("value would exceed maximum container depth of {limit}")]
    DepthLimitExceeded {
        /// Maximum number of nested object or array containers.
        limit: usize,
    },
}

impl From<jsonptr::index::ParseIndexError> for PatchErrorKind {
    fn from(_: jsonptr::index::ParseIndexError) -> Self {
        Self::InvalidPointer
    }
}

impl From<jsonptr::index::OutOfBoundsError> for PatchErrorKind {
    fn from(_: jsonptr::index::OutOfBoundsError) -> Self {
        Self::InvalidPointer
    }
}

/// This type represents all possible errors that can occur when applying JSON patch
#[derive(Debug, Error)]
#[error("operation '/{operation}' failed at path '{path}': {kind}")]
#[non_exhaustive]
pub struct PatchError {
    /// Index of the operation that has failed.
    pub operation: usize,
    /// `path` of the operation.
    pub path: PointerBuf,
    /// Kind of the error.
    pub kind: PatchErrorKind,
}

fn translate_error(kind: PatchErrorKind, operation: usize, path: &Pointer) -> PatchError {
    PatchError {
        operation,
        path: path.to_owned(),
        kind,
    }
}

fn add(doc: &mut Value, path: &Pointer, value: Value) -> Result<Option<Value>, PatchErrorKind> {
    try_add(doc, path, value).map_err(|(err, _)| err)
}

/// Same as `add`, but gives the value back when it cannot be added.
fn try_add(
    doc: &mut Value,
    path: &Pointer,
    value: Value,
) -> Result<Option<Value>, (PatchErrorKind, Value)> {
    let Some((parent, last)) = path.split_back() else {
        // empty path, add is replace the value wholesale
        return Ok(Some(std::mem::replace(doc, value)));
    };

    let Some(parent) = doc.pointer_mut(parent.as_str()) else {
        return Err((PatchErrorKind::InvalidPointer, value));
    };

    match parent {
        Value::Object(obj) => Ok(obj.insert(last.decoded().into_owned(), value)),
        Value::Array(arr) => {
            let idx = last
                .to_index()
                .map_err(PatchErrorKind::from)
                .and_then(|idx| Ok(idx.for_len_incl(arr.len())?));
            match idx {
                Ok(idx) => {
                    arr.insert(idx, value);
                    Ok(None)
                }
                Err(err) => Err((err, value)),
            }
        }
        _ => Err((PatchErrorKind::InvalidPointer, value)),
    }
}

fn remove(doc: &mut Value, path: &Pointer, allow_last: bool) -> Result<Value, PatchErrorKind> {
    let Some((parent, last)) = path.split_back() else {
        return Err(PatchErrorKind::InvalidPointer);
    };
    let mut parent = doc
        .pointer_mut(parent.as_str())
        .ok_or(PatchErrorKind::InvalidPointer)?;

    match &mut parent {
        Value::Object(obj) => match obj.remove(last.decoded().as_ref()) {
            None => Err(PatchErrorKind::InvalidPointer),
            Some(val) => Ok(val),
        },
        // XXX: is this really correct? semantically it seems off, `-` refers to an empty position, not the last element
        Value::Array(arr) if allow_last && matches!(last.to_index(), Ok(Index::Next)) => {
            Ok(arr.pop().unwrap())
        }
        Value::Array(arr) => {
            let idx = last.to_index()?.for_len(arr.len())?;
            Ok(arr.remove(idx))
        }
        _ => Err(PatchErrorKind::InvalidPointer),
    }
}

fn replace(doc: &mut Value, path: &Pointer, value: Value) -> Result<Value, PatchErrorKind> {
    let target = doc
        .pointer_mut(path.as_str())
        .ok_or(PatchErrorKind::InvalidPointer)?;
    Ok(std::mem::replace(target, value))
}

fn mov(doc: &mut Value, from: &Pointer, path: &Pointer) -> Result<Option<Value>, PatchErrorKind> {
    // Check we are not moving inside own child
    if path.starts_with(from) && path.len() != from.len() {
        return Err(PatchErrorKind::CannotMoveInsideItself);
    }
    // Moving a value to where it already is changes nothing. Don't remove it, as `from` can be the
    // root, which can't be removed.
    if from == path {
        doc.pointer(from.as_str())
            .ok_or(PatchErrorKind::InvalidFromPointer)?;
        return Ok(None);
    }
    let source = doc
        .pointer(from.as_str())
        .ok_or(PatchErrorKind::InvalidFromPointer)?;
    check_depth(source, path)?;
    let val = remove(doc, from, false).map_err(|err| match err {
        PatchErrorKind::InvalidPointer => PatchErrorKind::InvalidFromPointer,
        err => err,
    })?;
    try_add(doc, path, val).map_err(|(err, val)| {
        // Put the value back, the undo stack doesn't know about a move that failed
        add(doc, from, val).expect("the value was just removed from `from`");
        err
    })
}

const MAX_VALUE_DEPTH: usize = 128;

enum ValueChildren<'a> {
    Array(std::slice::Iter<'a, Value>),
    Object(serde_json::map::Values<'a>),
}

impl<'a> Iterator for ValueChildren<'a> {
    type Item = &'a Value;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Array(values) => values.next(),
            Self::Object(values) => values.next(),
        }
    }
}

fn check_depth(source: &Value, path: &Pointer) -> Result<(), PatchErrorKind> {
    let path_depth = path.count();
    let exceeded = || PatchErrorKind::DepthLimitExceeded {
        limit: MAX_VALUE_DEPTH,
    };
    if path_depth > MAX_VALUE_DEPTH {
        return Err(exceeded());
    }

    // Keep one iterator per open container, rather than queuing all children.
    // This walk neither clones values nor recurses on the process stack.
    let mut stack = Vec::new();
    let mut next = Some(source);
    while let Some(value) = next {
        let children = match value {
            Value::Array(values) => Some(ValueChildren::Array(values.iter())),
            Value::Object(values) => Some(ValueChildren::Object(values.values())),
            _ => None,
        };
        if let Some(children) = children {
            if stack.len() >= MAX_VALUE_DEPTH - path_depth {
                return Err(exceeded());
            }
            stack.push(children);
        }
        next = loop {
            match stack.last_mut() {
                Some(children) => match children.next() {
                    Some(value) => break Some(value),
                    None => {
                        stack.pop();
                    }
                },
                None => break None,
            }
        };
    }
    Ok(())
}

fn copy(doc: &mut Value, from: &Pointer, path: &Pointer) -> Result<Option<Value>, PatchErrorKind> {
    let source = doc
        .pointer(from.as_str())
        .ok_or(PatchErrorKind::InvalidFromPointer)?;
    check_depth(source, path)?;
    let source = source.clone();
    add(doc, path, source)
}

fn u64_eq_f64(u: u64, f: f64) -> bool {
    // 2^64 is an exact power of two in IEEE-754 binary64; any finite integral f64 in [0.0, 2^64)
    // (including -0.0) converts to u64 via `as u64` without rounding or saturation.
    const TWO_POW_64: f64 = 18_446_744_073_709_551_616.0;
    f.is_finite() && f.fract() == 0.0 && (0.0..TWO_POW_64).contains(&f) && (f as u64) == u
}

fn i64_eq_f64(i: i64, f: f64) -> bool {
    // -2^63 (i64::MIN) and 2^63 are exact powers of two in IEEE-754 binary64; any finite integral
    // f64 in [-2^63, 2^63) converts to i64 via `as i64` without rounding or saturation.
    const MIN_I64_F64: f64 = -9_223_372_036_854_775_808.0;
    const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;
    f.is_finite() && f.fract() == 0.0 && (MIN_I64_F64..TWO_POW_63).contains(&f) && (f as i64) == i
}

fn numbers_equal(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    if a == b {
        return true;
    }
    if let (Some(u1), Some(u2)) = (a.as_u64(), b.as_u64()) {
        return u1 == u2;
    }
    if let (Some(i1), Some(i2)) = (a.as_i64(), b.as_i64()) {
        return i1 == i2;
    }
    // Non-negative i64 values also satisfy `as_u64()` and were handled above, so reaching here
    // with one `u64` and one `i64` means a non-negative `u64` (> i64::MAX) vs a negative `i64`.
    if (a.as_u64().is_some() && b.as_i64().is_some())
        || (a.as_i64().is_some() && b.as_u64().is_some())
    {
        return false;
    }
    if let (Some(u), Some(f)) = (a.as_u64(), b.as_f64()) {
        return u64_eq_f64(u, f);
    }
    if let (Some(f), Some(u)) = (a.as_f64(), b.as_u64()) {
        return u64_eq_f64(u, f);
    }
    if let (Some(i), Some(f)) = (a.as_i64(), b.as_f64()) {
        return i64_eq_f64(i, f);
    }
    if let (Some(f), Some(i)) = (a.as_f64(), b.as_i64()) {
        return i64_eq_f64(i, f);
    }
    match (a.as_f64(), b.as_f64()) {
        (Some(f1), Some(f2)) => f1 == f2,
        _ => false,
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => numbers_equal(a, b),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| values_equal(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| matches!(b.get(k), Some(bv) if values_equal(v, bv)))
        }
        _ => false,
    }
}

fn test(doc: &Value, path: &Pointer, expected: &Value) -> Result<(), PatchErrorKind> {
    let target = doc
        .pointer(path.as_str())
        .ok_or(PatchErrorKind::InvalidPointer)?;
    if values_equal(target, expected) {
        Ok(())
    } else {
        Err(PatchErrorKind::TestFailed)
    }
}

/// Patch provided JSON document (given as `serde_json::Value`) in-place. If any of the patch is
/// failed, all previous operations are reverted. In case of internal error resulting in panic,
/// document might be left in inconsistent state.
///
/// Inserted and moved values are rejected before cloning or source removal if destination token
/// depth plus value container nesting exceeds 128. Overall request/document/work sizes and every
/// preexisting document branch are not bounded here; see the crate-level value-depth limits.
///
/// # Example
/// Create and patch document:
///
/// ```rust
/// #[macro_use]
/// use json_patch::{Patch, patch};
/// use serde_json::{from_value, json};
///
/// # pub fn main() {
/// let mut doc = json!([
///     { "name": "Andrew" },
///     { "name": "Maxim" }
/// ]);
///
/// let p: Patch = from_value(json!([
///   { "op": "test", "path": "/0/name", "value": "Andrew" },
///   { "op": "add", "path": "/0/happy", "value": true }
/// ])).unwrap();
///
/// patch(&mut doc, &p).unwrap();
/// assert_eq!(doc, json!([
///   { "name": "Andrew", "happy": true },
///   { "name": "Maxim" }
/// ]));
///
/// # }
/// ```
pub fn patch(doc: &mut Value, patch: &[PatchOperation]) -> Result<(), PatchError> {
    let mut undo_stack = Vec::with_capacity(patch.len());
    if let Err(e) = apply_patches(doc, patch, Some(&mut undo_stack)) {
        if let Err(e) = undo_patches(doc, &undo_stack) {
            unreachable!("unable to undo applied patches: {e}")
        }
        return Err(e);
    }
    Ok(())
}

/// Patch provided JSON document (given as `serde_json::Value`) in-place. Different from [`patch`]
/// if any patch failed, the document is left in an inconsistent state. In case of internal error
/// resulting in panic, document might be left in inconsistent state.
///
/// The same 128-container inserted-value limit as [`patch`] applies; earlier successful operations
/// remain applied when a later operation is rejected.
///
/// # Example
/// Create and patch document:
///
/// ```rust
/// #[macro_use]
/// use json_patch::{Patch, patch_unsafe};
/// use serde_json::{from_value, json};
///
/// # pub fn main() {
/// let mut doc = json!([
///     { "name": "Andrew" },
///     { "name": "Maxim" }
/// ]);
///
/// let p: Patch = from_value(json!([
///   { "op": "test", "path": "/0/name", "value": "Andrew" },
///   { "op": "add", "path": "/0/happy", "value": true }
/// ])).unwrap();
///
/// patch_unsafe(&mut doc, &p).unwrap();
/// assert_eq!(doc, json!([
///   { "name": "Andrew", "happy": true },
///   { "name": "Maxim" }
/// ]));
///
/// # }
/// ```
pub fn patch_unsafe(doc: &mut Value, patch: &[PatchOperation]) -> Result<(), PatchError> {
    apply_patches(doc, patch, None)
}

/// Undoes operations performed by `apply_patches`. This is useful to recover the original document
/// in case of an error.
fn undo_patches(doc: &mut Value, undo_patches: &[PatchOperation]) -> Result<(), PatchError> {
    for (operation, patch) in undo_patches.iter().enumerate().rev() {
        match patch {
            PatchOperation::Add(op) => {
                add(doc, &op.path, op.value.clone())
                    .map_err(|e| translate_error(e, operation, &op.path))?;
            }
            PatchOperation::Remove(op) => {
                remove(doc, &op.path, true).map_err(|e| translate_error(e, operation, &op.path))?;
            }
            PatchOperation::Replace(op) => {
                replace(doc, &op.path, op.value.clone())
                    .map_err(|e| translate_error(e, operation, &op.path))?;
            }
            PatchOperation::Move(op) => {
                // Undoing a move into an ancestor moves the value back inside itself
                let val = remove(doc, &op.from, true)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                add(doc, &op.path, val).map_err(|e| translate_error(e, operation, &op.path))?;
            }
            PatchOperation::Copy(op) => {
                copy(doc, &op.from, &op.path)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
            }
            _ => unreachable!(),
        }
    }

    Ok(())
}

// Apply patches while tracking all the changes being made so they can be reverted back in case
// subsequent patches fail. The inverse of all state changes is recorded in the `undo_stack` which
// can be reapplied using `undo_patches` to get back to the original document.
fn apply_patches(
    doc: &mut Value,
    patches: &[PatchOperation],
    undo_stack: Option<&mut Vec<PatchOperation>>,
) -> Result<(), PatchError> {
    for (operation, patch) in patches.iter().enumerate() {
        match patch {
            PatchOperation::Add(ref op) => {
                check_depth(&op.value, &op.path)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                let prev = add(doc, &op.path, op.value.clone())
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                if let Some(&mut ref mut undo_stack) = undo_stack {
                    undo_stack.push(match prev {
                        None => PatchOperation::Remove(RemoveOperation {
                            path: op.path.clone(),
                        }),
                        Some(v) => PatchOperation::Add(AddOperation {
                            path: op.path.clone(),
                            value: v,
                        }),
                    })
                }
            }
            PatchOperation::Remove(ref op) => {
                let prev = remove(doc, &op.path, false)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                if let Some(&mut ref mut undo_stack) = undo_stack {
                    undo_stack.push(PatchOperation::Add(AddOperation {
                        path: op.path.clone(),
                        value: prev,
                    }))
                }
            }
            PatchOperation::Replace(ref op) => {
                check_depth(&op.value, &op.path)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                let prev = replace(doc, &op.path, op.value.clone())
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                if let Some(&mut ref mut undo_stack) = undo_stack {
                    undo_stack.push(PatchOperation::Replace(ReplaceOperation {
                        path: op.path.clone(),
                        value: prev,
                    }))
                }
            }
            PatchOperation::Move(ref op) => {
                let prev = mov(doc, &op.from, &op.path)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                if let Some(&mut ref mut undo_stack) = undo_stack {
                    match prev {
                        // `path` is only valid while the value is not at `from` (`from` may live
                        // inside `prev`, or may shift array indexes in `path`), so restore `prev`
                        // before re-adding the value
                        Some(prev) => {
                            let moved = doc
                                .pointer(op.path.as_str())
                                .cloned()
                                .expect("the moved value is at `path`");
                            undo_stack.push(PatchOperation::Add(AddOperation {
                                path: op.from.clone(),
                                value: moved,
                            }));
                            undo_stack.push(PatchOperation::Replace(ReplaceOperation {
                                path: op.path.clone(),
                                value: prev,
                            }));
                        }
                        // Nothing was moved
                        None if op.from == op.path => {}
                        None => {
                            undo_stack.push(PatchOperation::Move(MoveOperation {
                                from: op.path.clone(),
                                path: op.from.clone(),
                            }));
                        }
                    }
                }
            }
            PatchOperation::Copy(ref op) => {
                let prev = copy(doc, &op.from, &op.path)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
                if let Some(&mut ref mut undo_stack) = undo_stack {
                    undo_stack.push(match prev {
                        None => PatchOperation::Remove(RemoveOperation {
                            path: op.path.clone(),
                        }),
                        Some(v) => PatchOperation::Add(AddOperation {
                            path: op.path.clone(),
                            value: v,
                        }),
                    })
                }
            }
            PatchOperation::Test(ref op) => {
                test(doc, &op.path, &op.value)
                    .map_err(|e| translate_error(e, operation, &op.path))?;
            }
        }
    }

    Ok(())
}

/// Patch provided JSON document (given as `serde_json::Value`) in place with JSON Merge Patch
/// (RFC 7396).
///
/// # Example
/// Create and patch document:
///
/// ```rust
/// #[macro_use]
/// use json_patch::merge;
/// use serde_json::json;
///
/// # pub fn main() {
/// let mut doc = json!({
///   "title": "Goodbye!",
///   "author" : {
///     "givenName" : "John",
///     "familyName" : "Doe"
///   },
///   "tags":[ "example", "sample" ],
///   "content": "This will be unchanged"
/// });
///
/// let patch = json!({
///   "title": "Hello!",
///   "phoneNumber": "+01-123-456-7890",
///   "author": {
///     "familyName": null
///   },
///   "tags": [ "example" ]
/// });
///
/// merge(&mut doc, &patch);
/// assert_eq!(doc, json!({
///   "title": "Hello!",
///   "author" : {
///     "givenName" : "John"
///   },
///   "tags": [ "example" ],
///   "content": "This will be unchanged",
///   "phoneNumber": "+01-123-456-7890"
/// }));
/// # }
/// ```
pub fn merge(doc: &mut Value, patch: &Value) {
    if !patch.is_object() {
        *doc = patch.clone();
        return;
    }

    if !doc.is_object() {
        *doc = Value::Object(Map::new());
    }
    let map = doc.as_object_mut().unwrap();
    for (key, value) in patch.as_object().unwrap() {
        if value.is_null() {
            map.remove(key.as_str());
        } else {
            merge(map.entry(key.as_str()).or_insert(Value::Null), value);
        }
    }
}
