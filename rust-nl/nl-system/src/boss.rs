//! `nn_boss` on a console that is offline: tasks can be set up, but they
//! never run and have nothing to report.

use nl_guest::{Call, Fault, Guest, Module};

const NOT_CONNECTED: u32 = 0xA022_3A00;

type Run = fn(&mut (), &mut Guest) -> Result<(), Fault>;

pub fn library() -> Module<()> {
    Module::new("nn_boss", CALLS)
}

const SUCCEED: Run = |_, guest| guest.answer(0);
/// Constructors and destructors return the object they were given.
const KEEP: Run = |_, _| Ok(());

static CALLS: &[Call<()>] = &[
    Call {
        symbol: "Initialize__Q2_2nn4bossFv",
        run: SUCCEED,
    },
    Call {
        symbol: "Finalize__Q2_2nn4bossFv",
        run: SUCCEED,
    },
    Call {
        symbol: "IsInitialized__Q2_2nn4bossFv",
        run: |_, guest| guest.answer(1),
    },
    Call {
        symbol: "Initialize__Q3_2nn4boss17PlayReportSettingFPvUi",
        run: SUCCEED,
    },
    Call {
        symbol: "Set__Q3_2nn4boss17PlayReportSettingFUiT1",
        run: SUCCEED,
    },
    Call {
        symbol: "Initialize__Q3_2nn4boss4TaskFPCcUi",
        run: SUCCEED,
    },
    Call {
        symbol: "Register__Q3_2nn4boss4TaskFRQ3_2nn4boss11TaskSetting",
        run: SUCCEED,
    },
    Call {
        symbol: "Unregister__Q3_2nn4boss4TaskFv",
        run: SUCCEED,
    },
    Call {
        symbol: "IsRegistered__Q3_2nn4boss4TaskCFv",
        run: SUCCEED,
    },
    Call {
        symbol: "StartScheduling__Q3_2nn4boss4TaskFb",
        run: SUCCEED,
    },
    Call {
        symbol: "Run__Q3_2nn4boss4TaskFb",
        run: |_, guest| guest.answer(NOT_CONNECTED),
    },
    Call {
        symbol: "Wait__Q3_2nn4boss4TaskFUiQ3_2nn4boss13TaskWaitState",
        run: SUCCEED,
    },
    Call {
        symbol: "__ct__Q3_2nn4boss17PlayReportSettingFv",
        run: KEEP,
    },
    Call {
        symbol: "__dt__Q3_2nn4boss17PlayReportSettingFv",
        run: KEEP,
    },
    Call {
        symbol: "__ct__Q3_2nn4boss4TaskFv",
        run: KEEP,
    },
    Call {
        symbol: "__dt__Q3_2nn4boss4TaskFv",
        run: KEEP,
    },
    Call {
        symbol: "__ct__Q3_2nn4boss10TaskResultFQ2_2nn6Result",
        run: construct_result,
    },
    Call {
        symbol: "GetTurnState__Q3_2nn4boss4TaskCFPUi",
        run: task_state,
    },
    Call {
        symbol: "GetHttpStatusCode__Q3_2nn4boss4TaskCFPUi",
        run: task_state,
    },
    Call {
        symbol: "GetContentLength__Q3_2nn4boss4TaskCFPUi",
        run: task_length,
    },
    Call {
        symbol: "GetProcessedLength__Q3_2nn4boss4TaskCFPUi",
        run: task_length,
    },
];

fn construct_result(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let result = guest.read_word(guest.gpr[4])?;
    guest.write_word(guest.gpr[3], result)
}

/// Also says how often the task has run, if asked.
fn task_state(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[4] != 0 {
        guest.write_word(guest.gpr[4], 0)?;
    }
    guest.answer(0)
}

/// As `task_state`, with a 64-bit answer in registers 3 and 4.
fn task_length(state: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    task_state(state, guest)?;
    guest.gpr[4] = 0;
    Ok(())
}
