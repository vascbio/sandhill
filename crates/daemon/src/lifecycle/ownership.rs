use super::*;

#[cfg(target_os = "linux")]
pub(super) fn process(pid: u32) -> Option<Process> {
    use std::os::unix::fs::MetadataExt;
    let path = format!("/proc/{pid}");
    let uid = std::fs::metadata(&path).ok()?.uid();
    let text = std::fs::read_to_string(format!("{path}/stat")).ok()?;
    let fields: Vec<&str> = text
        .get(text.rfind(')')? + 2..)?
        .split_whitespace()
        .collect();
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(Process {
        identity: ProcessIdentity {
            pid,
            uid,
            birth: format!("{}:{}", boot.trim(), fields.get(19)?),
        },
        parent: fields.get(1)?.parse().ok()?,
        group: fields.get(2)?.parse().ok()?,
        session: Some(fields.get(3)?.parse().ok()?),
        zombie: *fields.first()? == "Z",
    })
}

#[cfg(target_os = "macos")]
pub(super) fn process(pid: u32) -> Option<Process> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            1, // PROC_PIDTBSDINFO arg != 0 explicitly includes zombies.
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if n != size {
        return None;
    }
    let info = unsafe { info.assume_init() };
    Some(Process {
        identity: ProcessIdentity {
            pid,
            uid: info.pbi_uid,
            birth: format!("{}:{}", info.pbi_start_tvsec, info.pbi_start_tvusec),
        },
        parent: info.pbi_ppid,
        group: info.pbi_pgid,
        // getsid can return ESRCH for a zombie or a process transitioning
        // through exit, even while BSD identity/status remain readable.
        // A missing session must not erase that independent exit evidence.
        session: unsafe { libc::getsid(pid as i32) }.try_into().ok(),
        zombie: info.pbi_status == 5,
    })
}

pub(super) fn processes() -> Result<HashMap<u32, Process>> {
    #[cfg(target_os = "linux")]
    let pids: Vec<u32> = std::fs::read_dir("/proc")?
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .collect();
    #[cfg(target_os = "macos")]
    let pids: Vec<u32> = {
        let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if count <= 0 {
            bail!("cannot enumerate processes");
        }
        let mut pids = vec![0i32; count as usize + 1024];
        let size = (pids.len() * std::mem::size_of::<i32>()) as i32;
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
        if n <= 0 || n as usize >= pids.len() {
            bail!("process enumeration was incomplete");
        }
        pids.truncate(n as usize);
        pids.into_iter().filter_map(|p| p.try_into().ok()).collect()
    };
    Ok(pids
        .into_iter()
        .filter_map(|pid| process(pid).map(|p| (pid, p)))
        .collect())
}

#[cfg(target_os = "macos")]
fn belongs_to_another_user(identity: &ProcessIdentity) -> bool {
    // macOS can deny full BSD info for system processes while still
    // allowing the short form. None of its UIDs may match the recorded user.
    // The short form has no birth time, so it can only rule out ownership.
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdshortinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_bsdshortinfo>() as i32;
    let n = unsafe {
        libc::proc_pidinfo(
            identity.pid as i32,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if n != size {
        return false;
    }
    let info = unsafe { info.assume_init() };
    info.pbsi_pid == identity.pid
        && info.pbsi_uid != identity.uid
        && info.pbsi_ruid != identity.uid
        && info.pbsi_svuid != identity.uid
}

#[cfg(not(target_os = "macos"))]
fn belongs_to_another_user(_identity: &ProcessIdentity) -> bool {
    false
}

/// Capture children before sending any shutdown request. Kept identities also
/// account for descendants that outlive their original kernel or terminal host.
pub(super) fn refresh(record: &mut Ownership, all: &mut HashMap<u32, Process>) -> Result<bool> {
    let mut foreign_pids = HashSet::new();
    for identity in record.roots.iter().chain(&record.members) {
        // Enumeration and per-process inspection are not an atomic OS
        // snapshot. Resolve known PIDs directly before treating an omitted
        // process as unreadable. This also retains readable zombie status.
        if let std::collections::hash_map::Entry::Vacant(entry) = all.entry(identity.pid) {
            if let Some(current) = process(identity.pid) {
                entry.insert(current);
            } else if crate::kernel::pid_alive(identity.pid) {
                anyhow::ensure!(
                    belongs_to_another_user(identity),
                    "cannot inspect live recorded process {}; refusing to assume it stopped",
                    identity.pid,
                );
                foreign_pids.insert(identity.pid);
            }
        }
    }
    refresh_with_liveness(record, all, &foreign_pids, ProcessIdentity::alive)
}

fn refresh_with_liveness(
    record: &mut Ownership,
    all: &HashMap<u32, Process>,
    foreign_pids: &HashSet<u32>,
    alive: impl Fn(&ProcessIdentity) -> bool,
) -> Result<bool> {
    let original_len = record.members.len();
    record.members.retain(|id| {
        all.get(&id.pid)
            .is_some_and(|p| p.identity == *id && !p.zombie)
            && alive(id)
    });
    let mut owned: HashSet<u32> = record.members.iter().map(|p| p.pid).collect();
    for root in &record.roots {
        if all
            .get(&root.pid)
            .is_some_and(|p| p.identity == *root && !p.zombie)
            && alive(root)
        {
            owned.insert(root.pid);
        }
    }
    loop {
        let mut added = false;
        for p in all.values() {
            if p.zombie
                || p.identity.uid != unsafe { libc::getuid() }
                || owned.contains(&p.identity.pid)
            {
                continue;
            }
            let grouped = record.roots.iter().any(|root| {
                (owned.contains(&root.pid)
                    && all
                        .get(&root.pid)
                        .is_some_and(|live| live.identity == *root && !live.zombie)
                    || owned.iter().any(|pid| {
                        all.get(pid).is_some_and(|live| {
                            live.group == root.pid || live.session == Some(root.pid)
                        })
                    }))
                    && (p.group == root.pid || p.session == Some(root.pid))
            });
            // Confirm candidate birth identity after the whole snapshot was
            // collected, before it may establish ancestry for another PID.
            if (grouped || owned.contains(&p.parent)) && alive(&p.identity) {
                owned.insert(p.identity.pid);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let mut members: Vec<_> = owned
        .into_iter()
        .filter_map(|pid| all.get(&pid).map(|p| p.identity.clone()))
        .collect();
    members.sort_by_key(|p| p.pid);
    let changed = original_len != record.members.len() || members != record.members;
    record.members = members;
    // A group may have outlived its leader before the first inspection. Do
    // not lose it from inventory, but do not manufacture signal ownership:
    // a historical group number alone could have been reused. It can't be
    // while the group lives: the OS hands out a PID again only once no group
    // or session has that number. So when another process now holds a
    // root's PID, a group or session of that number is the new process's.
    let reused = |root: &ProcessIdentity| {
        foreign_pids.contains(&root.pid)
            || all
                .get(&root.pid)
                .is_some_and(|holder| holder.identity != *root)
    };
    let mut unverified: Vec<_> = all
        .values()
        .filter(|p| {
            !p.zombie
                && p.identity.uid == unsafe { libc::getuid() }
                && !record.members.contains(&p.identity)
                && record.roots.iter().any(|root| {
                    !reused(root) && (p.group == root.pid || p.session == Some(root.pid))
                })
        })
        .map(|p| p.identity.clone())
        .collect();
    unverified.sort_by_key(|p| p.pid);
    let changed = changed || unverified != record.unverified;
    record.unverified = unverified;
    Ok(changed)
}

/// Whether a kernel with no ownership record (started by an older Sandhill)
/// still has processes: its own PID while its session runs, or its group or
/// session after it exited. Once its session ended, a live process holding
/// its PID is a reuse, and a group or session of that number is that
/// process's (see `refresh_with_liveness`).
pub(super) fn unrecorded_kernel_alive(pid: u32, ended: bool, all: &HashMap<u32, Process>) -> bool {
    if all.get(&pid).is_some_and(|holder| !holder.zombie) {
        return !ended;
    }
    all.values()
        .any(|p| !p.zombie && (p.group == pid || p.session == Some(pid)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reused_pid_does_not_match_owned_process() {
        let live = ProcessIdentity::read(std::process::id()).unwrap();
        let mut stale = live.clone();
        stale.birth.push_str("-old");
        assert!(live.alive());
        assert!(!stale.alive());
        let mut ownership = Ownership {
            roots: vec![stale.clone()],
            members: vec![stale],
            unverified: Vec::new(),
        };
        refresh(&mut ownership, &mut processes().unwrap()).unwrap();
        assert!(ownership.members.is_empty());
    }
    #[test]
    fn known_orphans_remain_owned_but_unobserved_groups_are_only_reported() {
        let root = ProcessIdentity {
            pid: 100,
            uid: unsafe { libc::getuid() },
            birth: "root".into(),
        };
        let child = ProcessIdentity {
            pid: 101,
            uid: root.uid,
            birth: "child".into(),
        };
        let grandchild = ProcessIdentity {
            pid: 102,
            uid: root.uid,
            birth: "grandchild".into(),
        };
        let all = HashMap::from([
            (
                100,
                Process {
                    identity: root.clone(),
                    parent: 1,
                    group: 100,
                    session: Some(100),
                    zombie: true,
                },
            ),
            (
                101,
                Process {
                    identity: child.clone(),
                    parent: 1,
                    group: 100,
                    session: Some(100),
                    zombie: false,
                },
            ),
            (
                102,
                Process {
                    identity: grandchild.clone(),
                    parent: 1,
                    group: 100,
                    session: Some(100),
                    zombie: false,
                },
            ),
        ]);
        let mut known = Ownership {
            roots: vec![root.clone()],
            members: vec![child],
            unverified: vec![],
        };
        refresh_with_liveness(&mut known, &all, &HashSet::new(), |_| true).unwrap();
        assert!(known.members.contains(&grandchild));
        assert!(known.unverified.is_empty());
        let mut unknown = Ownership {
            roots: vec![root],
            members: vec![],
            unverified: vec![],
        };
        refresh_with_liveness(&mut unknown, &all, &HashSet::new(), |_| true).unwrap();
        assert!(unknown.members.is_empty());
        assert_eq!(unknown.unverified.len(), 2);
    }

    /// macOS gave an ended Ark kernel's PID to MTLCompilerService, which leads
    /// its own group and session. Matching that group by number listed the
    /// old kernel as running forever, so Stop All could never finish (Juanjose,
    /// 2026-11-18).
    #[test]
    fn a_reused_root_pid_and_its_new_group_are_not_the_kernel() {
        let uid = unsafe { libc::getuid() };
        let old_root = ProcessIdentity {
            pid: 100,
            uid,
            birth: "old".into(),
        };
        let process = |pid: u32, birth: &str| Process {
            identity: ProcessIdentity {
                pid,
                uid,
                birth: birth.into(),
            },
            parent: 1,
            group: 100,
            session: Some(100),
            zombie: false,
        };
        let all = HashMap::from([(100, process(100, "new")), (101, process(101, "helper"))]);
        let mut record = Ownership {
            roots: vec![old_root],
            members: vec![],
            unverified: vec![],
        };
        refresh_with_liveness(&mut record, &all, &HashSet::new(), |_| true).unwrap();
        assert!(record.members.is_empty());
        assert!(record.unverified.is_empty(), "{:?}", record.unverified);
        // Without a record, an ended session's PID held by another process
        // is not the kernel either; an orphaned group with no holder is.
        assert!(!unrecorded_kernel_alive(100, true, &all));
        assert!(unrecorded_kernel_alive(100, false, &all));
        let orphans = HashMap::from([(101, process(101, "helper"))]);
        assert!(unrecorded_kernel_alive(100, true, &orphans));
        // A root PID occupied by a process with only short BSD info also
        // rules out its group, even when one of its members is readable.
        refresh_with_liveness(&mut record, &orphans, &HashSet::from([100]), |_| true).unwrap();
        assert!(record.members.is_empty());
        assert!(record.unverified.is_empty());
    }

    #[test]
    fn recorded_live_process_omitted_from_enumeration_is_inspected_directly() {
        let identity = ProcessIdentity::read(std::process::id()).unwrap();
        let mut record = Ownership {
            roots: vec![identity.clone()],
            members: vec![identity.clone()],
            unverified: Vec::new(),
        };
        let mut snapshot = HashMap::new();
        refresh(&mut record, &mut snapshot).unwrap();
        assert_eq!(snapshot[&identity.pid].identity, identity);
        assert!(record.members.contains(&identity));
    }

    #[test]
    fn unreaped_exit_is_not_an_unreadable_live_resource() {
        use std::io::Write;
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "read line"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let identity = ProcessIdentity::read(child.id()).unwrap();
        child.stdin.take().unwrap().write_all(b"done\n").unwrap();
        let mut status = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
        // WNOWAIT observes exit without reaping: kill(pid, 0) still succeeds.
        let waited = unsafe {
            libc::waitid(
                libc::P_PID,
                child.id(),
                status.as_mut_ptr(),
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        let observed = process(child.id());
        let existed_before_reap = crate::kernel::pid_alive(child.id());
        let mut record = Ownership {
            roots: vec![identity.clone()],
            members: vec![identity],
            unverified: Vec::new(),
        };
        let inspected = refresh(&mut record, &mut HashMap::new());
        // Reap our own child before any assertions, including failure paths.
        let exited = child.wait().unwrap();
        assert_eq!(waited, 0);
        assert!(exited.success());
        assert!(
            existed_before_reap,
            "the regression requires an existing unreaped PID"
        );
        assert!(observed.is_some_and(|process| process.zombie));
        assert!(inspected.is_ok(), "{inspected:?}");
        assert!(record.members.is_empty());
    }
}

/// Which processes Stop All may signal (`docs/design/property-tests-plan.md`,
/// section 3.3), for any snapshot of the process table: `refresh_with_liveness`
/// takes a snapshot and a liveness check, so made-up tables can be tried.
#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    const PIDS: std::ops::Range<u32> = 100..110;

    fn me() -> u32 {
        unsafe { libc::getuid() }
    }

    fn identity() -> impl Strategy<Value = ProcessIdentity> {
        (
            PIDS,
            prop::bool::weighted(0.85),
            prop::sample::select(vec!["a", "b"]),
        )
            .prop_map(|(pid, mine, birth)| ProcessIdentity {
                pid,
                uid: if mine { me() } else { me() + 1 },
                birth: birth.into(),
            })
    }

    type Row = (ProcessIdentity, u32, u32, Option<u32>, bool);

    /// A process table, as rows (made into one, at most one process per
    /// number, by `table_of`).
    fn table() -> impl Strategy<Value = Vec<Row>> {
        prop::collection::vec(
            (
                identity(),
                prop_oneof![Just(1u32), PIDS],
                PIDS,
                prop::option::of(PIDS),
                prop::bool::weighted(0.15),
            ),
            0..10,
        )
    }

    fn table_of(rows: Vec<Row>) -> HashMap<u32, Process> {
        rows.into_iter()
            .map(|(identity, parent, group, session, zombie)| {
                (
                    identity.pid,
                    Process {
                        identity,
                        parent,
                        group,
                        session,
                        zombie,
                    },
                )
            })
            .collect()
    }

    fn record() -> impl Strategy<Value = Ownership> {
        (
            prop::collection::vec(identity(), 1..3),
            prop::collection::vec(identity(), 0..4),
        )
            .prop_map(|(roots, members)| Ownership {
                roots,
                members,
                unverified: Vec::new(),
            })
    }

    /// Whether the snapshot holds this very process, alive.
    fn live(all: &HashMap<u32, Process>, id: &ProcessIdentity) -> bool {
        all.get(&id.pid)
            .is_some_and(|p| p.identity == *id && !p.zombie)
    }

    proptest! {
        /// Only processes proven to be Sandhill's are ever signalled; the
        /// others are only reported. Every member is this very process,
        /// alive, in the snapshot (never a saved number alone); a member that
        /// was not recorded is the user's and tied to a proven one: its
        /// parent is a member, or it shares a recorded root's group or
        /// session. What is only reported is never also a member.
        #[test]
        fn only_proven_processes_are_signalled(
            rows in table(),
            mut record in record(),
            // Processes that end between the snapshot and the check.
            ended in prop::collection::btree_set(PIDS, 0..3),
        ) {
            let all = table_of(rows);
            let recorded: Vec<ProcessIdentity> =
                record.roots.iter().chain(&record.members).cloned().collect();
            let alive = |id: &ProcessIdentity| live(&all, id) && !ended.contains(&id.pid);
            refresh_with_liveness(&mut record, &all, &HashSet::new(), alive).unwrap();
            for member in &record.members {
                prop_assert!(alive(member), "{member:?} is not this process, alive");
                prop_assert!(!record.unverified.contains(member));
                if recorded.contains(member) {
                    continue;
                }
                let process = &all[&member.pid];
                prop_assert_eq!(member.uid, me());
                let parent_owned = record.members.iter().any(|m| m.pid == process.parent);
                let grouped = record.roots.iter().any(|root| {
                    process.group == root.pid || process.session == Some(root.pid)
                });
                prop_assert!(parent_owned || grouped, "{member:?} has no tie to a proven process");
            }
            for reported in &record.unverified {
                let process = &all[&reported.pid];
                prop_assert!(!process.zombie && reported.uid == me());
                let grouped = record
                    .roots
                    .iter()
                    .any(|root| process.group == root.pid || process.session == Some(root.pid));
                prop_assert!(grouped, "{reported:?} is reported without a root");
            }
        }

        /// When another process now holds a recorded kernel's number,
        /// anything grouped under that number belongs to the newcomer: no
        /// process is reported for it, and with none of the kernel's own
        /// processes still alive, none is signalled.
        #[test]
        fn a_reused_kernel_number_and_its_group_are_the_newcomers(
            rows in table(),
            old in identity(),
            members in prop::collection::vec(identity(), 0..4),
            newcomer in prop::sample::select(vec!["holder", "short"]),
            parent in prop_oneof![Just(1u32), PIDS],
        ) {
            let mut all = table_of(rows);
            let mut foreign = HashSet::new();
            if newcomer == "holder" {
                // A new process holds the number, leading its own group.
                all.insert(old.pid, Process {
                    identity: ProcessIdentity { birth: "newcomer".into(), ..old.clone() },
                    parent,
                    group: old.pid,
                    session: Some(old.pid),
                    zombie: false,
                });
            } else {
                // One only another user's short form can be read for.
                all.remove(&old.pid);
                foreign.insert(old.pid);
            }
            let mut record = Ownership { roots: vec![old], members, unverified: Vec::new() };
            let none_alive = !record.members.iter().any(|m| live(&all, m));
            refresh_with_liveness(&mut record, &all, &foreign, |id| live(&all, id)).unwrap();
            prop_assert!(record.unverified.is_empty(), "{:?}", record.unverified);
            if none_alive {
                prop_assert!(record.members.is_empty(), "{:?}", record.members);
            }
        }
    }
}
