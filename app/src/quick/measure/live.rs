//! A changed number worked out again by itself (Q1071): each change of
//! the table is a revision; half a second after the last one, the newest
//! is written and sent; a result is shown only when it is newer than the
//! one shown, so an older result never replaces a newer one; and while a
//! run is out, a newer change waits for it rather than piling up.

/// The revisions of a table and its results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Live {
    /// The newest change.
    pub revision: u64,
    /// The newest revision sent to R.
    pub sent: u64,
    /// The revision of the result shown.
    pub shown: u64,
    /// A run is out.
    pub out: bool,
}

impl Live {
    /// The table changed: its new revision.
    pub fn change(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    /// The revision to send now, if any: the newest, when it is newer
    /// than what was sent and no run is out. Marks the run out.
    pub fn send(&mut self) -> Option<u64> {
        if self.out || self.revision <= self.sent {
            return None;
        }
        self.sent = self.revision;
        self.out = true;
        Some(self.revision)
    }

    /// A run of `revision` came back: whether its result is shown (newer
    /// than the one shown). The run is no longer out.
    pub fn back(&mut self, revision: u64) -> bool {
        self.out = false;
        if revision > self.shown {
            self.shown = revision;
            true
        } else {
            false
        }
    }

    /// A run of `revision` failed: nothing is shown, the run is no longer
    /// out.
    pub fn failed(&mut self) {
        self.out = false;
    }

    /// The result shown is older than the table: it dims until the newer
    /// one comes.
    pub fn behind(&self) -> bool {
        self.revision > self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_result_never_replaces_a_newer_one() {
        let mut live = Live::default();
        let first = live.change();
        assert_eq!(live.send(), Some(first));
        let second = live.change();
        // A run is out: the newer change waits for it.
        assert_eq!(live.send(), None);
        assert!(live.back(first));
        assert!(live.behind());
        assert_eq!(live.send(), Some(second));
        assert!(live.back(second));
        assert!(!live.behind());
        // A late answer for the first revision is not shown.
        assert!(!live.back(first));
        assert_eq!(live.shown, second);
        assert_eq!(live.send(), None, "nothing newer to send");
    }

    #[test]
    fn many_changes_send_only_the_newest() {
        let mut live = Live::default();
        for _ in 0..5 {
            live.change();
        }
        assert_eq!(live.send(), Some(5));
        live.failed();
        assert_eq!(live.send(), None, "the same revision is not sent twice");
        live.change();
        assert_eq!(live.send(), Some(6));
        assert!(live.back(6));
    }
}
