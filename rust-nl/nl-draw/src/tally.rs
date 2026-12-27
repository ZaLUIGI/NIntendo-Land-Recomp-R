//! How many draws were made and why things were left out.

use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Default)]
pub struct Tally {
    pub draws: u64,
    pub drawn: u64,
    skipped: BTreeMap<String, u64>,
}

impl Tally {
    pub fn skip(&mut self, reason: &str) {
        match self.skipped.get_mut(reason) {
            Some(count) => *count += 1,
            None => {
                self.skipped.insert(reason.into(), 1);
            }
        }
    }

    /// One line each for the frames, the draws and every reason.
    pub fn summary(&self, frames: u64) -> String {
        let mut text = format!(
            "Frames: {frames}\nDraws: {} of {}\n",
            self.drawn, self.draws
        );
        for (reason, count) in &self.skipped {
            writeln!(text, "Skipped {count}: {reason}").expect("a String takes all text");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_counts_each_reason_in_order() {
        let mut tally = Tally {
            draws: 5,
            drawn: 2,
            ..Default::default()
        };
        assert_eq!(tally.summary(0), "Frames: 0\nDraws: 2 of 5\n");
        for reason in [
            "no viewport is set",
            "clear: no texture",
            "no viewport is set",
        ] {
            tally.skip(reason);
        }
        assert_eq!(
            tally.summary(7),
            "Frames: 7\nDraws: 2 of 5\n\
             Skipped 1: clear: no texture\n\
             Skipped 2: no viewport is set\n"
        );
    }
}
