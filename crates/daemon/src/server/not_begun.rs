//! What the windows are told of a step that couldn't begin with the project
//! closed (`crate::quick::not_begun`).

use sandhill_proto::{GUIDE_NOT_BEGUN, GuideNotBegun};

use super::places::strayed;
use super::*;
use crate::quick::not_begun::NotBegun;
use crate::quick::number;

impl Daemon {
    /// For a window that opens `project`.
    pub(super) fn step_not_begun(&self, project: &str) -> Result<Value> {
        let project = projects::normalize(project)?;
        let now = number::read(Path::new(&project)).ok().flatten();
        let dir = self.state.step_runs_dir();
        let mut found = None;
        for step in NotBegun::read_all(&dir) {
            let at = projects::known(&step.project);
            if strayed(&at, step.number.as_deref(), &project, now.as_deref()).is_some() {
                step.forget(&dir);
            } else if at == project {
                found = Some(step.told);
            }
        }
        Ok(serde_json::to_value(found)?)
    }

    /// Also for a window that opened the project meanwhile.
    pub(super) fn keep_not_begun(&self, step: &NotBegun) {
        let dir = self.state.step_runs_dir();
        for earlier in NotBegun::read_all(&dir) {
            if projects::known(&earlier.project) == step.project {
                earlier.forget(&dir);
            }
        }
        if let Err(err) = step.save(&dir) {
            tracing::error!("a step that couldn't begin can't be written down: {err:#}");
        }
        self.tell_not_begun(&step.project, Some(&step.told));
    }

    /// Those that `over` names aren't said any more.
    pub(super) fn forget_not_begun(&self, over: impl Fn(&str, &GuideNotBegun) -> bool) {
        let dir = self.state.step_runs_dir();
        for step in NotBegun::read_all(&dir) {
            let project = projects::known(&step.project);
            if over(&project, &step.told) {
                step.forget(&dir);
                self.tell_not_begun(&project, None);
            }
        }
    }

    /// The choices of the step that card `approved` had are others now, in
    /// the window on `connection`.
    pub(super) fn choices_since(
        &self,
        project: &str,
        approved: &str,
        connection: u64,
    ) -> Result<Value> {
        let project = projects::normalize(project)?;
        if self.windows.decides(connection, &project) {
            self.forget_not_begun(|at, step| at == project && step.id == approved);
        }
        Ok(Value::Null)
    }

    fn tell_not_begun(&self, project: &str, step: Option<&GuideNotBegun>) {
        if let Ok(step) = serde_json::to_value(step) {
            self.windows.tell(project, GUIDE_NOT_BEGUN, step);
        }
    }
}
