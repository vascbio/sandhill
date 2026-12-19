use proptest::prelude::*;
use proptest::sample::Index;

use super::*;

fn member(id: &str, created_ms: i64, turns: &[&str]) -> Member {
    Member {
        id: id.into(),
        created_ms,
        turns: turns.iter().map(|t| t.to_string()).collect(),
    }
}

#[test]
fn one_conversation_has_no_versions() {
    let members = [member("o", 1, &["a", "b"])];
    assert!(parts(&members, 0).is_empty());
    assert_eq!(sides(&members, 0, 1).unwrap().count(), (1, 1));
    assert_eq!(sides(&members, 0, 2), None);
}

#[test]
fn an_edited_second_message_parts_there() {
    // GSE52778: "which design?" asked again with the donor as its own
    // baseline, as version 2.
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["a", "b2"])];
    let from_first = parts(&members, 0);
    assert_eq!(from_first.len(), 1);
    assert_eq!(from_first[0].0, 1);
    assert_eq!(from_first[0].1.sides, vec![vec![0], vec![1]]);
    assert_eq!(from_first[0].1.count(), (1, 2));
    let from_second = parts(&members, 1);
    assert_eq!(from_second[0].0, 1);
    assert_eq!(from_second[0].1.count(), (2, 2));
}

#[test]
fn an_edited_first_message_parts_at_the_start() {
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["c"])];
    let found = parts(&members, 1);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, 0);
    assert_eq!(found[0].1.count(), (2, 2));
}

#[test]
fn a_version_of_a_version_parts_twice() {
    // v1 changed o's second message and went on; v2 changed v1's third.
    let members = [
        member("o", 1, &["a", "b", "c"]),
        member("v1", 2, &["a", "x", "y"]),
        member("v2", 3, &["a", "x", "z"]),
    ];
    let found = parts(&members, 2);
    assert_eq!(found.len(), 2);
    // At the second message: o's, and the one v1 and v2 share.
    assert_eq!(found[0].0, 1);
    assert_eq!(found[0].1.sides, vec![vec![0], vec![1, 2]]);
    assert_eq!(found[0].1.mine, 1);
    // At the third: v1's and v2's own.
    assert_eq!(found[1].0, 2);
    assert_eq!(found[1].1.sides, vec![vec![1], vec![2]]);
    // o parts only at the second message: its third is its own.
    let from_first = parts(&members, 0);
    assert_eq!(from_first.len(), 1);
    assert_eq!(from_first[0].0, 1);
}

#[test]
fn a_version_is_removed_at_its_own_message() {
    // GSE52778: the second question asked again (v), then the first
    // message changed from v (w). v shares the first message with o, so
    // removing v asks under the second, where it stands alone, and o
    // shows.
    let members = [
        member("o", 1, &["hello", "ask"]),
        member("v", 2, &["hello", "ask2", "stream"]),
        member("w", 3, &["french"]),
    ];
    let (at, own) = own_part(&members, 1).unwrap();
    assert_eq!(at, 1);
    assert_eq!(own.sides, vec![vec![0], vec![1]]);
    assert_eq!(own.count(), (2, 2));
    assert_eq!(own_part(&members, 2).unwrap().0, 0);
    assert_eq!(own_part(&members, 0).unwrap().0, 1);
    assert_eq!(own_part(&members[..1], 0), None);
}

#[test]
fn a_version_being_made_shows_once_its_message_is_in() {
    // Its copy holds only the first message so far.
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["a"])];
    assert!(parts(&members, 0).is_empty());
}

#[test]
fn a_side_opens_on_the_version_shown_last_else_the_newest() {
    let members = [
        member("o", 1, &["a", "b", "c"]),
        member("v1", 2, &["a", "x", "y"]),
        member("v2", 3, &["a", "x", "z"]),
    ];
    let side = [1, 2];
    assert_eq!(pick(&members, &side, &|_| None), 2);
    assert_eq!(pick(&members, &side, &|id| (id == "v1").then_some(50)), 1);
    assert_eq!(
        pick(&members, &side, &|id| match id {
            "v1" => Some(50),
            "v2" => Some(70),
            _ => None,
        }),
        2
    );
}

/// GSE52778: the design asked again with the donor as its own baseline.
/// The first message and its reply are drawn once; each version's second
/// message has a lane, version 2's hanging from the first reply.
#[test]
fn the_map_draws_what_versions_share_once() {
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["a", "b2"])];
    let m = map(&members);
    assert_eq!((m.lanes, m.rows, m.dots.len()), (2, 4, 6));
    assert_eq!(m.dots[0].versions, vec![0, 1]);
    assert_eq!(m.dots[1].versions, vec![0, 1]);
    assert!(m.dots[0].asked && !m.dots[1].asked);
    assert_eq!((m.dots[2].lane, m.dots[2].row), (0, 2));
    assert_eq!((m.dots[4].lane, m.dots[4].row), (1, 2));
    assert!(m.lines.contains(&(1, 2)));
    assert!(m.lines.contains(&(1, 4)));
    assert_eq!((m.lane_of(0), m.lane_of(1)), (Some(0), Some(1)));
    assert_eq!(counted(&members), 2);
}

/// An edited first message is a second start, joined to nothing (the
/// plan's section 7, as KokonutUI draws it).
#[test]
fn an_edited_first_message_is_a_second_start() {
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["c"])];
    let m = map(&members);
    assert_eq!(m.lanes, 2);
    let c = m
        .dots
        .iter()
        .position(|d| d.turn == "c" && d.asked)
        .unwrap();
    assert_eq!((m.dots[c].lane, m.dots[c].row), (1, 0));
    assert!(!m.lines.iter().any(|(_, to)| *to == c));
}

/// A version whose own message was taken out repeats the start of
/// another: it adds no lane, and isn't counted.
#[test]
fn a_version_with_no_message_of_its_own_adds_no_lane() {
    let members = [member("o", 1, &["a", "b"]), member("v", 2, &["a"])];
    let m = map(&members);
    assert_eq!((m.lanes, m.dots.len()), (1, 4));
    assert_eq!(counted(&members), 1);
    // And one that goes on from the end of a lane goes on in it.
    let members = [member("o", 1, &["a"]), member("v", 2, &["a", "b"])];
    assert_eq!(map(&members).lanes, 1);
    // Unless the lane goes on already: then it has its own.
    let members = [
        member("o", 1, &["a"]),
        member("v", 2, &["a", "b"]),
        member("w", 3, &["a", "c"]),
    ];
    assert_eq!(map(&members).lanes, 2);
}

/// Versions as Sandhill makes them: a first conversation, then versions
/// each made from one already there, changing one of its messages: it
/// keeps the messages before that one and adds its own.
fn versions() -> impl Strategy<Value = Vec<Member>> {
    (
        1usize..5,
        prop::collection::vec((any::<Index>(), any::<Index>(), 1usize..4), 0..7),
    )
        .prop_map(|(first, made)| {
            let mut next = 0;
            let mut turn = || {
                next += 1;
                format!("t{next}")
            };
            let mut members = vec![Member {
                id: "m0".into(),
                created_ms: 0,
                turns: (0..first).map(|_| turn()).collect(),
            }];
            for (from, at, added) in made {
                let source = &members[from.index(members.len())];
                let at = at.index(source.turns.len());
                let mut turns = source.turns[..at].to_vec();
                turns.extend((0..added).map(|_| turn()));
                members.push(Member {
                    id: format!("m{}", members.len()),
                    created_ms: members.len() as i64,
                    turns,
                });
            }
            members
        })
}

proptest! {
    /// Under any message of any version, the sides hold every version
    /// that shares the messages before it and has one there, each once,
    /// one side per different message, with the version shown on its own.
    #[test]
    fn every_version_is_on_one_side_of_a_message(
        members in versions(),
        shown in any::<Index>(),
        at in any::<Index>(),
    ) {
        let shown = shown.index(members.len());
        let at = at.index(members[shown].turns.len());
        let found = sides(&members, shown, at).expect("a message there");
        prop_assert!(found.sides[found.mine].contains(&shown));
        let mut seen = Vec::new();
        for side in &found.sides {
            prop_assert!(!side.is_empty());
            let turn = &members[side[0]].turns[at];
            for &i in side {
                prop_assert!(!seen.contains(&i));
                seen.push(i);
                prop_assert_eq!(&members[i].turns[at], turn);
                prop_assert!(shared(&members[shown].turns, &members[i].turns) >= at);
            }
        }
        for (i, member) in members.iter().enumerate() {
            let belongs = member.turns.len() > at
                && shared(&members[shown].turns, &member.turns) >= at;
            prop_assert_eq!(seen.contains(&i), belongs);
        }
    }

    /// Every version of a conversation has a message of its own: the last
    /// place it parts, where no other version is on its side. Remove
    /// Version… asks there, so it never takes a message another version
    /// still shows.
    #[test]
    fn every_version_stands_alone_at_its_own_message(
        members in versions(),
        shown in any::<Index>(),
    ) {
        let shown = shown.index(members.len());
        match own_part(&members, shown) {
            None => prop_assert_eq!(members.len(), 1),
            Some((at, own)) => {
                prop_assert_eq!(&own.sides[own.mine], &vec![shown]);
                prop_assert!(parts(&members, shown).iter().all(|(k, _)| *k <= at));
            }
        }
    }

    /// The map draws every version whole: its messages in order, each above
    /// its reply, every one joined to the one before; no two dots in one
    /// place; and a lane for each different end.
    #[test]
    fn the_map_draws_every_version_whole(members in versions()) {
        let m = map(&members);
        let mut places = std::collections::HashSet::new();
        for d in &m.dots {
            prop_assert!(places.insert((d.lane, d.row)));
            prop_assert!(d.lane < m.lanes && d.row < m.rows);
        }
        for (i, member) in members.iter().enumerate() {
            let mine: Vec<usize> = (0..m.dots.len())
                .filter(|&k| m.dots[k].versions.contains(&i))
                .collect();
            prop_assert_eq!(mine.len(), 2 * member.turns.len());
            for (d, turn) in member.turns.iter().enumerate() {
                let (asked, reply) = (mine[2 * d], mine[2 * d + 1]);
                prop_assert_eq!(&m.dots[asked].turn, turn);
                prop_assert!(m.dots[asked].asked && !m.dots[reply].asked);
                prop_assert_eq!(m.dots[asked].row, 2 * d);
                prop_assert_eq!(m.dots[reply].row, 2 * d + 1);
                prop_assert!(m.lines.contains(&(asked, reply)));
                if d > 0 {
                    prop_assert!(m.lines.contains(&(mine[2 * d - 1], asked)));
                }
            }
        }
        let mut ends: Vec<&[String]> = members
            .iter()
            .map(|x| x.turns.as_slice())
            .filter(|t| {
                !members
                    .iter()
                    .any(|o| o.turns.len() > t.len() && o.turns.starts_with(t))
            })
            .collect();
        ends.sort();
        ends.dedup();
        prop_assert_eq!(m.lanes, ends.len());
        prop_assert_eq!(counted(&members), ends.len());
    }

    /// The arrows count the same from every side: switching to another
    /// version of a message and looking again shows the same versions,
    /// with that one's side as the one shown.
    #[test]
    fn the_arrows_agree_from_every_side(
        members in versions(),
        shown in any::<Index>(),
        at in any::<Index>(),
    ) {
        let shown = shown.index(members.len());
        let at = at.index(members[shown].turns.len());
        let here = sides(&members, shown, at).expect("a message there");
        for (n, side) in here.sides.iter().enumerate() {
            for &other in side {
                let there = sides(&members, other, at).expect("a message there");
                prop_assert_eq!(&there.sides, &here.sides);
                prop_assert_eq!(there.mine, n);
            }
        }
    }
}
