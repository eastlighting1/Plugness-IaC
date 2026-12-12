//! YF-SYN-10 scalar boundary reusable by C3. Resource-field selection, reference
//! validation and UsdAmount range/precision normalization remain C3/core duties.
use crate::{Scalar, ScalarKind};

#[derive(Clone, Copy, Debug)]
pub enum Expected {
    String,
    Integer,
    Boolean,
    UsdAmount,
}
impl Expected {
    fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
            Self::UsdAmount => "UsdAmount",
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum SurfaceValue {
    String(String),
    Integer(i64),
    Boolean(bool),
}
#[derive(Debug, PartialEq, Eq)]
pub struct TypeError {
    pub code: &'static str,
    pub key_path: String,
    pub message: String,
    pub hint: Option<&'static str>,
}
fn finite_number(text: &str) -> bool {
    // The parser has already classified the lexeme. Preserve finite numeric
    // source text; amount grammar, range and precision belong to the core.
    let unsigned = text.trim_start_matches(['+', '-']);
    !unsigned.eq_ignore_ascii_case(".inf") && !unsigned.eq_ignore_ascii_case(".nan")
}
pub fn coerce(
    value: &Scalar,
    expected: Expected,
    key_path: &str,
) -> Result<SurfaceValue, TypeError> {
    match (&value.kind, expected) {
        (ScalarKind::String, Expected::String | Expected::UsdAmount) => {
            return Ok(SurfaceValue::String(value.text.clone()));
        }
        (ScalarKind::Integer(number), Expected::Integer) => {
            return Ok(SurfaceValue::Integer(*number));
        }
        (ScalarKind::Boolean(value), Expected::Boolean) => {
            return Ok(SurfaceValue::Boolean(*value));
        }
        (ScalarKind::Integer(_) | ScalarKind::Float, Expected::UsdAmount)
            if finite_number(&value.text) =>
        {
            return Ok(SurfaceValue::String(value.text.clone()));
        }
        _ => {}
    }
    let actual = match value.kind {
        ScalarKind::String => "string",
        ScalarKind::Null => "null",
        ScalarKind::Integer(_) => "integer",
        ScalarKind::Boolean(_) => "boolean",
        ScalarKind::Float => "float",
    };
    Err(TypeError {
        code: "PLG-3106",
        key_path: key_path.into(),
        message: format!(
            "{key_path} must be of type {}, found {actual}",
            expected.name()
        ),
        hint: (actual == "null").then_some("omit the key"),
    })
}
