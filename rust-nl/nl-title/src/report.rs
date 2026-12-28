//! Why a title stopped, and the text that says so.

use std::fmt::Write;

use nl_machine::TRACE_CAPACITY;
use nl_ppc::Access;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Category {
    GuestFault,
    MissingHle,
    #[default]
    InstructionBudget,
    GuestExit,
    Deadlock,
}

impl Category {
    fn name(self) -> &'static str {
        match self {
            Self::GuestFault => "guest_fault",
            Self::MissingHle => "missing_hle",
            Self::InstructionBudget => "instruction_budget",
            Self::GuestExit => "guest_exit",
            Self::Deadlock => "deadlock",
        }
    }
}

/// One call of an import, as the trace keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HleCall {
    pub address: u32,
    pub thread_id: u32,
    pub module: Vec<u8>,
    pub symbol: Vec<u8>,
    pub returned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionStop {
    pub category: Category,
    pub reason: String,
    pub pc: u32,
    pub lr: u32,
    pub instruction_count: u64,
    /// The last interpreted instructions, the oldest first.
    pub history: Vec<u32>,
    pub fault_address: u32,
    pub fault_width: u32,
    pub fault_access: u32,
    pub raw_instruction: Option<u32>,
    /// The import nothing answers, and its argument registers from r3 on.
    pub module: Vec<u8>,
    pub symbol: Vec<u8>,
    pub arguments: [u32; 8],
    pub active_thread: u32,
    pub calls: Vec<HleCall>,
    pub calls_truncated: bool,
}

fn access_name(access: u32) -> &'static str {
    match access {
        a if a == Access::Read as u32 => "read",
        a if a == Access::Write as u32 => "write",
        _ => "execute",
    }
}

/// The report as bytes: an import's names are whatever the program has.
pub fn format_stop(stop: &ExecutionStop) -> Vec<u8> {
    let mut text = format!(
        "STOP {}: {}\nPC: 0x{:08X}\nLR: 0x{:08X}\nInstructions: {}\n",
        stop.category.name(),
        if stop.category == Category::InstructionBudget {
            "instruction budget exhausted"
        } else {
            &stop.reason
        },
        stop.pc,
        stop.lr,
        stop.instruction_count
    )
    .into_bytes();
    match stop.category {
        Category::GuestFault => {
            let instruction = stop
                .raw_instruction
                .map_or_else(|| "unavailable".to_owned(), |word| format!("0x{word:08X}"));
            let lines = format!(
                "Address: 0x{:08X}\nWidth: {}\nAccess: {}\nInstruction: {instruction}\n",
                stop.fault_address,
                stop.fault_width,
                access_name(stop.fault_access)
            );
            text.extend_from_slice(lines.as_bytes());
        }
        Category::MissingHle => {
            text.extend_from_slice(b"Import: ");
            text.extend_from_slice(&stop.module);
            text.push(b':');
            text.extend_from_slice(&stop.symbol);
            text.extend_from_slice(b"\nArguments:");
            for (register, value) in (3..).zip(stop.arguments) {
                text.extend_from_slice(format!(" r{register}=0x{value:08X}").as_bytes());
            }
            text.push(b'\n');
        }
        _ => {}
    }
    text.extend_from_slice(b"History:");
    for address in &stop.history {
        text.extend_from_slice(format!(" 0x{address:08X}").as_bytes());
    }
    text.push(b'\n');
    text
}

pub fn format_trace(stop: &ExecutionStop) -> Vec<u8> {
    let mut head = format!("TRACE active-thread: 0x{:08X}", stop.active_thread);
    let _ = write!(
        head,
        "\nTRACE HLE calls (oldest first, last {TRACE_CAPACITY}"
    );
    if stop.calls_truncated {
        head += ", truncated";
    }
    head += "):\n";
    let mut text = head.into_bytes();
    for call in &stop.calls {
        let phases: &[&str] = if call.returned {
            &["ENTER", "RETURN"]
        } else {
            &["ENTER"]
        };
        for phase in phases {
            let start = format!("  {phase} thread=0x{:08X} import=", call.thread_id);
            text.extend_from_slice(start.as_bytes());
            text.extend_from_slice(&call.module);
            text.push(b':');
            text.extend_from_slice(&call.symbol);
            text.extend_from_slice(format!(" address=0x{:08X}\n", call.address).as_bytes());
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_names_the_access_and_the_word() {
        let stop = ExecutionStop {
            category: Category::GuestFault,
            reason: "unmapped".to_owned(),
            pc: 0x100,
            fault_address: 0x20,
            fault_width: 4,
            fault_access: Access::Write as u32,
            history: vec![0x100],
            ..ExecutionStop::default()
        };
        assert_eq!(
            String::from_utf8(format_stop(&stop)).unwrap(),
            "STOP guest_fault: unmapped\nPC: 0x00000100\nLR: 0x00000000\nInstructions: 0\n\
             Address: 0x00000020\nWidth: 4\nAccess: write\nInstruction: unavailable\n\
             History: 0x00000100\n"
        );
    }

    #[test]
    fn a_missing_import_lists_its_arguments() {
        let stop = ExecutionStop {
            category: Category::MissingHle,
            reason: "unimplemented Cafe import".to_owned(),
            module: b"gx2".to_vec(),
            symbol: b"GX2Init".to_vec(),
            ..ExecutionStop::default()
        };
        let text = String::from_utf8(format_stop(&stop)).unwrap();
        assert!(text.contains("\nImport: gx2:GX2Init\nArguments: r3=0x00000000 r4="));
        assert!(text.contains(" r10=0x00000000\nHistory:\n"));
    }

    #[test]
    fn a_call_that_returned_has_both_lines() {
        let call = HleCall {
            address: 4,
            thread_id: 1,
            module: b"m".to_vec(),
            symbol: b"s".to_vec(),
            returned: true,
        };
        let stop = ExecutionStop {
            calls: vec![call],
            ..ExecutionStop::default()
        };
        let text = String::from_utf8(format_trace(&stop)).unwrap();
        assert!(text.ends_with(
            "  ENTER thread=0x00000001 import=m:s address=0x00000004\n  \
             RETURN thread=0x00000001 import=m:s address=0x00000004\n"
        ));
    }

    #[test]
    fn deadlock_budget_and_truncated_trace_format_cleanly() {
        let deadlock = ExecutionStop {
            category: Category::Deadlock,
            reason: "Cafe scheduler deadlock".to_owned(),
            ..ExecutionStop::default()
        };
        assert!(
            String::from_utf8(format_stop(&deadlock))
                .unwrap()
                .starts_with("STOP deadlock: Cafe scheduler deadlock\n")
        );

        let budget = ExecutionStop {
            category: Category::InstructionBudget,
            reason: "global instruction budget exhausted".to_owned(),
            calls_truncated: true,
            ..ExecutionStop::default()
        };
        assert!(
            String::from_utf8(format_stop(&budget))
                .unwrap()
                .starts_with("STOP instruction_budget: instruction budget exhausted\n")
        );
        assert!(
            String::from_utf8(format_trace(&budget))
                .unwrap()
                .contains("last 32, truncated):")
        );
    }
}
