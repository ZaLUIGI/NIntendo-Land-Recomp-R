//! `nn_olv`, the library of the closed Miiverse service. Its objects can be
//! made, but nothing is ever downloaded.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const INITIALIZE_PARAM_SIZE: usize = 0x40;
const DEFAULT_REPORT_TYPES: u32 = 0x1B7F;
const POST_SIZE: u32 = 0xC208;
const POST_BASE_SIZE: usize = 0xC008;
const POST_VTABLE_OFFSET: u32 = 0xC000;
const POST_VTABLE: u32 = 0x2000_0F00;
const TOPIC_SIZE: u32 = 0x1000;
const LIST_PARAM_SIZE: usize = 0x1000;

#[derive(Default)]
pub struct Miiverse {
    initialized: bool,
}

pub fn library() -> Module<Miiverse> {
    Module::new("nn_olv", CALLS)
}

static CALLS: &[Call<Miiverse>] = &[
    Call {
        symbol: "Initialize__Q2_2nn3olvFPCQ3_2nn3olv15InitializeParam",
        run: initialize,
    },
    Call {
        symbol: "Finalize__Q2_2nn3olvFv",
        run: finalize,
    },
    Call {
        symbol: "IsInitialized__Q2_2nn3olvFv",
        run: |miiverse, guest| guest.answer(miiverse.initialized.into()),
    },
    Call {
        symbol: "SetReportTypes__Q3_2nn3olv6ReportFUi",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "__ct__Q3_2nn3olv15InitializeParamFv",
        run: construct_initialize_param,
    },
    Call {
        symbol: "SetWork__Q3_2nn3olv15InitializeParamFPUcUi",
        run: set_work,
    },
    Call {
        symbol: "__ct__Q3_2nn3olv18DownloadedPostDataFv",
        run: construct_post,
    },
    Call {
        symbol: "__ct__Q3_2nn3olv19DownloadedTopicDataFv",
        run: construct_topic,
    },
    Call {
        symbol: "__ct__Q3_2nn3olv25DownloadPostDataListParamFv",
        run: construct_list_param,
    },
];

fn initialize(miiverse: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    miiverse.initialized = true;
    guest.answer(0)
}

fn finalize(miiverse: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    miiverse.initialized = false;
    guest.answer(0)
}

fn construct_initialize_param(_: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    let object = guest.gpr[3];
    guest.memory.write(object, &[0; INITIALIZE_PARAM_SIZE])?;
    guest.write_word(object.wrapping_add(4), DEFAULT_REPORT_TYPES)
}

fn set_work(_: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    let object = guest.gpr[3];
    guest.write_word(object.wrapping_add(8), guest.gpr[4])?;
    guest.write_word(object.wrapping_add(0xC), guest.gpr[5])?;
    guest.answer(0)
}

fn construct_post(_: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    let object = guest.gpr[3];
    guest.memory.check(object, POST_SIZE, NlAccess::Write)?;
    guest.memory.write(object, &[0; POST_BASE_SIZE])?;
    guest.write_word(object + POST_VTABLE_OFFSET, POST_VTABLE)?;
    guest.memory.write(object + POST_BASE_SIZE as u32, &[0; 12])
}

fn construct_topic(_: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    let object = guest.gpr[3];
    guest.memory.check(object, TOPIC_SIZE, NlAccess::Write)?;
    guest.memory.write(object, &[0; 8])
}

fn construct_list_param(_: &mut Miiverse, guest: &mut Guest) -> Result<(), Fault> {
    guest.memory.write(guest.gpr[3], &[0; LIST_PARAM_SIZE])
}
