//! Instructions that a host changed after loading the title. The recompiled
//! code still holds the original ones, so a block with such an address is left
//! to the host.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Once, RwLock};

/// Sorted, without duplicates.
static PATCHES: RwLock<Vec<u32>> = RwLock::new(Vec::new());

// Every block asks before it runs, so the usual answer takes one comparison
// and no call. The first search narrows the bounds, to none without patches.
static LOWEST: AtomicU32 = AtomicU32::new(0);
static HIGHEST: AtomicU32 = AtomicU32::new(u32::MAX);
static BOUNDS_SET: Once = Once::new();

/// Ranges from the environment that leave blocks to the host on purpose, to
/// find the one that misbehaves without building again.
struct Limits {
    disabled: (u32, u32),
    only: (u32, u32),
}

static LIMITS: LazyLock<Limits> = LazyLock::new(|| Limits {
    disabled: range_from("NWIIU_DISABLE_LO", "NWIIU_DISABLE_HI"),
    only: range_from("NWIIU_ONLY_LO", "NWIIU_ONLY_HI"),
});

fn range_from(low: &str, high: &str) -> (u32, u32) {
    let number = |name| {
        let text = std::env::var(name).ok()?;
        match text.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16).ok(),
            None => text.parse().ok(),
        }
    };
    (number(low).unwrap_or(0), number(high).unwrap_or(0))
}

impl Limits {
    fn exclude(&self, start: u32, end: u64) -> bool {
        let overlaps = start < self.disabled.1 && u64::from(self.disabled.0) < end;
        let outside = start < self.only.0 || end > u64::from(self.only.1);
        overlaps && is_range(self.disabled) || outside && is_range(self.only)
    }
}

fn set_bounds(sorted: &[u32]) {
    let (lowest, highest) = if is_range(LIMITS.disabled) || is_range(LIMITS.only) {
        (0, u32::MAX)
    } else {
        (
            sorted.first().copied().unwrap_or(u32::MAX),
            sorted.last().copied().unwrap_or(0),
        )
    };
    LOWEST.store(lowest, Ordering::Relaxed);
    HIGHEST.store(highest, Ordering::Relaxed);
}

fn is_range((low, high): (u32, u32)) -> bool {
    low < high
}

/// Replaces the list of changed instructions.
///
/// # Safety
/// `addresses` must point to `count` addresses, or `count` must be 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_ppc_set_patches(addresses: *const u32, count: u32) {
    let mut sorted = Vec::new();
    if !addresses.is_null() && count != 0 {
        // SAFETY: the caller vouches for the list.
        sorted.extend_from_slice(unsafe { std::slice::from_raw_parts(addresses, count as usize) });
    }
    sorted.sort_unstable();
    sorted.dedup();
    let mut patches = PATCHES
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    set_bounds(&sorted);
    *patches = sorted;
}

/// Whether one of the `count` instructions from `start` on was changed.
#[inline]
pub fn range_has_patch(start: u32, count: u32) -> bool {
    let end = u64::from(start) + u64::from(count) * 4;
    end > u64::from(LOWEST.load(Ordering::Relaxed))
        && start <= HIGHEST.load(Ordering::Relaxed)
        && search(start, end)
}

#[cold]
fn search(start: u32, end: u64) -> bool {
    let patches = PATCHES
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    BOUNDS_SET.call_once(|| set_bounds(&patches));
    let next = patches.partition_point(|&patch| patch < start);
    LIMITS.exclude(start, end)
        || patches
            .get(next)
            .is_some_and(|&patch| u64::from(patch) < end)
}
