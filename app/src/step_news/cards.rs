//! An agent's card told outside its project (section 7 of the plan): it
//! waits for Run in the background program, for days if need be. Recent
//! says so, and one that comes while no window has the project open is a
//! notification, once. The project open, its window says it instead
//! (`agents::notify`).

use super::*;
use sandhill_proto::{GuideCardNews, GuideCardWaits};

/// What an agent waits for, by device and folder.
pub type Cards = HashMap<(String, String), GuideCardWaits>;

/// What was heard of the cards since Sandhill was opened.
#[derive(Default)]
pub struct Known {
    /// By device and card, whether a notification told it.
    cards: HashMap<(String, String), bool>,
    /// Those whose notification still shows, by device and folder.
    shown: HashMap<(String, String), String>,
    /// The projects heard of since each device was last asked for its list.
    since: HashSet<(String, String)>,
}

impl Known {
    /// What becomes of the notifications as `project` has `card`: the one
    /// that goes, and whether `card` is told now. `listed`: it was there
    /// before this Sandhill listened.
    pub fn takes(
        &mut self,
        at: &(String, String),
        card: Option<&GuideCardWaits>,
        listed: bool,
    ) -> (Option<String>, bool) {
        let asks = card.filter(|card| !card.approved);
        let gone = match (self.shown.get(at), asks) {
            (Some(id), Some(card)) if *id == card.id => None,
            _ => self.shown.remove(at),
        };
        let tells = asks.is_some_and(|card| {
            let known = self.cards.entry((at.0.clone(), card.id.clone()));
            let new = matches!(known, std::collections::hash_map::Entry::Vacant(_));
            let tells = new && !listed && !card.shown;
            known.or_insert(tells);
            tells
        });
        if let Some(card) = asks.filter(|_| tells) {
            self.shown.insert(at.clone(), card.id.clone());
        }
        (gone, tells)
    }

    /// Whether a notification told the card `id` while its project was
    /// closed. Its window doesn't then, as it opens.
    pub fn told(&self, host: &str, id: &str) -> bool {
        let card = self.cards.get(&(host.to_owned(), id.to_owned()));
        card.is_some_and(|told| *told)
    }
}

/// Asks for the cards that wait on `host`, which this connection is told
/// the changes of from now on.
pub(super) fn read(d: &Devices, host: &str, daemon: &Daemon) {
    d.run_memory().cards.since.retain(|(on, _)| on != host);
    let listed = daemon.call::<Vec<GuideCardNews>>(Call::WaitingGuideCards);
    let (d, host) = (d.clone(), host.to_owned());
    d.clone().task(async move {
        let Ok(listed) = listed.await else {
            return;
        };
        // What came by itself meanwhile is newer.
        let since = d.run_memory().cards.since.clone();
        let mut now: HashMap<String, Option<GuideCardWaits>> = d.cards.with_untracked(|cards| {
            let here = cards.keys().filter(|(on, _)| *on == host);
            here.map(|(_, project)| (project.clone(), None)).collect()
        });
        now.extend(listed.into_iter().map(|news| (news.project, news.card)));
        for (project, card) in now {
            if !since.contains(&(host.clone(), project.clone())) {
                told(&d, &host, GuideCardNews { project, card }, true);
            }
        }
    });
}

pub(super) fn heard(d: &Devices, host: &str, request: &AppRequest) {
    match serde_json::from_value::<GuideCardNews>(request.params.clone()) {
        Ok(news) => {
            let at = (host.to_owned(), news.project.clone());
            d.run_memory().cards.since.insert(at);
            told(d, host, news, false);
        }
        Err(err) => tracing::warn!("news of an agent's card can't be read: {err}"),
    }
}

fn told(d: &Devices, host: &str, news: GuideCardNews, listed: bool) {
    let at = (host.to_owned(), news.project);
    let card = news.card;
    let (gone, tells) = d.run_memory().cards.takes(&at, card.as_ref(), listed);
    if let Some(id) = gone {
        notifications::post(Act::Close(notice(host, &id)));
    }
    if let Some(card) = card.as_ref().filter(|_| tells) {
        let name = project_name(d, host, &at.1);
        let away = host != sandhill_link::LOCAL;
        let said = words::asks(card, &name, &host_label(host), away);
        let place = Place {
            host: at.0.clone(),
            project: at.1.clone(),
            step: Some(card.step),
        };
        post(notice(host, &card.id), said, place);
    }
    if d.cards
        .with_untracked(|cards| cards.get(&at) != card.as_ref())
    {
        d.cards.update(|cards| match card {
            Some(card) => {
                cards.insert(at, card);
            }
            None => {
                cards.remove(&at);
            }
        });
    }
}

fn notice(host: &str, card: &str) -> String {
    format!("card:{host}:{card}")
}
