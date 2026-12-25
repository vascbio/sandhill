//! An agent's card while it waits for the analyst (`quick::asked`,
//! `docs/design/done/guide-background-plan.md`, section 7): asked for, joined,
//! declined, or approved in a window. Only the last makes an approved card
//! of it (`approvals`), and only while the Guide is what it was.

use anyhow::ensure;
use sandhill_proto::{
    GUIDE_APPROVED, GUIDE_ASKED, GUIDE_CARD_NEWS, GuideAsked, GuideCardNews, GuideCardWaits,
    GuideChangeRow, GuideRunCard,
};

use super::approvals::{Cards, Held, TAKEN, gone_from};
use super::places::strayed;
use super::*;
use crate::quick::approved::{Approved, Chosen};
use crate::quick::asked::{self, Asked, changed_since};
use crate::quick::{guide_work, number};
use crate::windows::Caller;

/// Run and Don't Run are Juanjose's, in the window (2026-12-11, Q1324).
const NOT_A_WINDOW: &str =
    "Only the analyst answers this card, in a Sandhill window that has the project open.";
const ANSWERED: &str = "This request isn’t waiting any more.";

impl Daemon {
    /// An agent asks for the steps of `card`, and waits here for what comes
    /// of it while a window can show the card. With the project closed it
    /// is told at once that the card waits. Nothing starts from here.
    pub(super) async fn ask_guide_run(
        &self,
        project: String,
        card: GuideRunCard,
        caller: Caller,
    ) -> Result<Value> {
        self.settle_place(&project).await;
        // What is open or unfinished in the window is said now.
        self.windows.card_fits(&project, &card).await?;
        let mut cards = self.approvals.cards.lock().await;
        ensure!(!self.at_work(&cards, &project), TAKEN);
        let root = PathBuf::from(&project);
        let new = blocking(move || {
            let (analysis, holds) = asked::holds(&root)?;
            guide_work::validate_run(&root, &analysis, &card.request)?;
            let project = root.to_string_lossy().into_owned();
            let number = number::of(&root);
            Ok(Asked::new(project, number, analysis.kind, card, holds))
        })
        .await?;
        let mut card = match cards.asked.remove(&project) {
            None => new,
            Some(earlier) => match earlier.changed(&new.holds) {
                // It can't run any more, and gives way.
                Some(changed) => {
                    let ours = earlier.conversation() == new.conversation();
                    self.gives_way(earlier, &changed, ours).await;
                    new
                }
                None if earlier.same(&new) => earlier,
                None => {
                    let why = if earlier.conversation() == new.conversation() {
                        format!(
                            "Your earlier request for {} still waits for the analyst’s Run or \
                             Don’t Run. Ask for this after that.",
                            earlier.card.request.step.label_in(earlier.kind)
                        )
                    } else {
                        TAKEN.into()
                    };
                    cards.asked.insert(project, earlier);
                    bail!(why);
                }
            },
        };
        if let Some(older) = card.request.take() {
            self.windows
                .refuse_run(older, "You asked for this again, and that call waits now.");
        }
        let saved = card.save(&self.state.step_runs_dir());
        saved.context("Sandhill couldn’t write down what you asked for.")?;
        let waits = self.windows.open(&project).then(|| {
            let waits = self.windows.waits(caller);
            card.request = Some(waits.0);
            waits
        });
        let waiting = card.waiting();
        self.tell_asked(&project, Some(&card)).await;
        cards.asked.insert(project.clone(), card);
        self.tell_outside(&cards, &project);
        drop(cards);
        let Some((id, comes)) = waits else {
            return Ok(waiting);
        };
        let wait = crate::mcp::quick::RUN_WAIT;
        let answer = self.windows.waited(id, comes, wait).await;
        if answer.is_err() {
            // The card says that nobody waits any more.
            let cards = self.approvals.cards.lock().await;
            if let Some(card) = cards.asked.get(&project) {
                self.tell_asked(&project, Some(card)).await;
            }
        }
        answer
    }

    /// Whether something of the Guide's runs in `project`, or is approved.
    fn at_work(&self, cards: &Cards, project: &str) -> bool {
        let approved = cards.approved.get(project);
        approved.is_some_and(|held| !held.card.ran_out())
            || self
                .step_run_state(project)
                .is_some_and(|run| run.end.is_none())
            || self.image_run_going(project)
    }

    /// `card`, which the Guide has changed under, makes room for another.
    /// The agent that asks for that one knows (`ours`); another is told.
    async fn gives_way(&self, mut card: Asked, changed: &str, ours: bool) {
        let why = changed_since("you", changed);
        if ours {
            if let Some(request) = card.request.take() {
                self.windows.refuse_run(request, &why);
            }
            card.forget(&self.state.step_runs_dir());
        } else {
            card.gone(&why);
            self.asked_over(card).await;
        }
    }

    /// `card` is over without Run: its agent is told, now or with the next
    /// message to its conversation, and the card goes.
    async fn asked_over(&self, card: Asked) {
        let dir = self.state.step_runs_dir();
        if let Err(err) = card.save(&dir) {
            tracing::error!("a card that is over can't be written down: {err:#}");
        }
        if let Some(tell) = card.ends.clone()
            && let Err(err) = self.tell_agent(card.conversation(), tell).await
        {
            // The next daemon tells it.
            return tracing::error!("an agent's answer can't be kept: {err:#}");
        }
        card.forget(&dir);
    }

    /// Run on the card `id`, in the window on `connection`. `None` when the
    /// Guide isn't what it was any more, which the card then says.
    pub(super) async fn approve_guide_run(
        &self,
        project: String,
        id: &str,
        rows: Vec<GuideChangeRow>,
        chosen: Chosen,
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        self.settle_place(&project).await;
        // One whose last answer couldn't be kept tries that again.
        self.change_approved(&project, |_| ()).await;
        let mut cards = self.approvals.cards.lock().await;
        ensure!(self.windows.decides(connection, &project), NOT_A_WINDOW);
        let there = cards.asked.get(&project).filter(|card| card.id == id);
        let card = there.context(ANSWERED)?;
        ensure!(!self.at_work(&cards, &project), TAKEN);
        if self.asked_changed(card).await?.is_some() {
            self.tell_asked(&project, Some(card)).await;
            return Ok(Value::Null);
        }
        let dir = self.state.step_runs_dir();
        let approved = Approved::new(card, rows, chosen);
        let saved = approved.save(&dir);
        saved.context("Sandhill couldn't write down what you approved.")?;
        card.forget(&dir);
        cards.asked.remove(&project);
        let state = serde_json::to_value(approved.state())?;
        let held = Held {
            card: approved,
            window: Some(connection),
        };
        cards.approved.insert(project.clone(), held);
        self.tell_asked(&project, None).await;
        self.windows.tell(&project, GUIDE_APPROVED, state.clone());
        self.tell_outside(&cards, &project);
        Ok(state)
    }

    /// Don't Run on it.
    pub(super) async fn decline_guide_run(
        &self,
        project: String,
        id: &str,
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        self.settle_place(&project).await;
        let mut cards = self.approvals.cards.lock().await;
        ensure!(self.windows.decides(connection, &project), NOT_A_WINDOW);
        let there = cards.asked.get(&project).is_some_and(|card| card.id == id);
        ensure!(there, ANSWERED);
        if let Some(mut card) = cards.asked.remove(&project) {
            card.declined();
            self.asked_over(card).await;
            self.tell_asked(&project, None).await;
            self.tell_outside(&cards, &project);
        }
        Ok(Value::Null)
    }

    /// The project's card that waits, for a window that opens it.
    pub(super) async fn asked_guide_run(&self, project: &str) -> Result<Value> {
        let project = projects::normalize(project)?;
        self.settle_place(&project).await;
        Ok(serde_json::to_value(self.asked_state(&project).await)?)
    }

    /// The same, for the agent's guide_state.
    pub(super) async fn asked_told(&self, project: &str) -> Option<Value> {
        let cards = self.approvals.cards.lock().await;
        let card = cards.asked.get(project)?;
        Some(asked::told(&self.shown(card).await, card.kind))
    }

    async fn asked_state(&self, project: &str) -> Option<GuideAsked> {
        let cards = self.approvals.cards.lock().await;
        Some(self.shown(cards.asked.get(project)?).await)
    }

    async fn shown(&self, card: &Asked) -> GuideAsked {
        let waits = card.request.is_some_and(|request| {
            let waits = self.windows.asked(request, card.conversation());
            waits.is_some()
        });
        // Run says why a project can't be read.
        card.state(waits, self.asked_changed(card).await.ok().flatten())
    }

    async fn asked_changed(&self, card: &Asked) -> Result<Option<String>> {
        let root = PathBuf::from(&card.project);
        let (_, now) = blocking(move || asked::holds(&root)).await?;
        Ok(card.changed(&now))
    }

    /// The windows of `project` hear of its card.
    async fn tell_asked(&self, project: &str, card: Option<&Asked>) {
        let card = match card {
            Some(card) => Some(self.shown(card).await),
            None => None,
        };
        if let Ok(card) = serde_json::to_value(card) {
            self.windows.tell(project, GUIDE_ASKED, card);
        }
    }

    /// What an agent waits for in `project`: its card's Run, or the project
    /// itself, for an approved step that needs a window.
    fn waits_outside(&self, cards: &Cards, project: &str) -> GuideCardNews {
        let shown = self.windows.open(project);
        let asked = cards.asked.get(project).map(|card| GuideCardWaits {
            id: card.id.clone(),
            guide: card.kind,
            author: card.card.author.clone(),
            step: card.card.request.step,
            approved: false,
            shown,
        });
        let approved = || {
            let held = cards.approved.get(project).filter(|_| !shown)?;
            held.card.waiting_outside()
        };
        GuideCardNews {
            project: project.to_owned(),
            card: asked.or_else(approved),
        }
    }

    /// Those who follow the device's runs hear what waits in `project` now.
    pub(super) fn tell_outside(&self, cards: &Cards, project: &str) {
        if let Ok(news) = serde_json::to_value(self.waits_outside(cards, project)) {
            self.windows.tell_followers(project, GUIDE_CARD_NEWS, news);
        }
    }

    pub(super) async fn waiting_guide_cards(&self) -> Result<Value> {
        let cards = self.approvals.cards.lock().await;
        let projects: HashSet<_> = cards.asked.keys().chain(cards.approved.keys()).collect();
        let news = projects
            .into_iter()
            .map(|at| self.waits_outside(&cards, at));
        let news: Vec<_> = news.filter(|news| news.card.is_some()).collect();
        Ok(serde_json::to_value(news)?)
    }

    /// A window has closed `project`, or every project. An agent that waits
    /// for a card that no window shows now is told so: the card stays.
    pub(super) async fn asked_released(&self, project: Option<&str>) {
        let mut cards = self.approvals.cards.lock().await;
        for (at, card) in &mut cards.asked {
            let closed = project.is_none_or(|project| project == at) && !self.windows.open(at);
            if closed && let Some(request) = card.request.take() {
                self.windows.answer_run(request, true, card.waiting());
            }
        }
    }

    /// The waiting cards of analyses that aren't at their paths any more
    /// (`Daemon::settle_cards`).
    pub(super) async fn settle_asked(&self, project: &str, now: Option<&str>) {
        let mut cards = self.approvals.cards.lock().await;
        let why = |(at, card): (&String, &Asked)| {
            let why = strayed(at, card.number.as_deref(), project, now)?;
            Some((at.clone(), why))
        };
        let gone: Vec<_> = cards.asked.iter().filter_map(why).collect();
        for (at, why) in gone {
            if let Some(mut card) = cards.asked.remove(&at) {
                card.gone(&format!(
                    "{}, so nothing of this request runs.",
                    gone_from(why)
                ));
                self.asked_over(card).await;
                self.tell_asked(&at, None).await;
                self.tell_outside(&cards, &at);
            }
        }
    }

    /// None of them waits any more, for `why`.
    pub(super) async fn clear_asked(&self, why: &str) {
        let mut cards = self.approvals.cards.lock().await;
        for (project, mut card) in std::mem::take(&mut cards.asked) {
            card.gone(why);
            self.asked_over(card).await;
            self.tell_asked(&project, None).await;
            self.tell_outside(&cards, &project);
        }
    }

    /// The cards that waited when an earlier daemon ended.
    pub(super) async fn resume_asked(&self) {
        let dir = self.state.step_runs_dir();
        let approved = Approved::read_all(&dir);
        for mut card in Asked::read_all(&dir) {
            // Run was pressed as that daemon ended.
            if approved.iter().any(|other| other.id == card.id) {
                card.forget(&dir);
                continue;
            }
            if card.ends.is_some() {
                self.asked_over(card).await;
                continue;
            }
            card.project = projects::known(&card.project);
            let project = card.project.clone();
            let mut cards = self.approvals.cards.lock().await;
            cards.asked.insert(project.clone(), card);
            self.tell_outside(&cards, &project);
        }
    }
}
