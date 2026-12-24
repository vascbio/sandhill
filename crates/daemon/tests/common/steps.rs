//! A Guide's step as a window runs it: the daemon carries it to its end.

use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, GuideApproved, GuideAuthor, GuideRunCard, GuideRunRequest, GuidedStepId, StepRun,
    StepRunHow, StepRunStart, StepRunStarted,
};
use serde_json::Value;

/// The analyst's Run, on this connection, on a card of `author`'s for
/// `step` alone.
pub async fn approved(client: &Client, project: &str, step: GuidedStepId, author: &GuideAuthor) {
    let request = GuideRunRequest {
        step,
        changes: Default::default(),
        then: Vec::new(),
    };
    let approve = Call::ApproveGuideRun {
        project: project.to_owned(),
        request: 1,
        card: Box::new(GuideRunCard {
            request,
            author: author.clone(),
        }),
        changes: Vec::new(),
    };
    let card: GuideApproved = client.call(approve).await.unwrap();
    assert_eq!(card.next(), Some(step));
}

/// Runs a step of `project` and waits until it has finished well.
pub async fn carried(client: &Client, project: &str, run: StepRunStart) {
    let step = run.step;
    if let Some((step, author)) = step.zip(run.author.as_ref()) {
        approved(client, project, step, author).await;
    }
    let project = project.to_owned();
    let start = Call::StartStepRun {
        project: project.clone(),
        run: Box::new(run),
    };
    let started: StepRunStarted = client.call(start).await.unwrap();
    let started = started.run.expect("the inputs are there");
    let end = loop {
        let project = project.clone();
        let now: Option<StepRun> = client.call(Call::CurrentStepRun { project }).await.unwrap();
        let now = now.expect("the run is there until it was shown");
        assert_eq!(now.id, started.id);
        if let Some(end) = now.end {
            break end;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        (end.how, end.error, end.unwritten),
        (StepRunHow::Finished, None, None),
        "{step:?}"
    );
    let seen = Call::SeenStepRun {
        project,
        run: started.id,
    };
    client.call::<Value>(seen).await.unwrap();
}
