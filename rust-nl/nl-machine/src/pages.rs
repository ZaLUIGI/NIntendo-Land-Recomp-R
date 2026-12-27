//! Guest memory that is allocated a page at a time, as it is first written.

pub const PAGE_SIZE: usize = 0x1000;
/// Pages in one group, and groups in the address space.
const GROUP: usize = 1024;

pub type Page = [u8; PAGE_SIZE];
type Group = [Option<Box<Page>>; GROUP];

/// Pages by their number, the address divided by the page size.
#[derive(Default)]
pub struct Pages {
    groups: Vec<Option<Box<Group>>>,
    count: usize,
}

impl Pages {
    pub fn count(&self) -> usize {
        self.count
    }

    #[inline]
    pub fn get(&self, number: u32) -> Option<&Page> {
        let number = number as usize;
        self.groups.get(number / GROUP)?.as_ref()?[number % GROUP].as_deref()
    }

    /// The page, filled with zeros if it is new.
    #[inline]
    pub fn get_or_insert(&mut self, number: u32) -> &mut Page {
        let (group, slot) = (number as usize / GROUP, number as usize % GROUP);
        // A page that is already there takes the short way.
        if self.get(number).is_none() {
            self.insert(group, slot);
        }
        match self.groups[group]
            .as_mut()
            .and_then(|g| g[slot].as_deref_mut())
        {
            Some(page) => page,
            None => unreachable!("the page was just made"),
        }
    }

    #[cold]
    fn insert(&mut self, group: usize, slot: usize) {
        if self.groups.is_empty() {
            self.groups.resize_with(GROUP, || None);
        }
        let group =
            self.groups[group].get_or_insert_with(|| Box::new(std::array::from_fn(|_| None)));
        group[slot] = Some(Box::new([0; PAGE_SIZE]));
        self.count += 1;
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &Page)> {
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(index, group)| group.as_ref().map(|group| (index, group)))
            .flat_map(|(index, group)| {
                group.iter().enumerate().filter_map(move |(slot, page)| {
                    let number = (index * GROUP + slot) as u32;
                    page.as_deref().map(|page| (number, page))
                })
            })
    }
}
