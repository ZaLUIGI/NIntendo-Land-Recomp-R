//! The network libraries of a console that is offline.

use nl_guest::{Call, Module};

const NO_ERROR_CODE: u32 = u32::MAX;

pub fn connection() -> Module<()> {
    Module::new("nn_ac", CONNECTION_CALLS)
}

pub fn sockets() -> Module<()> {
    Module::new("nsysnet", SOCKET_CALLS)
}

pub fn curl() -> Module<()> {
    Module::new("nlibcurl", CURL_CALLS)
}

pub fn ndm() -> Module<()> {
    Module::new("nn_ndm", NDM_CALLS)
}

static NDM_CALLS: &[Call<()>] = &[
    Call::answers_zero("Initialize__Q2_2nn3ndmFv"),
    Call::answers_zero("Finalize__Q2_2nn3ndmFv"),
    Call::answers_zero("EnableResumeDaemons__Q2_2nn3ndmFv"),
    Call::answers_zero("DisableResumeDaemons__Q2_2nn3ndmFv"),
    Call::answers_zero("ResumeDaemons__Q2_2nn3ndmFUi"),
    Call::answers_zero("SuspendDaemons__Q2_2nn3ndmFUi"),
    Call::answers_zero("SuspendDaemonsAndDisconnectIfWireless__Q2_2nn3ndmFUi"),
    Call::answers_zero("SuspendScheduler__Q2_2nn3ndmFb"),
    Call::answers_zero("ResumeScheduler__Q2_2nn3ndmFv"),
];

static CONNECTION_CALLS: &[Call<()>] = &[
    Call::answers_zero("Initialize__Q2_2nn2acFv"),
    Call::answers_zero("Connect__Q2_2nn2acFv"),
    Call::answers_zero("Finalize__Q2_2nn2acFv"),
    Call::answers_zero("Close__Q2_2nn2acFv"),
    Call {
        symbol: "GetLastErrorCode__Q2_2nn2acFPUi",
        run: |_, guest| {
            if guest.gpr[3] != 0 {
                guest.write_word(guest.gpr[3], NO_ERROR_CODE)?;
            }
            guest.answer(0)
        },
    },
];

static SOCKET_CALLS: &[Call<()>] = &[
    Call::answers_zero("socket_lib_init"),
    Call::answers_zero("socket_lib_finish"),
    Call::answers_zero("NSSLInit"),
    Call::answers_zero("NSSLFinish"),
];

static CURL_CALLS: &[Call<()>] = &[
    Call::answers_zero("curl_global_init_mem"),
    Call::answers_zero("curl_global_cleanup"),
];
