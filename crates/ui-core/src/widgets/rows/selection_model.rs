//! The selection against the one it replaced: random operations on both, compared after
//! each one. `Reference` is `Selection` as of 0.4.0 (every selected id marked, no
//! inversion), copied unchanged apart from its name.
//!
//! A failure prints the seed, the case and the operations so far; rerun one seed with
//! `NOA_SELECTION_SEED=<seed> cargo test -p noa-gpui-core --lib selection_matches`.

use std::ops::Range;

use super::{Selection, SelectionMode};
use crate::event::Modifiers;
use crate::widgets::rows::RowSelectionChanged;

/// xorshift64*: deterministic from its seed, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    /// Lengths near the 64-id word edges and small ones, more often than others.
    fn len(&mut self) -> usize {
        match self.below(4) {
            0 => self.below(4),
            1 => [63, 64, 65, 127, 128, 129][self.below(6)],
            _ => self.below(300),
        }
    }

    fn shuffle(&mut self, v: &mut [usize]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }

    /// A displayed order over ids `0..len`, each id at most once: every id (as is,
    /// reversed or shuffled) or some of them (a filter).
    fn order(&mut self, len: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..len).collect();
        match self.below(5) {
            0 => {}
            1 => order.reverse(),
            2 => self.shuffle(&mut order),
            3 => {
                let keep = self.below(4) + 2;
                order.retain(|id| id % keep != 0);
            }
            _ => {
                self.shuffle(&mut order);
                order.truncate(self.below(len + 1));
            }
        }
        order
    }

    /// An id, sometimes past the end (asked for by callers with stale ids).
    fn id(&mut self, len: usize) -> usize {
        if self.chance(5) {
            len + self.below(3)
        } else {
            self.below(len.max(1))
        }
    }

    fn modifiers(&mut self) -> Modifiers {
        let (shift, command) = match self.below(4) {
            0 => (true, false),
            1 => (false, true),
            2 => (true, true),
            _ => (false, false),
        };
        Modifiers {
            shift,
            command,
            ..Default::default()
        }
    }
}

#[derive(Default)]
struct Reached {
    inverted: usize,
    unselected_while_inverted: usize,
    grown_while_inverted: usize,
    shrunk_while_inverted: usize,
    retained_while_inverted: usize,
    remapped_while_inverted: usize,
    selected_after_inverted: usize,
}

#[test]
fn selection_matches_the_one_it_replaced_under_random_operations() {
    let seeds: Range<u64> = match std::env::var("NOA_SELECTION_SEED") {
        Ok(seed) => {
            let seed = seed.parse().expect("a number");
            seed..seed + 1
        }
        Err(_) => 1..2001,
    };
    let mut reached = Reached::default();
    for seed in seeds {
        run(seed, &mut reached);
    }
    if std::env::var("NOA_SELECTION_SEED").is_err() {
        // The generator must reach the inverted marks and every operation on them, or
        // the comparison says nothing about them.
        let counts = [
            reached.inverted,
            reached.unselected_while_inverted,
            reached.grown_while_inverted,
            reached.shrunk_while_inverted,
            reached.retained_while_inverted,
            reached.remapped_while_inverted,
            reached.selected_after_inverted,
        ];
        assert!(counts.iter().all(|&n| n >= 20), "coverage {counts:?}");
    }
}

fn run(seed: u64, reached: &mut Reached) {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mode = match rng.below(6) {
        0 => SelectionMode::None,
        1 => SelectionMode::Single,
        _ => SelectionMode::Multiple,
    };
    let mut len = rng.len();
    let mut new = Selection::new(mode, len);
    let mut old = Reference::new(mode, len);
    let mut order = rng.order(len);
    let mut log: Vec<String> = vec![format!("new({mode:?}, {len}), order {order:?}")];
    for _ in 0..80 {
        let inverted = new.inverted;
        let (op, same) = match rng.below(14) {
            0 | 1 => {
                let pos = rng.below(order.len() + 1);
                let m = rng.modifiers();
                let op = format!("click({pos}, shift {}, command {})", m.shift, m.command);
                (op, new.click(&order, pos, m) == old.click(&order, pos, m))
            }
            2 => {
                let (pos, extend) = (rng.below(order.len() + 1), rng.chance(50));
                let op = format!("move_to({pos}, {extend})");
                (
                    op,
                    new.move_to(&order, pos, extend) == old.move_to(&order, pos, extend),
                )
            }
            3 | 4 => {
                // Cmd+A, more often with every id shown, as an unfiltered table has it.
                if rng.chance(60) {
                    order = (0..len).collect();
                    if rng.chance(50) {
                        rng.shuffle(&mut order);
                    }
                }
                let op = format!("select_all(order {order:?})");
                (op, new.select_all(&order) == old.select_all(&order))
            }
            5 => {
                let id = rng.chance(85).then(|| rng.id(len));
                new.set(id);
                old.set(id);
                (format!("set({id:?})"), true)
            }
            6 => {
                let ids: Vec<usize> = (0..rng.below(6)).map(|_| rng.id(len)).collect();
                new.set_many(ids.iter().copied());
                old.set_many(ids.iter().copied());
                (format!("set_many({ids:?})"), true)
            }
            7 => {
                new.clear();
                old.clear();
                ("clear".into(), true)
            }
            8 => {
                let id = rng.id(len);
                reached.unselected_while_inverted += usize::from(inverted && new.is_selected(id));
                new.unselect(id);
                old.unselect(id);
                (format!("unselect({id})"), true)
            }
            9 => {
                let (k, r) = (rng.below(4) + 2, rng.below(2));
                reached.retained_while_inverted += usize::from(inverted);
                new.retain(|id| id % k != r);
                old.retain(|id| id % k != r);
                (format!("retain(id % {k} != {r})"), true)
            }
            10 => {
                let to = match rng.below(3) {
                    0 => len + rng.below(70),
                    1 => rng.below(len + 1),
                    _ => rng.len(),
                };
                reached.grown_while_inverted += usize::from(inverted && to > len);
                reached.shrunk_while_inverted += usize::from(inverted && to < len);
                new.resize(to);
                old.resize(to);
                len = to;
                order.retain(|&id| id < len);
                (format!("resize({to})"), true)
            }
            11 => {
                // Renumber: some ids gone, the rest in a new place among `to` ids.
                let to = rng.len().max(1);
                let mut places: Vec<usize> = (0..to).collect();
                rng.shuffle(&mut places);
                let map: Vec<Option<usize>> = (0..len)
                    .map(|i| places.get(i).copied().filter(|_| rng.chance(80)))
                    .collect();
                reached.remapped_while_inverted += usize::from(inverted);
                new.remap(to, &map);
                old.remap(to, &map);
                len = to;
                order = rng.order(len);
                (format!("remap({to}, {map:?}), order {order:?}"), true)
            }
            _ => {
                order = rng.order(len);
                (format!("order {order:?}"), true)
            }
        };
        log.push(op);
        reached.inverted += usize::from(!inverted && new.inverted);
        reached.selected_after_inverted += usize::from(inverted && new.inverted);
        let fail = |what: &str| panic!("seed {seed}: {what} differs after\n{}", log.join("\n"));
        if !same {
            fail("the returned value");
        }
        if new.count() != old.count() {
            fail(&format!("count ({} vs {})", new.count(), old.count()));
        }
        if new.ids() != old.ids() {
            fail(&format!("ids ({:?} vs {:?})", new.ids(), old.ids()));
        }
        if (0..len + 3).any(|id| new.is_selected(id) != old.is_selected(id)) {
            fail("is_selected");
        }
        if (new.anchor, new.lead) != (old.anchor, old.lead) {
            fail("the anchor or lead");
        }
        if new.message() != old.message() {
            fail("the message");
        }
        if new.lead_position(&order) != old.lead_position(&order)
            || (new.anchor_at, new.lead_at) != (old.anchor_at, old.lead_at)
        {
            fail("the lead's position");
        }
        // The touched span still holds every id marked `true`.
        let (start, end) = new.touched;
        if (0..len).any(|id| new.marks[id] && !(start..end).contains(&id)) {
            fail("the touched span");
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Reference {
    pub mode: SelectionMode,
    marks: Vec<bool>,
    count: usize,
    /// Every marked id is in `touched.0..touched.1` (empty: none is), so clearing a
    /// selection of a few rows of 100,000 does not go through them all.
    touched: (usize, usize),
    /// Where a Shift range starts (an id).
    anchor: Option<usize>,
    /// The row acted on last (an id).
    pub lead: Option<usize>,
    /// Where `anchor` and `lead` were last seen in the displayed order. Only hints: the
    /// order may have changed since, so they are checked before use (see `position`).
    anchor_at: usize,
    lead_at: usize,
}

impl Reference {
    pub fn new(mode: SelectionMode, len: usize) -> Self {
        Self {
            mode,
            marks: vec![false; len],
            ..Default::default()
        }
    }

    /// Grow or shrink to `len` ids, dropping selected ids past the end.
    pub fn resize(&mut self, len: usize) {
        if len < self.marks.len() {
            let (start, end) = self.touched;
            let gone = start.max(len)..end.max(len);
            self.count -= self.marks[gone].iter().filter(|&&m| m).count();
            self.touched = (start.min(len), end.min(len));
        }
        self.marks.resize(len, false);
        if self.lead.is_some_and(|id| id >= len) {
            self.lead = None;
        }
        if self.anchor.is_some_and(|id| id >= len) {
            self.anchor = None;
        }
    }

    pub fn is_selected(&self, id: usize) -> bool {
        self.marks.get(id).copied().unwrap_or(false)
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Selected ids in ascending order.
    pub fn ids(&self) -> Vec<usize> {
        if self.count == 0 {
            return Vec::new();
        }
        let (start, end) = self.touched;
        (start..end).filter(|&id| self.marks[id]).collect()
    }

    pub fn message(&self) -> RowSelectionChanged {
        RowSelectionChanged {
            lead: self.lead,
            count: self.count,
        }
    }

    fn mark(&mut self, id: usize, on: bool) {
        if let Some(m) = self.marks.get_mut(id)
            && *m != on
        {
            *m = on;
            if on {
                self.count += 1;
                self.touch(id..id + 1);
            } else {
                self.count -= 1;
            }
        }
    }

    /// Mark `ids`, widening the touched span once rather than for each id: to just
    /// those ids when there are a few, to every id otherwise.
    fn mark_all(&mut self, ids: &[usize]) {
        let len = self.marks.len();
        let valid = ids.iter().copied().filter(|&id| id < len);
        match (ids.len() <= 64).then(|| valid.clone().min().zip(valid.max())) {
            Some(None) => return,
            Some(Some((min, max))) => self.touch(min..max + 1),
            None => self.touch(0..len),
        }
        for &id in ids {
            if let Some(m) = self.marks.get_mut(id)
                && !*m
            {
                *m = true;
                self.count += 1;
            }
        }
    }

    fn touch(&mut self, range: Range<usize>) {
        let (start, end) = self.touched;
        self.touched = if start < end {
            (start.min(range.start), end.max(range.end))
        } else {
            (range.start, range.end)
        };
    }

    /// The ids were renumbered (a hierarchy changed shape): `map[old]` is the new id of
    /// old id `old`, `None` when it is gone. There are `len` ids now.
    pub fn remap(&mut self, len: usize, map: &[Option<usize>]) {
        let new = |id: usize| map.get(id).copied().flatten();
        let ids: Vec<usize> = self.ids().into_iter().filter_map(new).collect();
        let (anchor, lead) = (self.anchor.and_then(new), self.lead.and_then(new));
        self.marks = vec![false; len];
        self.count = 0;
        self.touched = (0, 0);
        self.mark_all(&ids);
        self.anchor = anchor;
        self.lead = lead;
    }

    /// Unselect `id` (the lead and anchor stay).
    pub fn unselect(&mut self, id: usize) {
        self.mark(id, false);
    }

    /// Unselect the ids `keep` refuses, and forget an anchor or lead it refuses.
    pub fn retain(&mut self, keep: impl Fn(usize) -> bool) {
        if self.count > 0 {
            for id in self.touched.0..self.touched.1 {
                if self.marks[id] && !keep(id) {
                    self.mark(id, false);
                }
            }
        }
        if self.anchor.is_some_and(|id| !keep(id)) {
            self.anchor = None;
        }
        if self.lead.is_some_and(|id| !keep(id)) {
            self.lead = None;
        }
    }

    pub fn clear(&mut self) {
        if self.count > 0 {
            let (start, end) = self.touched;
            self.marks[start..end].fill(false);
            self.count = 0;
        }
        self.touched = (0, 0);
    }

    /// Select only `id` (or nothing), making it the anchor and lead.
    pub fn set(&mut self, id: Option<usize>) {
        if self.mode == SelectionMode::None {
            return;
        }
        let id = id.filter(|&id| id < self.marks.len());
        self.clear();
        if let Some(id) = id {
            self.mark(id, true);
        }
        self.anchor = id;
        self.lead = id;
    }

    /// Select `ids` (in Multiple mode; only the last one otherwise).
    pub fn set_many(&mut self, ids: impl IntoIterator<Item = usize>) {
        let ids: Vec<usize> = ids
            .into_iter()
            .filter(|&id| id < self.marks.len())
            .collect();
        if self.mode != SelectionMode::Multiple {
            self.set(ids.last().copied());
            return;
        }
        self.clear();
        for &id in &ids {
            self.mark(id, true);
        }
        self.anchor = ids.first().copied();
        self.lead = ids.last().copied();
    }

    /// The displayed position of `id`. `order` holds each id once, so a `hint` that
    /// still points at `id` is its position; otherwise the order is searched.
    fn position(order: &[usize], id: Option<usize>, hint: usize) -> Option<usize> {
        let id = id?;
        if order.get(hint) == Some(&id) {
            return Some(hint);
        }
        order.iter().position(|&o| o == id)
    }

    pub fn lead_position(&self, order: &[usize]) -> Option<usize> {
        Self::position(order, self.lead, self.lead_at)
    }

    fn shown_at(&mut self, pos: usize) {
        self.anchor_at = pos;
        self.lead_at = pos;
    }

    fn select_range(&mut self, order: &[usize], a: usize, b: usize) {
        self.clear();
        let (lo, hi) = (a.min(b), a.max(b));
        self.mark_all(&order[lo..=hi.min(order.len() - 1)]);
    }

    /// A click on position `pos`. Returns whether the selection changed.
    pub fn click(&mut self, order: &[usize], pos: usize, modifiers: Modifiers) -> bool {
        let Some(&id) = order.get(pos) else {
            return false;
        };
        match self.mode {
            SelectionMode::None => false,
            SelectionMode::Single => {
                let changed = !self.is_selected(id) || self.count != 1;
                self.set(Some(id));
                self.shown_at(pos);
                changed
            }
            SelectionMode::Multiple => {
                if modifiers.command {
                    let on = !self.is_selected(id);
                    self.mark(id, on);
                    self.anchor = Some(id);
                    self.lead = Some(id);
                    self.shown_at(pos);
                } else if modifiers.shift
                    && let Some(anchor) = Self::position(order, self.anchor, self.anchor_at)
                {
                    self.select_range(order, anchor, pos);
                    self.lead = Some(id);
                    self.anchor_at = anchor;
                    self.lead_at = pos;
                } else {
                    if self.count == 1 && self.is_selected(id) {
                        self.anchor = Some(id);
                        self.lead = Some(id);
                        self.shown_at(pos);
                        return false;
                    }
                    self.set(Some(id));
                    self.shown_at(pos);
                }
                true
            }
        }
    }

    /// Move the lead to `pos`; `extend` (Shift) grows the range from the anchor.
    pub fn move_to(&mut self, order: &[usize], pos: usize, extend: bool) -> bool {
        let Some(&id) = order.get(pos) else {
            return false;
        };
        if self.mode == SelectionMode::None {
            return false;
        }
        if extend
            && self.mode == SelectionMode::Multiple
            && let Some(anchor) = Self::position(order, self.anchor, self.anchor_at)
        {
            self.select_range(order, anchor, pos);
            self.lead = Some(id);
            self.anchor_at = anchor;
            self.lead_at = pos;
        } else {
            if self.count == 1 && self.is_selected(id) {
                return false;
            }
            self.set(Some(id));
            self.shown_at(pos);
        }
        true
    }

    /// Cmd+A. Returns whether anything changed.
    pub fn select_all(&mut self, order: &[usize]) -> bool {
        if self.mode != SelectionMode::Multiple || self.count == order.len() {
            return false;
        }
        self.mark_all(order);
        if self.anchor.is_none() {
            self.anchor = order.first().copied();
            self.lead = self.anchor;
            self.shown_at(0);
        }
        true
    }
}
