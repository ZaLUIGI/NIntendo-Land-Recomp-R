//! `nn_act`: a console with one local account in slot 1 and no network
//! account.

use nl_guest::{Call, Fault, Guest, Module};

use crate::NlMiiSource;

const MII_SIZE: usize = 96;
const DEFAULT_SLOT: u8 = 1;
const PARENTAL_CONTROL_SLOT: u8 = 1;
const PERSISTENT_ID: u32 = 0x8000_0001;
const PRINCIPAL_ID: u32 = 1;
const CURRENT_USER: u8 = 254;
/// Asks for the console's own value instead of an account's.
const SYSTEM: u8 = 255;
const SYSTEM_TRANSFERABLE_ID: u32 = 0x8000_0000;

const SUCCESS: u32 = 0;
const INVALID_POINTER: u32 = 0xC071_2C80;
const ACCOUNT_NOT_FOUND: u32 = 0xA071_F480;
const NOT_INITIALISED: u32 = 0xC070_FA80;

pub struct Account {
    users: u32,
    mii: NlMiiSource,
}

pub fn library(mii: NlMiiSource) -> Module<Account> {
    Module::with_state("nn_act", CALLS, Account { users: 0, mii })
}

static CALLS: &[Call<Account>] = &[
    Call {
        symbol: "Initialize__Q2_2nn3actFv",
        run: initialize,
    },
    Call {
        symbol: "Finalize__Q2_2nn3actFv",
        run: finalize,
    },
    Call {
        symbol: "GetNumOfAccounts__Q2_2nn3actFv",
        run: |_, guest| guest.answer(1),
    },
    Call {
        symbol: "GetSlotNo__Q2_2nn3actFv",
        run: |_, guest| guest.answer(DEFAULT_SLOT.into()),
    },
    Call {
        symbol: "IsSlotOccupied__Q2_2nn3actFUc",
        run: is_slot_occupied,
    },
    Call {
        symbol: "IsCommittedEx__Q2_2nn3actFUc",
        run: is_slot_occupied,
    },
    Call {
        symbol: "GetPersistentId__Q2_2nn3actFv",
        run: |_, guest| guest.answer(PERSISTENT_ID),
    },
    Call {
        symbol: "GetPersistentIdEx__Q2_2nn3actFUc",
        run: persistent_id,
    },
    Call {
        symbol: "GetPrincipalId__Q2_2nn3actFv",
        run: |_, guest| guest.answer(PRINCIPAL_ID),
    },
    Call {
        symbol: "GetTransferableIdEx__Q2_2nn3actFPULUiUc",
        run: transferable_id,
    },
    Call {
        symbol: "GetParentalControlSlotNoEx__Q2_2nn3actFPUcUc",
        run: parental_control_slot,
    },
    Call {
        symbol: "GetDeviceHash__Q2_2nn3actFPUL",
        run: device_hash,
    },
    Call {
        symbol: "GetMii__Q2_2nn3actFP12FFLStoreData",
        run: |account, guest| account.write_mii(guest, CURRENT_USER),
    },
    Call {
        symbol: "GetMiiEx__Q2_2nn3actFP12FFLStoreDataUc",
        run: |account, guest| account.write_mii(guest, guest.gpr[4] as u8),
    },
];

fn device_hash(_: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[3] == 0 {
        return guest.answer(INVALID_POINTER);
    }
    guest
        .memory
        .write(guest.gpr[3], &0x0001_0000_0000_0001u64.to_be_bytes())?;
    guest.answer(SUCCESS)
}

fn occupied(slot: u8) -> bool {
    slot == DEFAULT_SLOT || slot == CURRENT_USER
}

impl Account {
    fn write_mii(&mut self, guest: &mut Guest, slot: u8) -> Result<(), Fault> {
        let output = guest.gpr[3];
        if output == 0 {
            return guest.answer(INVALID_POINTER);
        }
        let Some(mii) = self.mii().filter(|_| occupied(slot)) else {
            return guest.answer(ACCOUNT_NOT_FOUND);
        };
        guest.memory.write(output, &mii)?;
        guest.answer(SUCCESS)
    }

    fn mii(&self) -> Option<[u8; MII_SIZE]> {
        let mut mii = [0; MII_SIZE];
        // SAFETY: the source writes 96 bytes, as `nl_system_new` asks.
        unsafe { self.mii?(mii.as_mut_ptr()) }.then_some(mii)
    }
}

fn initialize(account: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    account.users += 1;
    guest.answer(SUCCESS)
}

fn finalize(account: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    let Some(users) = account.users.checked_sub(1) else {
        return guest.answer(NOT_INITIALISED);
    };
    account.users = users;
    guest.answer(SUCCESS)
}

fn is_slot_occupied(_: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    guest.answer(occupied(guest.gpr[3] as u8).into())
}

fn persistent_id(_: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    let known = occupied(guest.gpr[3] as u8);
    guest.answer(if known { PERSISTENT_ID } else { 0 })
}

fn transferable_id(_: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    let (output, title) = (guest.gpr[3], guest.gpr[4]);
    if output == 0 {
        return guest.answer(INVALID_POINTER);
    }
    let id = match guest.gpr[5] as u8 {
        SYSTEM => SYSTEM_TRANSFERABLE_ID,
        slot if occupied(slot) => PERSISTENT_ID,
        _ => return guest.answer(ACCOUNT_NOT_FOUND),
    };
    guest.write_word(output, title)?;
    guest.write_word(output.wrapping_add(4), id)?;
    guest.answer(SUCCESS)
}

fn parental_control_slot(_: &mut Account, guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[3] == 0 {
        return guest.answer(INVALID_POINTER);
    }
    if !occupied(guest.gpr[4] as u8) {
        return guest.answer(ACCOUNT_NOT_FOUND);
    }
    guest.memory.write(guest.gpr[3], &[PARENTAL_CONTROL_SLOT])?;
    guest.answer(SUCCESS)
}
