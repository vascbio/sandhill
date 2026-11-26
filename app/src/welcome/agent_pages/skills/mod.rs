mod upload;

use nsh_core::{
    element::desktop::{MenuItem, popup_menu},
    prelude::*,
};
use sandhill_proto::{
    Call, SkillExport, SkillFetch, SkillInfo, SkillList, SkillPreview, SkillSource,
};
use serde_json::Value;

use super::{Device, button, caption, column, error, inline_confirm, muted, primary, row};
use crate::{
    look,
    welcome::{host_label, widgets},
};

#[derive(Clone, PartialEq)]
enum Card {
    Git,
    Busy(String),
    Review(SkillPreview),
}

#[derive(Clone)]
struct Skills {
    device: Device,
    list: Signal<Option<SkillList>>,
    card: Signal<Option<Card>>,
    problem: Signal<Option<String>>,
    remove: Signal<Option<String>>,
    url: Signal<String>,
    picks: Signal<Vec<String>>,
    destination: Signal<Option<String>>,
    serial: Signal<u64>,
}

pub(super) fn page(device: Device) -> AnyElement {
    let state = Skills {
        device,
        list: signal(None),
        card: signal(None),
        problem: signal(None),
        remove: signal(None),
        url: signal(String::new()),
        picks: signal(Vec::new()),
        destination: signal(None),
        serial: signal(0),
    };
    state.load();
    let dialogs = state.clone();
    column()
        .test_id("welcome-skills-page")
        .child(dynamic(move || content(&state)))
        .child(dynamic(move || dialog(&dialogs)))
        .into_element()
}

impl Skills {
    fn load(&self) {
        let result = self.device.daemon.call::<SkillList>(Call::ListSkills);
        let state = self.clone();
        self.device.task(async move {
            match result.await {
                Ok(list) => state.list.set(Some(list)),
                Err(err) => state
                    .problem
                    .set(Some(format!("Could not read skills: {err:#}"))),
            }
        });
    }

    fn close(&self) {
        self.serial.update(|n| *n += 1);
        self.card.set(None);
        self.destination.set(None);
    }

    fn begin(&self, text: &str) -> u64 {
        let n = self.serial.get_untracked() + 1;
        self.serial.set(n);
        self.problem.set(None);
        self.card.set(Some(Card::Busy(text.into())));
        n
    }

    fn fetch(
        &self,
        target: Option<String>,
        get: impl Future<Output = anyhow::Result<Option<SkillFetch>>> + 'static,
    ) {
        let serial = self.begin("Reading skills…");
        let this = self.clone();
        let Some(daemon) = target.as_ref().map_or_else(
            || Some(self.device.daemon.clone()),
            |host| self.device.w.daemon(host),
        ) else {
            self.close();
            self.problem.set(Some(
                "The other device disconnected. Connect it and try again.".into(),
            ));
            return;
        };
        self.device.task(async move {
            let result = async {
                let Some(fetch) = get.await? else {
                    return Ok(None);
                };
                if this.serial.get_untracked() != serial {
                    return Ok(None);
                }
                daemon
                    .call::<SkillPreview>(Call::PreviewSkills { fetch })
                    .await
                    .map(Some)
            }
            .await;
            if this.serial.get_untracked() != serial {
                return;
            }
            match result {
                Ok(Some(preview)) => {
                    this.picks.set(
                        preview
                            .skills
                            .iter()
                            .filter(|candidate| candidate.changed)
                            .map(|candidate| candidate.name.clone())
                            .collect(),
                    );
                    this.destination.set(target);
                    this.card.set(Some(Card::Review(preview)));
                }
                Ok(None) => this.close(),
                Err(err) => {
                    this.close();
                    this.problem.set(Some(format!("{err:#}")));
                }
            }
        });
    }

    fn preview(&self, fetch: SkillFetch) {
        self.fetch(None, async { Ok(Some(fetch)) });
    }

    fn upload(&self) {
        let prompt = pick_paths(
            nsh_core::file_dialog::OpenDialog::files_and_folders()
                .title("Choose a skill folder or zip"),
        );
        self.fetch(None, async move {
            let Some(path) = prompt
                .await
                .map_err(anyhow::Error::msg)?
                .into_iter()
                .flatten()
                .next()
            else {
                return Ok(None);
            };
            Ok(Some(
                crate::daemon::runtime()
                    .spawn_blocking(move || upload::local_fetch(&path))
                    .await??,
            ))
        });
    }

    fn copy(&self, name: String, target: String) {
        let export = self
            .device
            .daemon
            .call::<SkillExport>(Call::ExportSkill { name });
        self.fetch(Some(target), async move {
            let exported = export.await?;
            Ok(Some(SkillFetch::Files {
                label: exported.name,
                files: exported.files,
                source: Some(exported.source),
            }))
        });
    }

    fn install(&self, token: String) {
        let names = self.picks.get_untracked();
        if names.is_empty() {
            return;
        }
        let target = self.destination.get_untracked();
        let Some(daemon) = target.as_ref().map_or_else(
            || Some(self.device.daemon.clone()),
            |host| self.device.w.daemon(host),
        ) else {
            self.close();
            self.problem.set(Some(
                "The other device disconnected. Connect it and try again.".into(),
            ));
            return;
        };
        let serial = self.begin("Installing skills…");
        let done = daemon.call::<Vec<SkillInfo>>(Call::InstallSkills { token, names });
        let this = self.clone();
        self.device.task(async move {
            let result = done.await;
            if this.serial.get_untracked() != serial {
                return;
            }
            this.close();
            match result {
                Ok(list) => {
                    this.load();
                    if let Some(host) = target {
                        this.device.w.selected_host.set(host);
                    }
                    tracing::debug!(count = list.len(), "installed skills");
                }
                Err(err) => this
                    .problem
                    .set(Some(format!("Could not install skills: {err:#}"))),
            }
        });
    }

    fn change(&self, call: Call) {
        let done = self.device.daemon.call_in_order::<Value>(call);
        let this = self.clone();
        self.device.task(async move {
            match done.await {
                Ok(_) => {
                    this.remove.set(None);
                    this.load();
                }
                Err(err) => this.problem.set(Some(format!("{err:#}"))),
            }
        });
    }
}

fn content(state: &Skills) -> View {
    let git = state.clone();
    let files = state.clone();
    let mut content = column().child(
        row()
            .flex_wrap()
            .child(button("Add from GitHub…", move || {
                git.close();
                git.url.set(String::new());
                git.card.set(Some(Card::Git));
            }))
            .child(button("Add from Folder or Zip…", move || files.upload())),
    );
    if let Some(problem) = state.problem.get() {
        content = content.child(error(problem));
    }
    let Some(list) = state.list.get() else {
        return content.child(muted("Reading…"));
    };
    let mut installed = super::card().child(caption("Installed"));
    if list.installed.is_empty() {
        installed = installed.child(muted(
            "No skills installed. Add one from Suggested below, or from a folder or zip.",
        ));
    }
    for item in &list.installed {
        installed = installed.child(skill_row(state, item));
    }
    let mut suggested = super::card().child(caption("Suggested"));
    for item in list.suggested {
        let this = state.clone();
        let id = item.id.clone();
        suggested = suggested.child(
            row()
                .child(
                    column()
                        .flex_1()
                        .child(caption(item.name))
                        .child(muted(item.description))
                        .child(muted(item.licence)),
                )
                .child(if item.installed {
                    muted("Installed").into_element()
                } else {
                    button("Add…", move || {
                        this.preview(SkillFetch::Suggested { id: id.clone() })
                    })
                    .into_element()
                }),
        );
    }
    let mut builtin = super::card().child(caption("Built-in guides"));
    for item in list.built_in {
        builtin = builtin.child(
            column()
                .gap(px(look::GAP_2))
                .child(caption(item.name))
                .child(muted(item.description)),
        );
    }
    content.child(installed).child(suggested).child(builtin)
}

fn skill_row(state: &Skills, item: &SkillInfo) -> View {
    let name = item.name.clone();
    if state.remove.get().as_deref() == Some(&name) {
        let this = state.clone();
        let remove = state.remove;
        return inline_confirm(
            format!("Remove {name}?"),
            "Remove",
            move || remove.set(None),
            move || this.change(Call::RemoveSkill { name: name.clone() }),
        );
    }
    let label = match &item.source {
        SkillSource::Git { url, commit, .. } => {
            format!("{url} · {}", commit.chars().take(7).collect::<String>())
        }
        SkillSource::Upload { label } => label.clone(),
    };
    let name = item.name.clone();
    let toggle = state.clone();
    let menu = state.clone();
    let from_git = matches!(item.source, SkillSource::Git { .. });
    row()
        .child(
            column()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(caption(&item.name))
                .child(muted(&item.description))
                .child(muted(label))
                .child(item.licence.as_ref().map(|m| muted(m.clone()))),
        )
        .child(widgets::switch(
            item.enabled,
            true,
            &item.name,
            move |enabled| {
                toggle.change(Call::SetSkillEnabled {
                    name: name.clone(),
                    enabled,
                })
            },
        ))
        .child(
            widgets::icon_button("more", false)
                .label("Skill actions")
                .on_press({
                    let name = item.name.clone();
                    move || {
                        let mut items = Vec::new();
                        if from_git {
                            let s = menu.clone();
                            let name = name.clone();
                            items.push(MenuItem::new("Check for Updates…").on_select(move || {
                                s.preview(SkillFetch::Update { name: name.clone() })
                            }));
                        }
                        for (target, _) in menu.device.targets() {
                            let s = menu.clone();
                            let name = name.clone();
                            items.push(
                                MenuItem::new(format!("Copy to {}…", host_label(&target)))
                                    .on_select(move || s.copy(name.clone(), target.clone())),
                            );
                        }
                        let remove = menu.remove;
                        let name = name.clone();
                        items.push(
                            MenuItem::new("Remove…")
                                .on_select(move || remove.set(Some(name.clone()))),
                        );
                        drop(popup_menu(items));
                    }
                }),
        )
}

fn dialog(state: &Skills) -> Option<AnyElement> {
    let card = state.card.get()?;
    let close = {
        let s = state.clone();
        move || s.close()
    };
    let contents = match card {
        Card::Busy(text) => column()
            .child(widgets::dialog_title(text))
            .child(button("Close", close.clone())),
        Card::Git => {
            let s = state.clone();
            column()
                .child(widgets::dialog_title("Add a skill from GitHub"))
                .child(widgets::field(state.url, "owner/repository or Git URL"))
                .child(row().child(button("Cancel", close.clone())).child(primary(
                    "Preview",
                    move || {
                        let url = s.url.get_untracked().trim().to_owned();
                        if !url.is_empty() {
                            s.preview(SkillFetch::Git { url, commit: None });
                        }
                    },
                )))
        }
        Card::Review(preview) => review(state, preview, close.clone()),
    };
    Some(widgets::dialog_of_width(contents, 570.0, close))
}

fn review(state: &Skills, preview: SkillPreview, close: impl Fn() + Clone + 'static) -> View {
    let mut details = column();
    for candidate in preview.skills {
        let chosen = state.picks.get().contains(&candidate.name);
        let picks = state.picks;
        let name = candidate.name.clone();
        let count = format!(
            "{} files · {} bytes",
            candidate.files.len(),
            candidate.bytes
        );
        let mut description = column()
            .gap(px(look::GAP_4))
            .child(widgets::checkbox(chosen, &candidate.name, move |on| {
                picks.update(|list| {
                    if on && !list.contains(&name) {
                        list.push(name.clone());
                    }
                    if !on {
                        list.retain(|item| item != &name);
                    }
                })
            }))
            .child(muted(candidate.description))
            .child(muted(count))
            .child(muted(
                candidate
                    .licence
                    .unwrap_or_else(|| "No licence file".into()),
            ));
        if candidate.replaces {
            description = description.child(muted(if candidate.changed {
                "Replaces the installed copy."
            } else {
                "Already installed at this version."
            }));
        }
        if !candidate.scripts.is_empty() {
            description =
                description.child(error(format!("Scripts: {}", candidate.scripts.join(", "))));
        }
        description = description.child(muted(candidate.files.join("\n")).select_text());
        details = details.child(description);
    }
    for refused in preview.refused {
        details = details.child(error(format!("{} · {}", refused.path, refused.reason)));
    }
    let action = state.clone();
    let dest = state.destination.get();
    column()
        .child(widgets::dialog_title(if dest.is_some() {
            "Copy Skills"
        } else {
            "Install Skills"
        }))
        .child(muted(preview.source))
        .child(
            dest.as_ref()
                .map(|host| muted(format!("On {}", host_label(host)))),
        )
        .child(scroll().max_h(px(330.0)).child(details))
        .child(row().child(button("Cancel", close)).child(widgets::enabled(
            primary(if dest.is_some() { "Copy" } else { "Install" }, move || {
                action.install(preview.token.clone())
            }),
            !state.picks.get().is_empty(),
        )))
}
