//! The fields of an instruction word. Bits are counted from the least
//! significant, unlike in the processor's manual.

#[derive(Clone, Copy)]
pub struct Instruction(pub u32);

impl Instruction {
    fn field(self, shift: u32, bits: u32) -> u32 {
        self.0 >> shift & ((1 << bits) - 1)
    }

    fn signed_field(self, bits: u32) -> i32 {
        (self.0 << (32 - bits)) as i32 >> (32 - bits)
    }

    pub fn opcode(self) -> u32 {
        self.field(26, 6)
    }

    /// The opcode's second part.
    pub fn extended(self) -> u32 {
        self.field(1, 10)
    }

    /// The second part of an opcode that leaves room for a fourth register.
    pub fn short_extended(self) -> u32 {
        self.field(1, 5)
    }

    /// The target or source register, or the options of a branch.
    pub fn t(self) -> u32 {
        self.field(21, 5)
    }

    pub fn a(self) -> u32 {
        self.field(16, 5)
    }

    pub fn b(self) -> u32 {
        self.field(11, 5)
    }

    pub fn c(self) -> u32 {
        self.field(6, 5)
    }

    /// The last bit of a mask.
    pub fn mask_end(self) -> u32 {
        self.field(1, 5)
    }

    /// The condition field that a comparison sets, if the word has no stray
    /// bits next to it.
    pub fn condition_field(self) -> Option<u32> {
        (self.field(21, 2) == 0).then(|| self.field(23, 3))
    }

    pub fn signed(self) -> i32 {
        self.signed_field(16)
    }

    pub fn unsigned(self) -> u32 {
        self.field(0, 16)
    }

    pub fn special_register(self) -> u32 {
        self.b() << 5 | self.a()
    }

    /// Whether the result is compared with zero, or a branch saves its return
    /// address.
    pub fn record(self) -> bool {
        self.field(0, 1) != 0
    }

    pub fn packed_single(self) -> bool {
        self.field(15, 1) != 0
    }

    pub fn packing(self) -> u32 {
        self.field(12, 3)
    }

    pub fn packed_displacement(self) -> i32 {
        self.signed_field(12)
    }

    /// Where a direct branch at `address` goes.
    pub fn branch_target(self, address: u32) -> Option<u32> {
        let displacement = match self.opcode() {
            16 => self.signed_field(16),
            18 => self.signed_field(26),
            _ => return None,
        };
        let displacement = (displacement & !3) as u32;
        let absolute = self.field(1, 1) != 0;
        Some(if absolute {
            displacement
        } else {
            address.wrapping_add(displacement)
        })
    }

    /// Whether it is a branch that leaves its return address behind.
    pub fn is_call(self) -> bool {
        self.is_branch() && self.0 & 1 != 0
    }

    /// Whether it goes to the address in the link register.
    pub fn is_return(self) -> bool {
        (self.opcode(), self.extended()) == (19, 16) && !self.is_call()
    }

    pub fn is_branch(self) -> bool {
        matches!(
            (self.opcode(), self.extended()),
            (16 | 18, _) | (19, 16 | 528)
        )
    }
}
