mod form;
mod loopback;

use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};
use sandhill_proto::{
    CONNECTOR_SIGN_IN, Call, ConnectorAdd, ConnectorInfo, ConnectorList, ConnectorSignIn,
    ConnectorSpec, SignInTarget, SuggestedConnector,
};
use serde_json::Value;

use super::{Device, button, caption, column, error, inline_confirm, muted, primary, row};
use crate::{
    look,
    welcome::{host_label, widgets},
};

#[derive(Clone, PartialEq)]
enum Card {
    Web,
    Command,
    Suggested(Box<SuggestedConnector>),
    CopyKey {
        destination: String,
        add: Box<ConnectorAdd>,
    },
    Busy(String),
}

#[derive(Clone)]
struct Connectors {
    device: Device,
    list: Signal<Option<ConnectorList>>,
    card: Signal<Option<Card>>,
    problem: Signal<Option<String>>,
    remove: Signal<Option<String>>,
    expanded: Signal<Option<String>>,
    form: Form,
    serial: Signal<u64>,
}

#[derive(Clone, Copy)]
struct Form {
    title: Signal<String>,
    url: Signal<String>,
    header: Signal<String>,
    secret: Signal<String>,
    client_id: Signal<String>,
    command: Signal<String>,
    environment: Signal<String>,
}

impl Form {
    fn new() -> Self {
        Self {
            title: signal(String::new()),
            url: signal(String::new()),
            header: signal(String::new()),
            secret: signal(String::new()),
            client_id: signal(String::new()),
            command: signal(String::new()),
            environment: signal(String::new()),
        }
    }

    fn clear(&self) {
        for field in [
            self.title,
            self.url,
            self.header,
            self.secret,
            self.client_id,
            self.command,
            self.environment,
        ] {
            field.set(String::new());
        }
    }

    fn values(&self, command: bool) -> anyhow::Result<ConnectorAdd> {
        let title = self.title.get_untracked().trim().to_owned();
        anyhow::ensure!(!title.is_empty(), "Enter a connector name.");
        let (spec, secret, client_id) = if command {
            let mut words = form::split_command(&self.command.get_untracked())?.into_iter();
            let command = words
                .next()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("Enter a command."))?;
            (
                ConnectorSpec::Command {
                    command,
                    args: words.collect(),
                    env: form::environment(&self.environment.get_untracked())?,
                },
                None,
                None,
            )
        } else {
            let url = self.url.get_untracked().trim().to_owned();
            anyhow::ensure!(!url.is_empty(), "Enter the connector’s web address.");
            let header = self.header.get_untracked().trim().to_owned();
            let secret = self.secret.get_untracked();
            let client_id = self.client_id.get_untracked().trim().to_owned();
            let header = (!header.is_empty()).then_some(header);
            let secret = (header.is_some() && !secret.is_empty()).then_some(secret);
            (
                ConnectorSpec::Http { url, header },
                secret,
                (!client_id.is_empty()).then_some(client_id),
            )
        };
        Ok(ConnectorAdd::Custom {
            title,
            spec,
            secret,
            client_id,
        })
    }
}

pub(super) fn page(device: Device) -> AnyElement {
    let state = Connectors {
        device,
        list: signal(None),
        card: signal(None),
        problem: signal(None),
        remove: signal(None),
        expanded: signal(None),
        form: Form::new(),
        serial: signal(0),
    };
    state.load();
    let dialog_state = state.clone();
    column()
        .test_id("welcome-connectors-page")
        .child(dynamic(move || content(&state)))
        .child(dynamic(move || dialog(&dialog_state)))
        .into_element()
}

impl Connectors {
    fn load(&self) {
        let result = self
            .device
            .daemon
            .call::<ConnectorList>(Call::ListConnectors);
        let s = self.clone();
        self.device.task(async move {
            match result.await {
                Ok(list) => s.list.set(Some(list)),
                Err(err) => s
                    .problem
                    .set(Some(format!("Could not read connectors: {err:#}"))),
            }
        });
    }

    fn begin(&self, text: &str) -> u64 {
        let n = self.serial.get_untracked() + 1;
        self.serial.set(n);
        self.problem.set(None);
        self.card.set(Some(Card::Busy(text.into())));
        n
    }

    fn close(&self) {
        self.serial.update(|n| *n += 1);
        self.card.set(None);
        self.form.clear();
    }

    fn finish(&self, serial: u64, result: anyhow::Result<()>, target: Option<String>) {
        if self.serial.get_untracked() != serial {
            return;
        }
        self.close();
        match result {
            Ok(_) => {
                self.load();
                if let Some(host) = target {
                    self.device.w.selected_host.set(host);
                }
            }
            Err(err) => self.problem.set(Some(format!("{err:#}"))),
        }
    }

    fn add(&self, add: ConnectorAdd, sign_in: bool) {
        let serial = self.begin(if sign_in {
            "Opening browser for sign-in…"
        } else {
            "Connecting…"
        });
        let s = self.clone();
        let daemon = self.device.daemon.clone();
        self.device.task(async move {
            let target = SignInTarget::Add { add: add.clone() };
            let result = if sign_in {
                s.sign_in(serial, target).await
            } else {
                match daemon
                    .call::<ConnectorInfo>(Call::AddConnector { add })
                    .await
                {
                    Ok(_) => Ok(()),
                    Err(err) if format!("{err:#}").contains(CONNECTOR_SIGN_IN) => {
                        s.sign_in(serial, target).await
                    }
                    Err(err) => Err(err),
                }
            };
            s.finish(serial, result, None);
        });
    }

    async fn sign_in(&self, serial: u64, target: SignInTarget) -> anyhow::Result<()> {
        let (loopback, mut callback) = loopback::Loopback::bind()?;
        let session = self
            .device
            .daemon
            .call::<ConnectorSignIn>(Call::BeginConnectorSignIn {
                target,
                redirect_uri: loopback.redirect_uri.clone(),
            })
            .await?;
        if self.serial.get_untracked() != serial {
            return Ok(());
        }
        loopback.expect(session.state, session.service.clone())?;
        self.card.set(Some(Card::Busy(format!(
            "Finish signing in to {} in your browser.",
            session.service
        ))));
        anyhow::ensure!(
            open_url(session.authorize_url).await,
            "Could not open the sign-in page."
        );
        let received = loop {
            match callback.try_recv() {
                Ok(received) => break received?,
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                    if self.serial.get_untracked() != serial {
                        return Ok(());
                    }
                    timer(std::time::Duration::from_millis(150)).await;
                }
                Err(err) => return Err(err.into()),
            }
        };
        self.device
            .daemon
            .call::<ConnectorInfo>(Call::FinishConnectorSignIn {
                state: received.state,
                code: received.code,
                error: received.error,
            })
            .await?;
        Ok(())
    }

    fn sign_in_existing(&self, name: String) {
        let serial = self.begin("Opening browser for sign-in…");
        let this = self.clone();
        self.device.task(async move {
            let result = this.sign_in(serial, SignInTarget::Existing { name }).await;
            this.finish(serial, result, None);
        });
    }

    fn copy(&self, name: String, target: String) {
        let serial = self.begin("Reading connector…");
        let export = self
            .device
            .daemon
            .call::<ConnectorAdd>(Call::ExportConnector { name });
        let this = self.clone();
        self.device.task(async move {
            let result = export.await;
            if this.serial.get_untracked() != serial {
                return;
            }
            match result {
                Ok(
                    add @ ConnectorAdd::Custom {
                        spec:
                            ConnectorSpec::Http {
                                header: Some(_), ..
                            },
                        ..
                    },
                ) => {
                    this.form.secret.set(String::new());
                    this.card.set(Some(Card::CopyKey {
                        destination: target,
                        add: Box::new(add),
                    }));
                }
                Ok(add) => this.add_to_device(target, add),
                Err(error) => this.finish(serial, Err(error), None),
            }
        });
    }

    fn add_to_device(&self, target: String, add: ConnectorAdd) {
        let serial = self.begin("Copying connector…");
        let Some(daemon) = self.device.w.daemon(&target) else {
            self.finish(
                serial,
                Err(anyhow::anyhow!("The other device disconnected.")),
                None,
            );
            return;
        };
        let done = daemon.call::<ConnectorInfo>(Call::AddConnector { add });
        let state = self.clone();
        self.device.task(async move {
            state.finish(serial, done.await.map(|_| ()), Some(target));
        });
    }

    fn change(&self, call: Call) {
        let done = self.device.daemon.call_in_order::<Value>(call);
        let s = self.clone();
        self.problem.set(None);
        self.device.task(async move {
            match done.await {
                Ok(_) => {
                    s.remove.set(None);
                    s.load();
                }
                Err(err) => s.problem.set(Some(format!("{err:#}"))),
            }
        });
    }
}

fn content(s: &Connectors) -> View {
    let web = s.clone();
    let command = s.clone();
    let mut contents = column().child(
        row()
            .flex_wrap()
            .child(button("Add Web Address…", move || {
                web.close();
                web.card.set(Some(Card::Web));
            }))
            .child(button("Add Command…", move || {
                command.close();
                command.card.set(Some(Card::Command));
            })),
    );
    if let Some(problem) = s.problem.get() {
        contents = contents.child(error(problem));
    }
    let Some(list) = s.list.get() else {
        return contents.child(muted("Reading…"));
    };
    let mut added = super::card().child(caption("Added"));
    if list.added.is_empty() {
        added = added.child(muted("No connectors added. Add one from Suggested below."));
    }
    for item in list.added {
        added = added.child(connector(s, &item));
    }
    let mut suggested = super::card().child(caption("Suggested"));
    for item in list.suggested {
        let display = column()
            .flex_1()
            .gap(px(look::GAP_2))
            .child(caption(&item.title))
            .child(muted(&item.description));
        let state = s.clone();
        let sign_in = item.sign_in;
        let already = item.added;
        suggested = suggested.child(row().child(display).child(if already {
            muted("Added").into_element()
        } else {
            button(if sign_in { "Sign In…" } else { "Add…" }, move || {
                state
                    .card
                    .set(Some(Card::Suggested(Box::new(item.clone()))))
            })
            .into_element()
        }));
    }
    contents.child(added).child(suggested)
}

fn connector(s: &Connectors, item: &ConnectorInfo) -> View {
    let name = item.name.clone();
    if s.remove.get().as_deref() == Some(&name) {
        let state = s.clone();
        let remove = s.remove;
        return inline_confirm(
            format!("Remove {}?", item.title),
            "Remove",
            move || remove.set(None),
            move || state.change(Call::RemoveConnector { name: name.clone() }),
        );
    }
    let endpoint = match &item.spec {
        ConnectorSpec::Http { url, .. } => url.clone(),
        ConnectorSpec::Command { command, args, .. } => std::iter::once(command.as_str())
            .chain(args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" "),
    };
    let toggle = s.clone();
    let menu = s.clone();
    let test = s.clone();
    let test_name = name.clone();
    let sign = s.clone();
    let sign_name = name.clone();
    let show = s.expanded;
    let show_name = name.clone();
    let expanded = show.get().as_ref() == Some(&name);
    let sign_in = item.sign_in;
    let may_copy = !sign_in;
    let need_sign_in = sign_in
        && item
            .error
            .as_deref()
            .is_some_and(|error| error.starts_with(CONNECTOR_SIGN_IN));
    let mut controls = row()
        .flex_wrap()
        .child(button(
            if expanded { "Hide Tools" } else { "Show Tools" },
            move || {
                show.set(
                    (show.get_untracked().as_ref() != Some(&show_name)).then(|| show_name.clone()),
                );
            },
        ))
        .child(button("Test", move || {
            test.change(Call::TestConnector {
                name: test_name.clone(),
            })
        }));
    if need_sign_in {
        controls = controls.child(
            button("Sign In…", move || {
                sign.sign_in_existing(sign_name.clone())
            })
            // The pointing hand: it opens the sign-in page in the
            // browser (Juanjose, 2026-12-08, Q962).
            .cursor_pointer(),
        );
    }
    controls = controls
        .child(widgets::switch(item.enabled, true, &item.title, {
            let name = name.clone();
            move |enabled| {
                toggle.change(Call::SetConnectorEnabled {
                    name: name.clone(),
                    enabled,
                })
            }
        }))
        .child(
            widgets::icon_button("more", false)
                .label("Connector actions")
                .on_press(move || {
                    let mut choices = Vec::new();
                    if may_copy {
                        for (target, _) in menu.device.targets() {
                            let s = menu.clone();
                            let name = name.clone();
                            choices.push(
                                MenuItem::new(format!("Copy to {}…", host_label(&target)))
                                    .on_select(move || s.copy(name.clone(), target.clone())),
                            );
                        }
                    }
                    if sign_in {
                        let s = menu.clone();
                        let name = name.clone();
                        choices.push(
                            MenuItem::new("Sign In Again…")
                                .on_select(move || s.sign_in_existing(name.clone())),
                        );
                    }
                    let remove = menu.remove;
                    let name = name.clone();
                    choices.push(
                        MenuItem::new("Remove…").on_select(move || remove.set(Some(name.clone()))),
                    );
                    drop(popup_menu(choices));
                }),
        );
    let mut block = column().child(
        row()
            .flex_wrap()
            .child(
                column()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_2))
                    .child(caption(&item.title))
                    .child(muted(endpoint))
                    .child(muted(&item.description)),
            )
            .child(controls),
    );
    if let Some(problem) = &item.error {
        block = block.child(error(problem.clone()));
    }
    if expanded {
        for tool in &item.tools {
            block = block.child(
                column()
                    .gap(px(look::GAP_2))
                    .child(caption(&tool.name))
                    .child(muted(&tool.description)),
            );
        }
        if item.tools.is_empty() {
            block = block.child(muted("No tools reported."));
        }
    }
    block
}

fn dialog(s: &Connectors) -> Option<AnyElement> {
    let card = s.card.get()?;
    let close = {
        let s = s.clone();
        move || s.close()
    };
    let mut content = match card {
        Card::Busy(text) => column()
            .child(widgets::dialog_title(text))
            .child(button("Close", close.clone())),
        Card::Suggested(item) => {
            let item = *item;
            let available = item.needs.is_none();
            let s = s.clone();
            let label = if item.sign_in { "Sign In" } else { "Add" };
            let opens_browser = item.sign_in;
            let mut details = column()
                .child(widgets::dialog_title(item.title))
                .child(muted(item.description))
                .child(muted(format!("{} · {}", item.by, item.licence)))
                .child(muted(item.action));
            if let Some(needs) = &item.needs {
                details = details.child(error(format!("Requires {needs}.")));
            }
            let terms = item.terms.clone();
            if !terms.is_empty() {
                details = details.child(
                    button("Terms of use", move || {
                        drop(open_url(terms.clone()));
                    })
                    // The pointing hand: it opens a web page (Juanjose, 2026-12-08, Q962).
                    .cursor_pointer(),
                );
            }
            details.child(
                row()
                    .child(button("Cancel", close.clone()))
                    .child(widgets::enabled(
                        primary(label, move || {
                            s.add(
                                ConnectorAdd::Suggested {
                                    id: item.id.clone(),
                                },
                                item.sign_in,
                            )
                        })
                        // The pointing hand when it opens the sign-in
                        // page in the browser (Q962).
                        .when(opens_browser, |b| b.cursor_pointer()),
                        available,
                    )),
            )
        }
        Card::CopyKey { destination, add } => {
            let label = format!("Copy connector to {}", host_label(&destination));
            let secret = s.form.secret;
            let state = s.clone();
            column()
                .child(widgets::dialog_title(label))
                .child(muted("Enter the key to use on the other device."))
                .child(widgets::field(secret, "Header value").masked(true))
                .child(row().child(button("Cancel", close.clone())).child(primary(
                    "Copy",
                    move || {
                        let key = secret.get_untracked();
                        if key.is_empty() {
                            state.problem.set(Some("Enter the connector’s key.".into()));
                            return;
                        }
                        let mut add = *add.clone();
                        if let ConnectorAdd::Custom { secret, .. } = &mut add {
                            *secret = Some(key);
                        }
                        state.add_to_device(destination.clone(), add);
                    },
                )))
        }
        Card::Web | Card::Command => {
            let command = card == Card::Command;
            let form = s.form;
            let mut body = column()
                .child(widgets::dialog_title(if command {
                    "Add a Command Connector"
                } else {
                    "Add a Web Connector"
                }))
                .child(widgets::field(form.title, "Name"));
            if command {
                body = body
                    .child(widgets::field(form.command, "Command and arguments"))
                    .child(widgets::field(form.environment, "Environment (KEY=value)"))
                    .child(muted(format!(
                        "Sandhill will run this program on {}.",
                        host_label(&s.device.host)
                    )));
            } else {
                body = body
                    .child(widgets::field(form.url, "https://…/mcp"))
                    .child(widgets::field(form.header, "Header (optional)"))
                    .child(widgets::field(form.secret, "Header value (optional)").masked(true))
                    .child(widgets::field(form.client_id, "Client ID (optional)"));
            }
            let state = s.clone();
            body.child(row().child(button("Cancel", close.clone())).child(primary(
                "Connect",
                move || match form.values(command) {
                    Ok(add) => state.add(add, false),
                    Err(err) => state.problem.set(Some(format!("{err:#}"))),
                },
            )))
        }
    };
    if let Some(problem) = s.problem.get() {
        content = content.child(error(problem));
    }
    Some(widgets::dialog_of_width(content, 540.0, close))
}
