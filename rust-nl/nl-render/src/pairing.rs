//! Finds the same things in two frames among several that look the same.

/// A partner may be so many times as far away as the nearest candidate.
/// Anything farther has more likely just come into view.
const FARTHEST: f32 = 2.0;

struct Pair {
    apart: f32,
    new: usize,
    old: usize,
}

/// The old partner of each new thing. `distance` takes a new and an old one.
/// A thing without a partner only skips its way between two frames, which
/// shows far less than flying in from the place of another.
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
pub struct Placements {
    numbers: Vec<f32>,
    width: usize,
}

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
}
