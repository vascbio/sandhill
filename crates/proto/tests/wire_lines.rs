//! The protocol's lines (`docs/design/property-tests-plan.md`, section
//! 3.1): every message is one line of JSON, its numbers read back exactly,
//! and the reply's envelope keeps the shape every app version reads.

use proptest::prelude::*;
use sandhill_proto::{Call, CellRef, Event, Outcome, Request, ServerMessage};
use serde_json::{Map, Number, Value, json};

/// Text a kernel or a person can send: line breaks, carriage returns,
/// Unicode line separators, control characters, quotes and emoji.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            4 => any::<char>(),
            1 => prop::sample::select(vec![
                '\n', '\r', '\u{2028}', '\u{2029}', '\u{85}', '\0', '"', '\\', '\u{1F9EC}',
            ]),
        ],
        0..24,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

/// Any decimal JSON can hold: every finite `f64`, subnormals and extremes
/// included.
fn decimal() -> impl Strategy<Value = f64> {
    prop_oneof![
        any::<f64>().prop_filter("JSON holds only finite numbers", |x| x.is_finite()),
        prop::sample::select(vec![
            0.0,
            -0.0,
            f64::MIN_POSITIVE,
            f64::MAX,
            f64::MIN,
            f64::EPSILON,
            5e-324,
            0.1,
            1.0 / 3.0,
            9007199254740993.0,
        ]),
    ]
}

fn number() -> impl Strategy<Value = Value> {
    prop_oneof![
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        decimal().prop_map(|x| Value::Number(Number::from_f64(x).unwrap())),
    ]
}

/// Any JSON value a kernel's output or a reply can hold.
fn json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        number(),
        text().prop_map(Value::String),
    ];
    leaf.prop_recursive(4, 48, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
            prop::collection::vec((text(), inner), 0..6)
                .prop_map(|fields| Value::Object(fields.into_iter().collect::<Map<_, _>>())),
        ]
    })
}

fn event() -> impl Strategy<Value = Event> {
    (
        any::<i64>(),
        text(),
        prop::option::of(text()),
        text(),
        any::<i64>(),
        json_value(),
    )
        .prop_map(|(seq, session, run, msg_type, ts_ms, content)| Event {
            seq,
            session,
            run,
            msg_type,
            ts_ms,
            content,
        })
}

fn outcome() -> impl Strategy<Value = Outcome> {
    prop_oneof![
        json_value().prop_map(Outcome::Result),
        text().prop_map(Outcome::Error),
    ]
}

fn server_message() -> impl Strategy<Value = ServerMessage> {
    prop_oneof![
        (any::<u64>(), outcome()).prop_map(|(id, outcome)| ServerMessage::Response { id, outcome }),
        event().prop_map(|event| ServerMessage::Event { event }),
        (text(), json_value())
            .prop_map(|(lsp, message)| ServerMessage::LspMessage { lsp, message }),
    ]
}

fn request() -> impl Strategy<Value = Request> {
    (
        any::<u64>(),
        prop::option::of(text()),
        text(),
        text(),
        prop::option::of((text(), text())),
        any::<bool>(),
        (prop::option::of(text()), prop::option::of(text())),
        any::<Option<(u32, u32)>>(),
    )
        .prop_map(
            |(id, project, session, code, cell, quiet, (by, quarto_text), chunk_lines)| Request {
                id,
                project,
                call: Call::Execute {
                    session,
                    code,
                    cell: cell.map(|(file, cell_id)| CellRef { file, cell_id }),
                    quiet,
                    by,
                    quarto_text,
                    chunk_lines,
                },
            },
        )
}

/// What a reader of the stream gets back: the bytes up to the first line
/// break, as `BufReader::lines` hands them over.
fn first_line(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(bytes.len());
    &bytes[..end]
}

/// Equal, with every decimal equal to the bit (so -0.0 stays -0.0).
fn same_bits(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            x.as_i64() == y.as_i64()
                && x.as_u64() == y.as_u64()
                && x.as_f64().map(f64::to_bits) == y.as_f64().map(f64::to_bits)
                && x.is_f64() == y.is_f64()
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_bits(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(key, x)| y.get(key).is_some_and(|y| same_bits(x, y)))
        }
        _ => a == b,
    }
}

proptest! {
    /// Every message is exactly one line of JSON
    /// (`daemon/src/server/connections.rs` `write_loop`,
    /// `proto/src/client.rs` `call`, `read_loop`): whatever its text holds,
    /// the written line has no line break of its own, and the reader's one
    /// line gives the message back.
    #[test]
    fn every_message_is_exactly_one_line_of_json(
        message in server_message(),
        request in request(),
    ) {
        let mut line = serde_json::to_vec(&message).unwrap();
        prop_assert!(!line.contains(&b'\n'));
        line.push(b'\n');
        let read: ServerMessage = serde_json::from_slice(first_line(&line)).unwrap();
        prop_assert_eq!(read, message);

        let mut line = serde_json::to_vec(&request).unwrap();
        prop_assert!(!line.contains(&b'\n'));
        line.push(b'\n');
        let read: Request = serde_json::from_slice(first_line(&line)).unwrap();
        prop_assert_eq!(read, request);
    }

    /// Numbers read back exactly: request ids, event positions and times,
    /// and every decimal in an output, thanks to serde_json's
    /// `float_roundtrip` (the root `Cargo.toml`).
    #[test]
    fn numbers_read_back_exactly(
        id in any::<u64>(),
        seq in any::<i64>(),
        ts_ms in any::<i64>(),
        numbers in prop::collection::vec(number(), 0..12),
    ) {
        let content = json!({ "data": { "text/plain": "TP53", "values": numbers } });
        let message = ServerMessage::Event {
            event: Event {
                seq,
                session: "TP53-session".into(),
                run: None,
                msg_type: "display_data".into(),
                ts_ms,
                content: content.clone(),
            },
        };
        let line = serde_json::to_vec(&message).unwrap();
        let ServerMessage::Event { event } = serde_json::from_slice(&line).unwrap() else {
            panic!("an event read back as another message");
        };
        prop_assert_eq!(event.seq, seq);
        prop_assert_eq!(event.ts_ms, ts_ms);
        prop_assert!(same_bits(&event.content, &content), "{} became {}", content, event.content);

        let reply = ServerMessage::Response { id, outcome: Outcome::Result(content.clone()) };
        let line = serde_json::to_vec(&reply).unwrap();
        let ServerMessage::Response { id: read_id, outcome: Outcome::Result(read) } =
            serde_json::from_slice(&line).unwrap()
        else {
            panic!("a reply read back as another message");
        };
        prop_assert_eq!(read_id, id);
        prop_assert!(same_bits(&read, &content), "{} became {}", content, read);
    }

    /// The reply's envelope reads in every app version
    /// (`proto/src/lib.rs` `ServerMessage::Response`): an app skips a line
    /// it can't read, so a changed envelope would leave its call waiting.
    /// The envelope is written in the one shape apps read, and that shape
    /// reads back, also with fields a newer daemon may add beside it.
    #[test]
    fn the_reply_envelope_keeps_the_shape_every_app_reads(
        id in any::<u64>(),
        outcome in outcome(),
        extra in prop::collection::vec(
            ("[a-z_]{1,12}".prop_filter("not an envelope field", |key| {
                !["type", "id", "result", "error"].contains(&key.as_str())
            }), json_value()),
            0..3,
        ),
    ) {
        let shape = match &outcome {
            Outcome::Result(value) => json!({ "type": "response", "id": id, "result": value }),
            Outcome::Error(message) => json!({ "type": "response", "id": id, "error": message }),
        };
        let message = ServerMessage::Response { id, outcome: outcome.clone() };
        prop_assert_eq!(serde_json::to_value(&message).unwrap(), shape.clone());

        let mut newer = shape;
        for (key, value) in extra {
            newer[key] = value;
        }
        let read: ServerMessage = serde_json::from_value(newer).unwrap();
        prop_assert_eq!(read, message);
    }
}

/// A message with every field that is written only when set, beside the
/// same message without them: what an older app or daemon writes.
fn full_and_older() -> impl Strategy<Value = (Value, Value)> {
    let request = |project: Option<String>, call: Call| {
        serde_json::to_value(Request {
            id: 53,
            project,
            call,
        })
        .unwrap()
    };
    prop_oneof![
        (text(), text(), text(), (text(), text()), (text(), text())).prop_map(
            move |(project, session, code, (file, cell_id), (by, quarto_text))| {
                let full = request(
                    Some(project),
                    Call::Execute {
                        session: session.clone(),
                        code: code.clone(),
                        cell: Some(CellRef { file, cell_id }),
                        quiet: true,
                        by: Some(by),
                        quarto_text: Some(quarto_text),
                        chunk_lines: Some((0, 3)),
                    },
                );
                let older = request(
                    None,
                    Call::Execute {
                        session,
                        code,
                        cell: None,
                        quiet: false,
                        by: None,
                        quarto_text: None,
                        chunk_lines: None,
                    },
                );
                (full, older)
            }
        ),
        (text(), text(), text(), text()).prop_map(move |(kernel, cwd, project, window)| {
            let full = request(
                Some(window),
                Call::StartSession {
                    kernel: kernel.clone(),
                    cwd: Some(cwd),
                    project: Some(project),
                },
            );
            let older = request(
                None,
                Call::StartSession {
                    kernel,
                    cwd: None,
                    project: None,
                },
            );
            (full, older)
        }),
        (text(), any::<i64>()).prop_map(move |(session, since_seq)| {
            let full = request(
                None,
                Call::Subscribe {
                    session: session.clone(),
                    since_seq: Some(since_seq),
                },
            );
            let older = request(
                None,
                Call::Subscribe {
                    session,
                    since_seq: None,
                },
            );
            (full, older)
        }),
        (text(), text()).prop_map(move |(path, agent)| {
            let full = request(
                None,
                Call::GitWriteMessage {
                    path: path.clone(),
                    agent: Some(agent),
                },
            );
            let older = request(None, Call::GitWriteMessage { path, agent: None });
            (full, older)
        }),
        (event(), text()).prop_map(|(event, run)| {
            let full = serde_json::to_value(ServerMessage::Event {
                event: Event {
                    run: Some(run),
                    ..event.clone()
                },
            })
            .unwrap();
            let older = serde_json::to_value(ServerMessage::Event {
                event: Event { run: None, ..event },
            })
            .unwrap();
            (full, older)
        }),
    ]
}

/// The places (a key, or a key inside `params` or `event`) that `full`
/// holds and `older` leaves out.
fn later_fields(full: &Value, older: &Value) -> Vec<(Option<&'static str>, String)> {
    let mut fields = Vec::new();
    for (key, value) in full.as_object().unwrap() {
        match older.get(key) {
            None => fields.push((None, key.clone())),
            Some(inner) if value.is_object() && (key == "params" || key == "event") => {
                let parent = if key == "params" { "params" } else { "event" };
                for inner_key in value.as_object().unwrap().keys() {
                    if inner.get(inner_key).is_none() {
                        fields.push((Some(parent), inner_key.clone()));
                    }
                }
            }
            Some(_) => {}
        }
    }
    fields
}

proptest! {
    /// Fields added later are optional (`proto/src/lib.rs`: `Request`'s
    /// `project`, `GitWriteMessage`'s `agent` and the like), so older apps
    /// and daemons still read the messages: leaving out any mix of the
    /// fields a writer adds only when set still reads, as the same message
    /// written again.
    #[test]
    fn fields_added_later_are_optional(
        (full, older) in full_and_older(),
        mask in any::<u16>(),
    ) {
        let fields = later_fields(&full, &older);
        prop_assert!(!fields.is_empty());
        let mut sent = full.clone();
        for (i, (parent, key)) in fields.iter().enumerate() {
            if mask & (1 << i) != 0 {
                let object = match parent {
                    Some(parent) => &mut sent[*parent],
                    None => &mut sent,
                };
                object.as_object_mut().unwrap().remove(key);
            }
        }
        let read_again = if sent.get("type").is_some() {
            serde_json::to_value(serde_json::from_value::<ServerMessage>(sent.clone()).unwrap())
        } else {
            serde_json::to_value(serde_json::from_value::<Request>(sent.clone()).unwrap())
        }
        .unwrap();
        prop_assert_eq!(read_again, sent);
    }
}
