use crate::{Fault, Guest};

pub struct Name {
    pub module: &'static str,
    pub symbol: &'static str,
}

/// Console calls that share some state.
pub trait Library {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `index` must be below `len`.
    fn name(&self, index: usize) -> Name;

    /// `index` must be below `len`.
    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault>;
}

pub struct Call<S> {
    pub symbol: &'static str,
    pub run: fn(&mut S, &mut Guest) -> Result<(), Fault>,
}

impl<S> Call<S> {
    pub const fn ignored(symbol: &'static str) -> Self {
        let run = |_: &mut S, _: &mut Guest| Ok(());
        Self { symbol, run }
    }

    pub const fn answers_zero(symbol: &'static str) -> Self {
        let run = |_: &mut S, guest: &mut Guest| guest.answer(0);
        Self { symbol, run }
    }
}

/// The calls of one console module.
pub struct Module<S: 'static> {
    name: &'static str,
    calls: &'static [Call<S>],
    state: S,
}

impl<S: Default> Module<S> {
    pub fn new(name: &'static str, calls: &'static [Call<S>]) -> Self {
        Self::with_state(name, calls, S::default())
    }
}

impl<S> Module<S> {
    pub fn with_state(name: &'static str, calls: &'static [Call<S>], state: S) -> Self {
        Self { name, calls, state }
    }
}

impl<S> Library for Module<S> {
    fn len(&self) -> usize {
        self.calls.len()
    }

    fn name(&self, index: usize) -> Name {
        Name {
            module: self.name,
            symbol: self.calls[index].symbol,
        }
    }

    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault> {
        (self.calls[index].run)(&mut self.state, guest)
    }
}
