//! Finds the same things in two frames among several that look the same.

/// A partner may be so many times as far away as the nearest candidate.
/// Anything farther has more likely just come into view.
const FARTHEST: f32 = 2.0;

struct Pair {
    apart: f32,
    new: usize,
    old: usize,
}

/// Reused buffers for pairing draw groups without allocating per group.
#[derive(Default)]
pub struct PairScratch {
    makes_sense: Vec<bool>,
    differs: Vec<bool>,
    columns: Vec<usize>,
    numbers: Vec<f32>,
    width: usize,
    pairs: Vec<Pair>,
    nearest_old: Vec<(f32, u32)>,
    nearest_new: Vec<(f32, u32)>,
    old_order: Vec<usize>,
    new_order: Vec<usize>,
    partners: Vec<Option<usize>>,
    taken: Vec<bool>,
}

impl PairScratch {
    /// Pairs `steps` (length `new`) with `others` (length `old`) using each
    /// draw's uniform bytes from `placement`.
    pub fn pair_draws<'a>(
        &mut self,
        new: usize,
        old: usize,
        mut placement: impl FnMut(bool, usize) -> &'a [u8],
    ) -> &[Option<usize>] {
        self.partners.clear();
        self.partners.resize(new, None);
        if new == 0 || old == 0 {
            return &self.partners;
        }
        if new == 1 && old == 1 {
            self.partners[0] = Some(0);
            return &self.partners;
        }
        self.build_placements(new, old, &mut placement);
        if self.width == 0 {
            if new == old {
                for (i, slot) in self.partners.iter_mut().enumerate() {
                    *slot = Some(i);
                }
            }
            return &self.partners;
        }
        self.match_placements(new, old);
        &self.partners
    }

    fn build_placements<'a>(
        &mut self,
        new: usize,
        old: usize,
        placement: &mut impl FnMut(bool, usize) -> &'a [u8],
    ) {
        let total = new + old;
        let row = |index: usize, placement: &mut dyn FnMut(bool, usize) -> &'a [u8]| {
            if index < new {
                placement(true, index)
            } else {
                placement(false, index - new)
            }
        };
        let mut words = usize::MAX;
        for index in 0..total {
            words = words.min(row(index, placement).len() / 4);
        }
        if words == 0 || words == usize::MAX {
            self.width = 0;
            return;
        }
        self.makes_sense.clear();
        self.makes_sense.resize(words, true);
        self.differs.clear();
        self.differs.resize(words, false);
        let first = row(0, placement).as_chunks::<4>().0;
        for index in 0..total {
            let current = row(index, placement).as_chunks::<4>().0;
            let flags = self.makes_sense.iter_mut().zip(&mut self.differs);
            for ((makes_sense, differs), (&word, &first_word)) in
                flags.zip(current.iter().zip(first))
            {
                *makes_sense &= is_sensible(f32::from_le_bytes(word));
                *differs |= word != first_word;
            }
        }
        self.columns.clear();
        for (word, (&makes_sense, &differs)) in
            self.makes_sense.iter().zip(&self.differs).enumerate()
        {
            if makes_sense && differs {
                self.columns.push(word);
            }
        }
        self.width = self.columns.len();
        self.numbers.clear();
        if self.width == 0 {
            return;
        }
        self.numbers.reserve(total * self.width);
        for index in 0..total {
            let current = row(index, placement).as_chunks::<4>().0;
            self.numbers.extend(
                self.columns
                    .iter()
                    .map(|&word| f32::from_le_bytes(current[word])),
            );
        }
    }

    fn match_placements(&mut self, new: usize, old: usize) {
        let width = self.width;
        let numbers = &self.numbers;
        self.pairs.clear();
        self.nearest_old.clear();
        self.nearest_old.resize(new, (f32::MAX, 0));
        self.nearest_new.clear();
        self.nearest_new.resize(old, (f32::MAX, 0));
        if new * old <= 64 {
            self.pairs.reserve(new * old);
            for new_at in 0..new {
                let a = &numbers[new_at * width..][..width];
                for old_at in 0..old {
                    let b = &numbers[(new + old_at) * width..][..width];
                    let apart = distance(a, b);
                    count_nearest(&mut self.nearest_old[new_at], apart);
                    count_nearest(&mut self.nearest_new[old_at], apart);
                    self.pairs.push(Pair {
                        apart,
                        new: new_at,
                        old: old_at,
                    });
                }
            }
            let (nearest_old, nearest_new) = (&self.nearest_old, &self.nearest_new);
            self.pairs.retain(|pair| {
                let sides = [nearest_old[pair.new], nearest_new[pair.old]];
                sides.iter().all(|&(nearest, ties)| {
                    let clear = new == old || ties == 1;
                    clear && pair.apart <= nearest * FARTHEST
                })
            });
        } else {
            self.match_pruned(new, old);
        }
        let order = |pair: &Pair| (pair.new.abs_diff(pair.old), pair.new);
        self.pairs.sort_unstable_by(|a, b| {
            let nearer = a.apart.total_cmp(&b.apart);
            nearer.then_with(|| order(a).cmp(&order(b)))
        });
        self.taken.clear();
        self.taken.resize(old, false);
        for pair in &self.pairs {
            if self.partners[pair.new].is_none() && !self.taken[pair.old] {
                self.partners[pair.new] = Some(pair.old);
                self.taken[pair.old] = true;
            }
        }
    }

    /// Exact 1D sweep-and-prune along the widest-spread column.
    fn match_pruned(&mut self, new: usize, old: usize) {
        let width = self.width;
        let numbers = &self.numbers;
        let total = new + old;
        let mut axis = 0;
        let mut best_spread = -1.0_f32;
        for col in 0..width {
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            for row in 0..total {
                let v = numbers[row * width + col];
                min = min.min(v);
                max = max.max(v);
            }
            let spread = max - min;
            if spread > best_spread {
                best_spread = spread;
                axis = col;
            }
        }
        self.old_order.clear();
        self.old_order.extend(0..old);
        self.old_order.sort_unstable_by(|&a, &b| {
            numbers[(new + a) * width + axis].total_cmp(&numbers[(new + b) * width + axis])
        });
        self.new_order.clear();
        self.new_order.extend(0..new);
        self.new_order.sort_unstable_by(|&a, &b| {
            numbers[a * width + axis].total_cmp(&numbers[b * width + axis])
        });

        // Nearest old for each new.
        for i in 0..new {
            let a = &numbers[i * width..][..width];
            let target = a[axis];
            let pos = self
                .old_order
                .partition_point(|&j| numbers[(new + j) * width + axis] < target);
            let mut best = (f32::MAX, 0);
            for_each_within(
                &self.old_order,
                pos,
                target,
                |j| numbers[(new + j) * width + axis],
                best.0,
                |j| {
                    let b = &numbers[(new + j) * width..][..width];
                    count_nearest(&mut best, distance(a, b));
                    best.0
                },
            );
            self.nearest_old[i] = best;
        }
        // Nearest new for each old.
        for j in 0..old {
            let b = &numbers[(new + j) * width..][..width];
            let target = b[axis];
            let pos = self
                .new_order
                .partition_point(|&i| numbers[i * width + axis] < target);
            let mut best = (f32::MAX, 0);
            for_each_within(
                &self.new_order,
                pos,
                target,
                |i| numbers[i * width + axis],
                best.0,
                |i| {
                    let a = &numbers[i * width..][..width];
                    count_nearest(&mut best, distance(a, b));
                    best.0
                },
            );
            self.nearest_new[j] = best;
        }
        // Collect surviving pairs only.
        for i in 0..new {
            let (nearest_i, ties_i) = self.nearest_old[i];
            if new != old && ties_i != 1 {
                continue;
            }
            let limit_i = nearest_i * FARTHEST;
            let a = &numbers[i * width..][..width];
            let target = a[axis];
            let pos = self
                .old_order
                .partition_point(|&j| numbers[(new + j) * width + axis] < target);
            for_each_within(
                &self.old_order,
                pos,
                target,
                |j| numbers[(new + j) * width + axis],
                limit_i,
                |j| {
                    let (nearest_j, ties_j) = self.nearest_new[j];
                    if new == old || ties_j == 1 {
                        let b = &numbers[(new + j) * width..][..width];
                        let apart = distance(a, b);
                        if apart <= limit_i && apart <= nearest_j * FARTHEST {
                            self.pairs.push(Pair {
                                apart,
                                new: i,
                                old: j,
                            });
                        }
                    }
                    limit_i
                },
            );
        }
    }
}

/// Visits entries around `pos` in a coordinate-sorted slice while the axis
/// gap does not exceed `limit`. Manhattan distance is never smaller than the
/// axis gap, so stopping beyond `limit` is exact.
fn for_each_within(
    order: &[usize],
    pos: usize,
    target: f32,
    coord: impl Fn(usize) -> f32,
    mut limit: f32,
    mut visit: impl FnMut(usize) -> f32,
) {
    let mut right = pos;
    let mut left = pos;
    while right < order.len() {
        let index = order[right];
        if (coord(index) - target).abs() > limit {
            break;
        }
        limit = visit(index);
        right += 1;
    }
    while left > 0 {
        left -= 1;
        let index = order[left];
        if (coord(index) - target).abs() > limit {
            break;
        }
        limit = visit(index);
    }
}

#[inline]
fn distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum()
}

/// The old partner of each new thing. `distance` takes a new and an old one.
/// A thing without a partner only skips its way between two frames, which
/// shows far less than flying in from the place of another.
#[cfg(test)]
pub fn pair(new: usize, old: usize, distance: impl Fn(usize, usize) -> f32) -> Vec<Option<usize>> {
    let mut pairs = Vec::with_capacity(new * old);
    for new_at in 0..new {
        pairs.extend((0..old).map(|old_at| Pair {
            apart: distance(new_at, old_at),
            new: new_at,
            old: old_at,
        }));
    }
    let mut nearest_old = vec![(f32::MAX, 0); new];
    let mut nearest_new = vec![(f32::MAX, 0); old];
    for pair in &pairs {
        count_nearest(&mut nearest_old[pair.new], pair.apart);
        count_nearest(&mut nearest_new[pair.old], pair.apart);
    }
    pairs.retain(|pair| {
        let sides = [nearest_old[pair.new], nearest_new[pair.old]];
        sides.iter().all(|&(nearest, ties)| {
            // Only the order is left to go by, which one more or fewer upsets.
            let clear = new == old || ties == 1;
            clear && pair.apart <= nearest * FARTHEST
        })
    });
    let order = |pair: &Pair| (pair.new.abs_diff(pair.old), pair.new);
    pairs.sort_unstable_by(|a, b| {
        let nearer = a.apart.total_cmp(&b.apart);
        nearer.then_with(|| order(a).cmp(&order(b)))
    });
    let mut partners = vec![None; new];
    let mut taken = vec![false; old];
    for pair in pairs {
        if partners[pair.new].is_none() && !taken[pair.old] {
            partners[pair.new] = Some(pair.old);
            taken[pair.old] = true;
        }
    }
    partners
}

/// Keeps the least distance and how many have it.
fn count_nearest((nearest, ties): &mut (f32, u32), apart: f32) {
    if apart < *nearest {
        (*nearest, *ties) = (apart, 1);
    } else if apart == *nearest {
        *ties += 1;
    }
}

/// What places each of several things that look the same in the scene.
#[cfg(test)]
pub struct Placements {
    numbers: Vec<f32>,
    width: usize,
}

#[cfg(test)]
impl Placements {
    /// `data` has the uniform data of one thing after the other. Games leave
    /// old memory in the parts that a shader does not read, so a column with
    /// a senseless number anywhere is left out, as is one that never differs.
    pub fn new(data: &[&[u8]]) -> Self {
        let rows: Vec<_> = data.iter().map(|data| data.as_chunks::<4>().0).collect();
        let words = rows.iter().map(|row| row.len()).min().unwrap_or(0);
        let mut makes_sense = vec![true; words];
        let mut differs = vec![false; words];
        for row in &rows {
            let flags = makes_sense.iter_mut().zip(&mut differs);
            for ((makes_sense, differs), (word, first)) in flags.zip(row.iter().zip(rows[0])) {
                *makes_sense &= is_sensible(f32::from_le_bytes(*word));
                *differs |= u32::from_le_bytes(*word) != u32::from_le_bytes(*first);
            }
        }
        let columns: Vec<_> = (0..words)
            .filter(|&word| makes_sense[word] && differs[word])
            .collect();
        let numbers = rows
            .iter()
            .flat_map(|row| columns.iter().map(|&word| f32::from_le_bytes(row[word])))
            .collect();
        Self {
            numbers,
            width: columns.len(),
        }
    }

    fn row(&self, at: usize) -> &[f32] {
        &self.numbers[at * self.width..][..self.width]
    }

    pub fn distance(&self, a: usize, b: usize) -> f32 {
        let both = self.row(a).iter().zip(self.row(b));
        both.map(|(a, b)| (a - b).abs()).sum()
    }
}

#[inline]
fn is_sensible(number: f32) -> bool {
    let size = number.abs();
    (size == 0.0) | (1e-9..=1e6).contains(&size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired(new: &[f32], old: &[f32]) -> Vec<Option<usize>> {
        pair(new.len(), old.len(), |a, b| (new[a] - old[b]).abs())
    }

    #[test]
    fn another_order_does_not_matter() {
        let pairs = paired(&[4.0, 101.0, -51.0], &[100.0, -50.0, 3.0]);
        assert_eq!(pairs, [Some(2), Some(0), Some(1)]);
    }

    #[test]
    fn the_nearest_two_go_first() {
        assert_eq!(paired(&[6.0, 9.0], &[10.0, 1.0]), [Some(1), Some(0)]);
    }

    #[test]
    fn what_comes_into_view_has_no_partner() {
        assert_eq!(
            paired(&[1.0, 500.0, 21.0], &[0.0, 20.0]),
            [Some(0), None, Some(1)]
        );
        assert_eq!(paired(&[1.0, 500.0], &[0.0, 20.0]), [Some(0), None]);
    }

    #[test]
    fn what_leaves_does_not_upset_the_others() {
        assert_eq!(
            paired(&[21.0, 31.0], &[0.0, 20.0, 30.0]),
            [Some(1), Some(2)]
        );
    }

    #[test]
    fn old_memory_does_not_count() {
        let data = |numbers: [f32; 3]| numbers.map(f32::to_le_bytes).concat();
        let things = [
            data([5.0, 1e30, 0.5]),
            data([25.0, 3.0, f32::NAN]),
            data([6.0, 1e-30, 2.0]),
        ];
        let placements = Placements::new(&things.each_ref().map(Vec::as_slice));
        assert_eq!(placements.distance(0, 1), 20.0);
        assert_eq!(placements.distance(0, 2), 1.0);
    }

    #[test]
    fn things_in_the_same_place_keep_their_order() {
        assert_eq!(paired(&[5.0; 3], &[5.0; 3]), [Some(0), Some(1), Some(2)]);
        assert_eq!(paired(&[5.0; 3], &[5.0; 2]), [None; 3]);
    }

    #[test]
    fn pruned_pairing_matches_naive_across_random_groups() {
        let mut seed = 0x1234_5678_9ABC_DEF0_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut scratch = PairScratch::default();
        for case in 0..200 {
            let new = (next() % 20 + 1) as usize;
            let old = if case % 3 == 0 {
                new
            } else {
                (next() % 20 + 1) as usize
            };
            let words = [0, 1, 2, 4, 8][(next() % 5) as usize];
            let make_row = |rng: &mut dyn FnMut() -> u64| {
                let mut bytes = Vec::with_capacity(words * 4);
                for w in 0..words {
                    let v = match rng() % 8 {
                        0 if w == 0 => 1e30_f32,
                        1 if w == 0 => f32::NAN,
                        2 => 0.0,
                        3 => 5.0,
                        _ => ((rng() % 20) as f32) - 10.0,
                    };
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                bytes
            };
            let new_rows: Vec<_> = (0..new).map(|_| make_row(&mut next)).collect();
            let old_rows: Vec<_> = (0..old).map(|_| make_row(&mut next)).collect();
            let refs: Vec<&[u8]> = new_rows
                .iter()
                .chain(&old_rows)
                .map(Vec::as_slice)
                .collect();
            let placements = Placements::new(&refs);
            let expected = pair(new, old, |a, b| placements.distance(a, new + b));
            let actual =
                scratch.pair_draws(
                    new,
                    old,
                    |is_new, i| {
                        if is_new { &new_rows[i] } else { &old_rows[i] }
                    },
                );
            assert_eq!(
                actual,
                expected.as_slice(),
                "case {case} ({new}x{old}x{words})"
            );
        }
    }
}
