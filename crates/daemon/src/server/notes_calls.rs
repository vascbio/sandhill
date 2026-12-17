//! The project notes' calls (`docs/design/rho-ideas-plan.md`, Q1436–Q1440):
//! what the new conversation page shows, and Add to Notes and Dismiss on
//! an agent's suggestion.

use sandhill_proto::{NOTES_CHANGED, NotesSection};

use super::*;
use crate::projects::notes;

impl Daemon {
    pub(super) async fn notes_summary(&self, project: String) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        let state = self.state.root().to_path_buf();
        Ok(serde_json::to_value(
            blocking(move || notes::summary(&root, &state)).await?,
        )?)
    }

    pub(super) async fn notes_add(
        &self,
        project: String,
        key: String,
        section: NotesSection,
        agent: Option<String>,
        conversation: Option<String>,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        let root = PathBuf::from(&project);
        let state = self.state.root().to_path_buf();
        let summary = blocking(move || {
            notes::add(
                &root,
                &key,
                &section,
                agent.as_deref(),
                conversation.as_deref(),
            )?;
            notes::summary(&root, &state)
        })
        .await?;
        // Another window of the same project shows the new section too.
        self.windows
            .tell(&project, NOTES_CHANGED, serde_json::json!({}));
        Ok(serde_json::to_value(summary)?)
    }

    pub(super) async fn notes_dismiss(&self, project: String, key: String) -> Result<Value> {
        let project = projects::normalize(&project)?;
        let root = PathBuf::from(&project);
        let state = self.state.root().to_path_buf();
        let summary = blocking(move || {
            notes::dismiss(&root, &state, &key)?;
            notes::summary(&root, &state)
        })
        .await?;
        self.windows
            .tell(&project, NOTES_CHANGED, serde_json::json!({}));
        Ok(serde_json::to_value(summary)?)
    }
}
