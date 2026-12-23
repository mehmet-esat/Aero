use aero_core::ids::{GroupId, TabId};
use aero_core::tabs::{TabState, Tabs};

fn urls(t: &Tabs) -> Vec<String> {
    t.iter().map(|x| x.url.clone()).collect()
}

#[test]
fn first_tab_becomes_active() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    assert_eq!(t.active().map(|x| x.id), Some(a));
    assert_eq!(t.active().unwrap().state, TabState::NewTab);
}

#[test]
fn open_inserts_right_of_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    t.activate(a);
    t.open(Some("c".into()), true);
    assert_eq!(urls(&t), ["a", "c", "b"]);
}

#[test]
fn open_background_keeps_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), false);
    assert_eq!(t.active().unwrap().id, a);
}

#[test]
fn close_active_picks_right_then_left() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    let c = t.open(Some("c".into()), true);
    t.activate(b);
    assert_eq!(t.close(b), Some(c));
    assert_eq!(t.close(c), Some(a));
}

#[test]
fn close_inactive_keeps_active() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    assert_eq!(t.close(a), Some(b));
}

#[test]
fn close_last_tab_returns_none() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    assert_eq!(t.close(a), None);
    assert!(t.active().is_none());
}

#[test]
fn reopen_closed_restores_url_and_index() {
    let mut t = Tabs::default();
    t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.open(Some("c".into()), true);
    t.close(b);
    let r = t.reopen_closed().unwrap();
    assert_eq!(urls(&t), ["a", "b", "c"]);
    assert_eq!(t.active().unwrap().id, r);
    assert_eq!(t.active().unwrap().state, TabState::Live);
}

#[test]
fn reopen_keeps_at_most_25() {
    let mut t = Tabs::default();
    for i in 0..30 {
        let id = t.open(Some(format!("u{i}")), true);
        t.close(id);
    }
    let mut n = 0;
    while t.reopen_closed().is_some() {
        n += 1;
    }
    assert_eq!(n, 25);
}

#[test]
fn ids_are_unique() {
    let mut t = Tabs::default();
    let a = t.open(None, true);
    t.close(a);
    let b = t.open(None, true);
    assert_ne!(a, b);
}

#[test]
fn move_before_reorders() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    let c = t.open(Some("c".into()), true);
    t.move_before(a, None, None);
    assert_eq!(urls(&t), ["b", "c", "a"]);
    t.move_before(a, Some(c), None);
    assert_eq!(urls(&t), ["b", "a", "c"]);
    t.move_before(a, Some(a), None);
    assert_eq!(urls(&t), ["b", "a", "c"]);
}

#[test]
fn pinned_tabs_stay_left_on_move() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    t.open(Some("b".into()), true);
    let c = t.open(Some("c".into()), true);
    t.set_pinned(c, true);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    // An unpinned tab cannot go left of a pinned one, nor a pinned one right.
    t.move_before(a, Some(c), None);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    t.move_before(c, None, None);
    assert_eq!(urls(&t), ["c", "a", "b"]);
    t.set_pinned(c, false);
    assert!(t.iter().all(|x| !x.pinned));
}

#[test]
fn new_tab_opens_after_the_pinned_ones() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.set_pinned(a, true);
    t.set_pinned(b, true);
    t.activate(a);
    t.open(Some("c".into()), true);
    assert_eq!(urls(&t), ["a", "b", "c"]);
}

#[test]
fn step_wraps_around() {
    let mut t = Tabs::default();
    let a = t.open(Some("a".into()), true);
    let b = t.open(Some("b".into()), true);
    t.step(true);
    assert_eq!(t.active().unwrap().id, a);
    t.step(false);
    assert_eq!(t.active().unwrap().id, b);
}

#[test]
fn restored_tabs_sleep_and_do_not_steal_focus() {
    let mut t = Tabs::default();
    t.restore("a".into(), "A".into(), true);
    let b = t.restore("b".into(), "B".into(), false);
    assert_eq!(urls(&t), ["a", "b"]);
    assert!(t.iter().all(|x| x.state == TabState::Sleeping));
    assert!(t.active().is_none());
    t.activate(b);
    assert_eq!(t.active().unwrap().title, "B");
}

#[test]
fn settings_page_never_becomes_a_web_tab() {
    let mut t = Tabs::default();
    let id = t.open(Some("aero://settings".into()), true);
    assert_eq!(t.get(id).unwrap().state, TabState::Settings);
    assert!(!t.get(id).unwrap().state.is_web());
    t.close(id);
    let again = t.reopen_closed().unwrap();
    assert_eq!(t.get(again).unwrap().state, TabState::Settings);
    let restored = t.restore("aero://settings".into(), String::new(), false);
    assert_eq!(t.get(restored).unwrap().state, TabState::Settings);
}

/// Tabs named a, b, c …, the last one active.
fn some(n: u8) -> (Tabs, Vec<TabId>) {
    let mut t = Tabs::default();
    let ids = (0..n).map(|i| t.open(Some(char::from(b'a' + i).to_string()), true)).collect();
    (t, ids)
}

/// `a(bc)d`: brackets around each group, `=` between two tabs side by side.
fn picture(t: &Tabs) -> String {
    let (mut out, mut before) = (String::new(), None);
    for x in t.iter() {
        if x.group != before {
            out += if before.is_some() { ")" } else { "" };
            out += if x.group.is_some() { "(" } else { "" };
        }
        out += &x.url;
        out += if t.split(x.id).is_some_and(|s| s.left == x.id) { "=" } else { "" };
        before = x.group;
    }
    out + if before.is_some() { ")" } else { "" }
}

fn group(t: &mut Tabs, ids: &[TabId]) -> GroupId {
    let g = t.new_group(ids[0], "G".into(), 0).unwrap();
    ids[1..].iter().for_each(|id| t.join(*id, g));
    g
}

#[test]
fn a_group_keeps_its_tabs_together() {
    let (mut t, id) = some(5);
    let g = group(&mut t, &[id[1], id[3]]);
    assert_eq!(picture(&t), "a(bd)ce");
    // Between its tabs one either joins or goes past.
    t.move_before(id[0], Some(id[3]), None);
    assert_eq!(picture(&t), "(bd)ace");
    t.move_before(id[0], Some(id[3]), Some(g));
    assert_eq!(picture(&t), "(bad)ce");
    t.leave_group(id[0]);
    assert_eq!(picture(&t), "(bd)ace");
    t.move_group_before(g, None);
    assert_eq!(picture(&t), "ace(bd)");
    t.move_before(id[3], Some(id[0]), None);
    assert_eq!(picture(&t), "dace(b)");
    t.close(id[1]);
    assert!(t.groups().is_empty());
}

#[test]
fn a_group_can_be_dissolved_and_its_tabs_pinned() {
    let (mut t, id) = some(3);
    let g = group(&mut t, &id);
    t.set_pinned(id[2], true);
    assert_eq!(picture(&t), "c(ab)");
    t.dissolve(g);
    assert_eq!(picture(&t), "cab");
    assert!(t.group(g).is_none());
}

#[test]
fn links_open_in_the_group_and_new_tabs_beside_it() {
    let (mut t, id) = some(3);
    group(&mut t, &id[..2]);
    t.open_from(id[0], "x".into(), false);
    assert_eq!(picture(&t), "(axb)c");
    t.activate(id[0]);
    t.open(Some("y".into()), true);
    assert_eq!(picture(&t), "(axb)yc");
}

#[test]
fn a_collapsed_group_never_hides_the_active_tab() {
    let (mut t, id) = some(4);
    let g = group(&mut t, &id[1..3]);
    t.activate(id[2]);
    t.set_collapsed(g, true);
    assert_eq!(t.active().unwrap().id, id[3], "the next one that is seen");
    t.step(true);
    assert_eq!(t.active().unwrap().id, id[0]);
    t.step(true);
    assert_eq!(t.active().unwrap().id, id[3], "the hidden ones are passed over");
    t.close(id[3]);
    assert_eq!(t.active().unwrap().id, id[0]);
    assert!(t.group(g).unwrap().collapsed);
    t.close(id[0]);
    assert!(!t.group(g).unwrap().collapsed, "nothing else is left");
    t.set_collapsed(g, true);
    assert_eq!(t.active().unwrap().state, TabState::NewTab);
    assert!(t.group(g).unwrap().collapsed);
    t.activate(id[1]);
    assert!(!t.group(g).unwrap().collapsed);
}

#[test]
fn two_tabs_side_by_side_stay_together() {
    let (mut t, id) = some(4);
    t.set_side_by_side(id[0], id[2], 0.5);
    assert_eq!(picture(&t), "a=cbd");
    assert_eq!(t.partner(id[2]), Some(id[0]));
    t.move_before(id[2], None, None);
    assert_eq!(picture(&t), "bda=c");
    t.move_before(id[1], Some(id[2]), None);
    assert_eq!(picture(&t), "da=cb", "not between the two");
    t.swap_sides(id[0]);
    assert_eq!(picture(&t), "dc=ab");
    let g = t.new_group(id[0], String::new(), 1).unwrap();
    assert_eq!(picture(&t), "d(c=a)b");
    t.join(id[1], g);
    t.set_side_by_side(id[1], id[3], 0.5);
    assert_eq!(picture(&t), "(c=ab=d)");
    t.set_side_by_side(id[0], id[1], 0.5);
    assert_eq!(picture(&t), "(ca=bd)", "each has one partner at most");
    t.end_split(id[1]);
    assert_eq!(picture(&t), "(cabd)");
}

#[test]
fn closing_one_of_two_leaves_the_other_in_front() {
    let (mut t, id) = some(3);
    t.set_side_by_side(id[0], id[1], 0.7);
    assert!(!t.is_shown(id[0]));
    t.activate(id[1]);
    assert!(t.is_shown(id[0]) && t.is_shown(id[1]) && !t.is_shown(id[2]));
    assert_eq!(t.split(id[1]).unwrap().share, 0.7);
    t.set_share(id[1], 0.05);
    assert_eq!(t.split(id[0]).unwrap().share, 0.2);
    assert_eq!(t.close(id[1]), Some(id[0]));
    assert_eq!(t.split(id[0]), None);
}

/// Whatever is done to the tabs, in any order.
#[test]
fn the_order_always_holds() {
    let mut seed = 7u64;
    let mut any = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n.max(1)
    };
    for _ in 0..300 {
        let mut t = Tabs::default();
        t.open(None, true);
        for step in 0..60 {
            let ids: Vec<TabId> = t.iter().map(|x| x.id).collect();
            let one = ids[any(ids.len())];
            let other = ids[any(ids.len())];
            let g = t.groups().get(any(t.groups().len())).map(|g| g.id);
            let done = any(16);
            match done {
                0 | 1 => _ = t.open(Some(format!("{step}")), any(2) == 0),
                2 => _ = t.open_from(one, format!("{step}"), any(2) == 0),
                3 if ids.len() > 1 => _ = t.close(one),
                4 => _ = t.reopen_closed(),
                5 => t.set_pinned(one, any(2) == 0),
                6 => _ = t.new_group(one, String::new(), 0),
                7 => t.set_side_by_side(one, other, 0.5),
                8 => t.swap_sides(one),
                9 => t.move_before(one, (any(4) > 0).then_some(other), g.filter(|_| any(2) == 0)),
                10 => t.leave_group(one),
                11 => t.activate(one),
                12 => t.step(any(2) == 0),
                _ => match g {
                    Some(g) if done == 13 => t.move_group_before(g, Some(other)),
                    Some(g) if done == 14 => t.join(one, g),
                    Some(g) => t.set_collapsed(g, any(2) == 0),
                    None => {}
                },
            }
            let list: Vec<_> = t.iter().collect();
            assert!(list.is_sorted_by_key(|x| !x.pinned), "pinned ones first after {done}");
            assert!(list.iter().all(|x| !x.pinned || x.group.is_none()));
            for g in t.groups() {
                let at: Vec<usize> = (0..list.len()).filter(|i| list[*i].group == Some(g.id)).collect();
                assert!(!at.is_empty() && at.windows(2).all(|w| w[1] == w[0] + 1), "group torn apart by {done}");
            }
            for (i, x) in list.iter().enumerate() {
                assert!(x.group.is_none_or(|g| t.group(g).is_some()));
                if let Some(s) = t.split(x.id).filter(|s| s.left == x.id) {
                    assert_eq!(list[i + 1].id, s.right, "two torn apart by {done}");
                    assert_eq!((x.group, x.pinned), (list[i + 1].group, list[i + 1].pinned));
                }
            }
            assert!(!t.is_hidden(t.active().unwrap()), "active tab hidden by {done}");
        }
    }
}

#[test]
fn a_tab_goes_to_another_window_with_its_number() {
    let (mut here, mut there) = (Tabs::default(), Tabs::numbered_from(1 << 32));
    let a = here.open(Some("a".into()), true);
    let b = here.open(Some("b".into()), true);
    let group = here.new_group(b, "g".into(), 1).unwrap();
    let x = there.open(Some("x".into()), true);
    assert!(x.0 > 1 << 32);

    there.take_in(here.give(b).unwrap(), Some(x));
    assert_eq!(urls(&here), ["a"]);
    assert_eq!(here.active().unwrap().id, a);
    assert!(here.group(group).is_none());
    assert_eq!(urls(&there), ["b", "x"]);
    assert_eq!(there.active().unwrap().id, b);
    assert_eq!(there.active().unwrap().group, None);
    assert!(here.give(b).is_none());
}

#[test]
fn two_side_by_side_stay_so_in_another_window() {
    let (mut here, mut there) = (Tabs::default(), Tabs::numbered_from(1 << 32));
    let a = here.open(Some("a".into()), true);
    let b = here.open(Some("b".into()), true);
    here.set_side_by_side(a, b, 0.3);
    there.take_in(here.give(b).unwrap(), None);
    assert!(here.is_empty() && here.active().is_none());
    assert_eq!(there.split(a).map(|s| (s.left, s.right, s.share)), Some((a, b, 0.3)));
}

#[test]
fn a_pinned_tab_stays_among_the_pinned() {
    let (mut here, mut there) = (Tabs::default(), Tabs::numbered_from(1 << 32));
    let a = here.open(Some("a".into()), true);
    here.set_pinned(a, true);
    there.open(Some("x".into()), true);
    there.take_in(here.give(a).unwrap(), None);
    assert_eq!(urls(&there), ["a", "x"]);
}

#[test]
fn tabs_of_a_closed_window_can_be_reopened() {
    let (mut here, mut gone) = (Tabs::default(), Tabs::numbered_from(1 << 32));
    here.open(Some("a".into()), true);
    let b = gone.open(Some("b".into()), true);
    gone.open(Some("c".into()), true);
    gone.open(None, true);
    gone.close(b);
    here.inherit(gone);
    let reopened: Vec<TabId> = std::iter::from_fn(|| here.reopen_closed()).collect();
    assert_eq!(reopened.len(), 2);
    assert_eq!(urls(&here), ["a", "b", "c"]);
}
