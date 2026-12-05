use proptest::prelude::*;
use sandhill_proto::{BLOB_KEY, escape_mime_value, unescape_mime_value};
use serde_json::{Value, json};

fn json_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        ".*".prop_map(Value::from),
    ]
    .prop_recursive(3, 24, 4, |value| {
        prop_oneof![
            prop::collection::vec(value.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map("[a-z_]{0,12}", value, 0..4)
                .prop_map(|fields| Value::Object(fields.into_iter().collect())),
        ]
    })
}

proptest! {
    #[test]
    fn reserved_mime_fields_round_trip_without_looking_like_storage(
        original in json_value(),
        collision in json_value(),
        data in json_value(),
    ) {
        let value = json!({
            BLOB_KEY: original,
            "sandhill_inline_mime_fields": collision,
            "data": data,
        });
        let mut encoded = value.clone();
        escape_mime_value(&mut encoded);
        prop_assert!(encoded.get(BLOB_KEY).is_none());
        prop_assert_eq!(&encoded["data"], &value["data"]);
        prop_assert_eq!(unescape_mime_value(&encoded), Some(value));
    }
}

#[test]
fn ordinary_json_and_genuine_blob_references_have_no_escape_fields() {
    let mut inline = json!({"gene": "TP53"});
    escape_mime_value(&mut inline);
    assert_eq!(inline, json!({"gene": "TP53"}));
    let reference = json!({BLOB_KEY: "0".repeat(64), "size": 3});
    assert_eq!(unescape_mime_value(&reference), None);
}
