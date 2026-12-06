//! The daemon's replies are clean apart from whole lines of noise, which
//! are skipped (`docs/design/property-tests-plan.md`, section 3.5;
//! `proto/src/client.rs` `read_loop`): over `ssh host sandhilld attach`, a
//! server's startup files can print before and between the replies, and
//! every call still gets its own reply.

use proptest::prelude::*;
use sandhill_proto::client::Client;
use sandhill_proto::{Call, Outcome, Request, ServerMessage};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// A whole line a login shell or a newer daemon can print: a greeting, a
/// title escape, blank space, broken or unknown JSON. Never a reply.
fn noise() -> impl Strategy<Value = String> {
    prop_oneof![
        "[^\n]{0,40}",
        Just(String::new()),
        Just("   \t".to_string()),
        Just("\u{1b}]0;TP53 analysis\u{7}Welcome to the cluster".to_string()),
        Just("Last login: Fri Dec  4 09:15:02 2026 from 10.0.0.53\r".to_string()),
        Just("{\"type\":\"response\",\"id\":".to_string()),
        Just("{\"type\":\"progress\",\"gene\":\"GAPDH\"}".to_string()),
        Just("[1, 2, 3]".to_string()),
    ]
    .prop_filter("a reply, not noise", |line| {
        serde_json::from_str::<ServerMessage>(line).is_err()
    })
}

fn reply() -> impl Strategy<Value = Outcome> {
    prop_oneof![
        "[A-Z0-9]{1,8}".prop_map(|gene| Outcome::Result(json!({ "gene": gene }))),
        "[a-z ]{0,20}".prop_map(Outcome::Error),
    ]
}

proptest! {
    #[test]
    fn noise_lines_around_replies_are_skipped(
        calls in prop::collection::vec(
            (prop::collection::vec(noise(), 0..4), reply()),
            1..5,
        ),
        after in prop::collection::vec(noise(), 0..3),
    ) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (app, daemon) = tokio::io::duplex(1 << 16);
            let (reader, writer) = tokio::io::split(app);
            let client = Client::new(reader, writer);
            let (daemon_reader, mut daemon_writer) = tokio::io::split(daemon);
            let script = calls.clone();
            let after = after.clone();
            let server = tokio::spawn(async move {
                let mut requests = BufReader::new(daemon_reader).lines();
                for (noise, outcome) in script {
                    let line = requests.next_line().await.unwrap().unwrap();
                    let request: Request = serde_json::from_str(&line).unwrap();
                    let mut text = String::new();
                    for line in noise {
                        text.push_str(&line);
                        text.push('\n');
                    }
                    let reply = ServerMessage::Response { id: request.id, outcome };
                    text.push_str(&serde_json::to_string(&reply).unwrap());
                    text.push('\n');
                    for line in &after {
                        text.push_str(line);
                        text.push('\n');
                    }
                    daemon_writer.write_all(text.as_bytes()).await.unwrap();
                }
                daemon_writer
            });
            for (_, outcome) in &calls {
                let got = client
                    .call::<Value>(Call::Unsubscribe { session: "TP53".into() })
                    .await;
                match outcome {
                    Outcome::Result(value) => prop_assert_eq!(got.unwrap(), value.clone()),
                    Outcome::Error(message) => {
                        let error = got.unwrap_err().to_string();
                        prop_assert!(error.contains(message.as_str()), "{} for {}", error, message);
                    }
                }
            }
            drop(server.await.unwrap());
            Ok(())
        })?;
    }
}
