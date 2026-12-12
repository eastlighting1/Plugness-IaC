use iac_syntax::{
    Value, parse,
    surface_scalar::{Expected, SurfaceValue, coerce},
};
fn convert(
    source: &str,
    expected: Expected,
) -> Result<SurfaceValue, iac_syntax::surface_scalar::TypeError> {
    let parsed = parse(source.as_bytes());
    assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
    let Value::Scalar(value) = &parsed.documents[0].value else {
        panic!("scalar expected")
    };
    coerce(value, expected, "spec.value")
}
#[test]
fn yf_syn_10_preserves_amount_lexeme_and_core_normalizes_it() {
    let SurfaceValue::String(text) = convert("2.00", Expected::UsdAmount).unwrap() else {
        panic!()
    };
    assert_eq!(text, "2.00");
    assert_eq!(
        text.parse::<plugness_types::UsdAmount>()
            .unwrap()
            .to_string(),
        "2"
    );
    assert_eq!(
        convert("10", Expected::Integer).unwrap(),
        SurfaceValue::Integer(10)
    );
    assert_eq!(
        convert("on", Expected::String).unwrap(),
        SurfaceValue::String("on".into())
    );
}
#[test]
fn yf_syn_10_rejects_null_non_amount_floats_and_implicit_string_coercion() {
    for expected in [
        Expected::String,
        Expected::Integer,
        Expected::Boolean,
        Expected::UsdAmount,
    ] {
        let error = convert("null", expected).unwrap_err();
        assert_eq!(error.code, "PLG-3106");
        assert_eq!(error.hint, Some("omit the key"));
    }
    for source in ["10.5", ".inf", ".nan"] {
        assert_eq!(
            convert(source, Expected::Integer).unwrap_err().code,
            "PLG-3106"
        );
    }
    for source in [".inf", ".nan"] {
        assert!(convert(source, Expected::UsdAmount).is_err());
    }
    assert!(convert("10", Expected::String).is_err());
    assert!(convert("'true'", Expected::Boolean).is_err());
}

#[test]
fn yf_syn_10_finite_numeric_forms_keep_source_for_core_validation() {
    for source in ["0x10", "0o10", "2e2", ".5", "1.", "+2.00"] {
        assert_eq!(
            convert(source, Expected::UsdAmount).unwrap(),
            SurfaceValue::String(source.into())
        );
    }
}
