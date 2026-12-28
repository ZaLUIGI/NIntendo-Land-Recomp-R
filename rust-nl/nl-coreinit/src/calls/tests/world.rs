//! A title with sparse memory, so that calls can reach the console's heaps and
//! tests can take parts of memory away.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;

use nl_guest::testing::Clock;
use nl_guest::{Fault, Guest, Library, Memory, NlAccess};

use crate::calls::CoreinitCalls;
use crate::state::Shared;

const PAGE: u32 = 0x1000;
const MEM1_HEAP: u32 = 0xF400_0000;
const FG_HEAP: u32 = 0xE000_0000;

/// What stopped a call: where, how many bytes, and why when it says.
#[derive(Debug)]
pub struct Refusal {
    pub address: u32,
    pub length: u32,
    pub access: NlAccess,
    pub reason: String,
}

#[derive(Default)]
pub struct Sparse {
    pages: BTreeMap<u32, Vec<u8>>,
    /// The mappings, each with whether it may be written.
    mapped: Vec<(Range<u32>, bool)>,
    refusal: RefCell<Option<Refusal>>,
}

impl Sparse {
    pub fn map(&mut self, range: Range<u32>) {
        self.mapped.push((range, true));
    }

    pub fn map_read_only(&mut self, range: Range<u32>) {
        self.mapped.push((range, false));
    }

    /// Forgets every mapping, keeping the bytes.
    pub fn unmap_all(&mut self) {
        self.mapped.clear();
    }

    fn note(&self, address: u32, length: u32, access: NlAccess, reason: &str) -> Fault {
        self.refusal.borrow_mut().get_or_insert(Refusal {
            address,
            length,
            access,
            reason: reason.to_owned(),
        });
        Fault
    }

    fn mapping(&self, address: u32) -> Option<&(Range<u32>, bool)> {
        self.mapped
            .iter()
            .find(|(range, _)| range.contains(&address))
    }

    fn allows(&self, address: u32, length: u32, access: NlAccess, whole: bool) -> bool {
        let Some(end) = address.checked_add(length) else {
            return false;
        };
        let mut at = address;
        while at < end {
            match self.mapping(at) {
                Some((range, writable)) if *writable || access != NlAccess::Write => {
                    if whole && end > range.end {
                        return false;
                    }
                    at = range.end;
                }
                _ => return false,
            }
        }
        true
    }

    fn require(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        if self.allows(address, length, access, false) {
            Ok(())
        } else {
            Err(self.note(address, length, access, ""))
        }
    }

    /// Writes past the permissions, as a test sets things up.
    pub fn poke(&mut self, address: u32, bytes: &[u8]) {
        for (at, &byte) in (address..).zip(bytes) {
            let page = self.pages.entry(at / PAGE);
            page.or_insert_with(|| vec![0; PAGE as usize])[(at % PAGE) as usize] = byte;
        }
    }

    pub fn peek(&self, address: u32, length: usize) -> Vec<u8> {
        (address..)
            .take(length)
            .map(|at| {
                self.pages
                    .get(&(at / PAGE))
                    .map_or(0, |page| page[(at % PAGE) as usize])
            })
            .collect()
    }
}

impl Memory for Sparse {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        self.require(address, bytes.len() as u32, NlAccess::Read)?;
        bytes.copy_from_slice(&self.peek(address, bytes.len()));
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        self.require(address, bytes.len() as u32, NlAccess::Write)?;
        self.poke(address, bytes);
        Ok(())
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.require(address, length, access)
    }

    fn check_whole(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        if self.allows(address, length, access, true) {
            Ok(())
        } else {
            Err(self.note(address, length, access, ""))
        }
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.note(address, 0, access, reason)
    }

    fn refuse_sized(&mut self, reason: &str, address: u32, width: u32, access: NlAccess) -> Fault {
        self.note(address, width, access, reason)
    }
}

pub struct World {
    pub memory: Sparse,
    pub clock: Clock,
    pub gpr: [u32; 32],
    pub calls: CoreinitCalls,
}

impl Default for World {
    fn default() -> Self {
        Self {
            memory: Sparse::default(),
            clock: Clock::default(),
            gpr: [0; 32],
            calls: CoreinitCalls(Shared::default()),
        }
    }
}

impl World {
    /// Calls `symbol` with `arguments` and returns register 3.
    pub fn call(&mut self, symbol: &str, arguments: &[u32]) -> Result<u32, Fault> {
        let index = (0..self.calls.len())
            .find(|&index| self.calls.name(index).symbol == symbol)
            .unwrap_or_else(|| panic!("no call {symbol}"));
        self.gpr[3..3 + arguments.len()].copy_from_slice(arguments);
        let mut fpr = [[0; 2]; 32];
        let mut guest = Guest {
            gpr: &mut self.gpr,
            fpr: &mut fpr,
            lr: 0,
            memory: &mut self.memory,
            console: &mut self.clock,
        };
        self.calls.call(index, &mut guest)?;
        Ok(self.gpr[3])
    }

    /// Puts the headers of the console's heaps in place, as at boot.
    pub fn write_heap_headers(&mut self) {
        self.memory.map(MEM1_HEAP..MEM1_HEAP + PAGE);
        self.memory.map(FG_HEAP..FG_HEAP + PAGE);
        let state = self.calls.0.borrow();
        state.heaps.write_base_headers(&mut self.memory).unwrap();
    }

    pub fn refusal(&mut self) -> Refusal {
        self.memory.refusal.borrow_mut().take().expect("a refusal")
    }

    pub fn word(&self, address: u32) -> u32 {
        u32::from_be_bytes(self.memory.peek(address, 4).try_into().unwrap())
    }

    pub fn words<const N: usize>(&self, address: u32) -> [u32; N] {
        std::array::from_fn(|index| self.word(address + index as u32 * 4))
    }

    pub fn set_word(&mut self, address: u32, value: u32) {
        self.memory.poke(address, &value.to_be_bytes());
    }

    pub fn set_words(&mut self, address: u32, words: &[u32]) {
        for (index, &word) in words.iter().enumerate() {
            self.set_word(address + index as u32 * 4, word);
        }
    }

    pub fn text(&mut self, address: u32, text: &str) {
        self.memory.poke(address, format!("{text}\0").as_bytes());
    }
}
