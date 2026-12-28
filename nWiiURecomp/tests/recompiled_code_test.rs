// Runs each instruction in fixtures/instructions.rs both as recompiled code
// and through the interpreter from the same random state, and compares them.

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::ptr;

use nl_ppc::Cpu;

const CODE: u32 = 0x1000;
const DATA: u32 = 0x10000;
const DATA_SIZE: u32 = 0x1000;
const UNMAPPED: u32 = 0x3000_0000;
const BASE_REG: usize = 4;
const HISTORY: usize = 32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MaybeWord {
    word: u32,
    present: bool,
}

#[repr(C)]
struct Context {
    cpu: Cpu,
    current_instruction: MaybeWord,
    pc_history: [u32; HISTORY],
    history_size: usize,
    history_cursor: usize,
    running: bool,
}

// Match nl_machine::Context layout.
const _: () = assert!(std::mem::size_of::<Cpu>() == 704);
const _: () = assert!(std::mem::offset_of!(Context, pc_history) == 712);
const _: () = assert!(std::mem::offset_of!(Context, history_size) == 840);
const _: () = assert!(std::mem::offset_of!(Context, running) == 856);

#[repr(C)]
#[derive(Clone, Copy)]
struct NlMemory {
    flat_base: *const u8,
    state: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NlExecutor {
    state: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NlPermissions {
    readable: bool,
    writable: bool,
    executable: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NlError {
    kind: u32,
    message: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NlFault {
    reason: *const c_char,
    address: u32,
    width: u32,
    pc: u32,
    access: u32,
}

impl Default for NlFault {
    fn default() -> Self {
        Self {
            reason: ptr::null(),
            address: 0,
            width: 0,
            pc: 0,
            access: 0,
        }
    }
}

#[repr(C)]
struct NlExecutorHost {
    import: unsafe extern "C" fn(*mut NlExecutor, u32, *mut c_void) -> bool,
    branch_override: unsafe extern "C" fn(*mut NlExecutor, u32, *mut u32) -> bool,
    call_blocks: unsafe extern "C" fn(
        *mut NlExecutor,
        unsafe extern "C-unwind" fn(*mut c_void, *mut c_void),
        *mut c_void,
        *mut c_void,
        u64,
        *mut u32,
    ) -> bool,
    call_hle: unsafe extern "C" fn(*mut NlExecutor, *mut c_void) -> u32,
    guard: unsafe extern "C" fn(
        *mut NlExecutor,
        unsafe extern "C" fn(*mut c_void),
        *mut c_void,
    ) -> bool,
}

type Thunk = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void);
type ThrowFn = unsafe extern "C-unwind" fn(*const NlFault) -> !;

unsafe extern "C-unwind" {
    fn dispatch_recompiled_blocks_0000(cpu: *mut Context, memory: *mut NlMemory);
    fn register_recompiled_blocks_0000(executor: *mut NlExecutor);

    fn nl_memory_new(memory: *mut NlMemory, callbacks: *const c_void, throw: ThrowFn) -> NlError;
    fn nl_memory_free(memory: *mut NlMemory);
    fn nl_memory_map(
        memory: *mut NlMemory,
        address: u32,
        size: u32,
        permissions: NlPermissions,
        initial: *const u8,
        length: usize,
    ) -> NlError;
    fn nl_memory_use_flat_space(memory: *mut NlMemory) -> NlError;
    fn nl_memory_read32(
        memory: *const NlMemory,
        address: u32,
        pc: u32,
        value: *mut u32,
        fault: *mut NlFault,
    ) -> bool;
    fn nl_memory_read_bytes(
        memory: *const NlMemory,
        address: u32,
        output: *mut u8,
        length: usize,
        pc: u32,
        fault: *mut NlFault,
    ) -> bool;
    fn nl_memory_write_bytes(
        memory: *mut NlMemory,
        address: u32,
        input: *const u8,
        length: usize,
        pc: u32,
        fault: *mut NlFault,
    ) -> bool;

    fn nl_executor_new(executor: *mut NlExecutor, host: *const NlExecutorHost);
    fn nl_executor_free(executor: *mut NlExecutor);
    fn nl_executor_dispatch_count(executor: *const NlExecutor) -> u64;
    fn nl_executor_step(
        executor: *mut NlExecutor,
        cpu: *mut c_void,
        memory: *mut NlMemory,
        fault: *mut NlFault,
    ) -> bool;
    fn nl_executor_run_slice(
        executor: *mut NlExecutor,
        cpu: *mut c_void,
        memory: *mut NlMemory,
        endpoint: u64,
        thread: u32,
        fault: *mut NlFault,
    ) -> u32;
}

#[derive(Debug, PartialEq, Eq)]
struct FaultInfo {
    reason: String,
    address: u32,
    width: u32,
    pc: u32,
    access: u32,
}

impl FaultInfo {
    unsafe fn from_raw(fault: &NlFault) -> Self {
        let reason = if fault.reason.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(fault.reason) }
                .to_string_lossy()
                .into_owned()
        };
        Self {
            reason,
            address: fault.address,
            width: fault.width,
            pc: fault.pc,
            access: fault.access,
        }
    }
}

unsafe extern "C-unwind" fn throw_fault(fault: *const NlFault) -> ! {
    let info = unsafe { FaultInfo::from_raw(&*fault) };
    resume_unwind(Box::new(info));
}

unsafe extern "C" fn host_import(_: *mut NlExecutor, _: u32, _: *mut c_void) -> bool {
    false
}
unsafe extern "C" fn host_override(_: *mut NlExecutor, _: u32, _: *mut u32) -> bool {
    false
}
unsafe extern "C" fn host_call_blocks(
    _: *mut NlExecutor,
    thunk: Thunk,
    cpu: *mut c_void,
    memory: *mut c_void,
    _: u64,
    entry: *mut u32,
) -> bool {
    let caught = catch_unwind(AssertUnwindSafe(|| unsafe {
        thunk(cpu, memory);
    }));
    match caught {
        Ok(()) => true,
        Err(payload) => {
            if let Ok(info) = payload.downcast::<FaultInfo>() {
                LAST_FAULT.with(|slot| *slot.borrow_mut() = Some(*info));
            }
            unsafe { *entry = (*(cpu.cast::<Context>())).cpu.pc };
            false
        }
    }
}
unsafe extern "C" fn host_call_hle(_: *mut NlExecutor, _: *mut c_void) -> u32 {
    3
}
unsafe extern "C" fn host_guard(
    _: *mut NlExecutor,
    work: unsafe extern "C" fn(*mut c_void),
    data: *mut c_void,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| unsafe { work(data) })).is_ok()
}

thread_local! {
    static LAST_FAULT: std::cell::RefCell<Option<FaultInfo>> = const { std::cell::RefCell::new(None) };
}

static HOST: NlExecutorHost = NlExecutorHost {
    import: host_import,
    branch_override: host_override,
    call_blocks: host_call_blocks,
    call_hle: host_call_hle,
    guard: host_guard,
};

struct Ram(NlMemory);
impl Ram {
    fn new(words: &[u32], flat: bool) -> Self {
        let mut mem = NlMemory {
            flat_base: ptr::null(),
            state: ptr::null_mut(),
        };
        let err = unsafe { nl_memory_new(&mut mem, ptr::null(), throw_fault) };
        assert_eq!(err.kind, 0);
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        let rx = NlPermissions {
            readable: true,
            writable: false,
            executable: true,
        };
        let rw = NlPermissions {
            readable: true,
            writable: true,
            executable: false,
        };
        let err = unsafe { nl_memory_map(&mut mem, CODE, code.len() as u32, rx, code.as_ptr(), code.len()) };
        assert_eq!(err.kind, 0);
        let err = unsafe { nl_memory_map(&mut mem, DATA, DATA_SIZE, rw, ptr::null(), 0) };
        assert_eq!(err.kind, 0);
        if flat {
            let err = unsafe { nl_memory_use_flat_space(&mut mem) };
            assert_eq!(err.kind, 0);
        }
        Self(mem)
    }

    fn read32(&self, addr: u32) -> u32 {
        let mut val = 0u32;
        let mut fault = NlFault::default();
        assert!(unsafe { nl_memory_read32(&self.0, addr, 0, &mut val, &mut fault) });
        val
    }

    fn read_data(&self) -> Vec<u8> {
        let mut out = vec![0u8; DATA_SIZE as usize];
        let mut fault = NlFault::default();
        assert!(unsafe { nl_memory_read_bytes(&self.0, DATA, out.as_mut_ptr(), out.len(), 0, &mut fault) });
        out
    }

    fn write_data(&mut self, data: &[u8]) {
        let mut fault = NlFault::default();
        assert!(unsafe { nl_memory_write_bytes(&mut self.0, DATA, data.as_ptr(), data.len(), 0, &mut fault) });
    }
}
impl Drop for Ram {
    fn drop(&mut self) {
        unsafe { nl_memory_free(&mut self.0) };
    }
}

struct Exec(NlExecutor);
impl Exec {
    fn new() -> Self {
        let mut ex = NlExecutor { state: ptr::null_mut() };
        unsafe { nl_executor_new(&mut ex, &HOST) };
        Self(ex)
    }
}
impl Drop for Exec {
    fn drop(&mut self) {
        unsafe { nl_executor_free(&mut self.0) };
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x as u32
    }

    fn double(&mut self) -> u64 {
        const SPECIAL: [u64; 10] = [
            0x0000_0000_0000_0000,
            0x8000_0000_0000_0000,
            0x7FF0_0000_0000_0000,
            0xFFF0_0000_0000_0000,
            0x7FF8_0000_0000_0000,
            0x3FF0_0000_0000_0000,
            0x0000_0000_0000_0001,
            0x36A0_0000_0000_0000,
            0x380F_FFFF_E000_0000,
            0x47EF_FFFF_F000_0000,
        ];
        match self.next() % 4 {
            0 => SPECIAL[self.next() as usize % SPECIAL.len()],
            1 => (u64::from(self.next()) << 32) | u64::from(self.next()),
            2 => ((self.next() as i32 as f64) / 65536.0).to_bits(),
            _ => ((self.next() % 600) as f64 - 300.5).to_bits(),
        }
    }
}

fn new_context() -> Context {
    let mut ctx: Context = unsafe { std::mem::zeroed() };
    ctx.cpu.reservation_address = 0xFFFF_FFFF;
    ctx.running = true;
    ctx
}

fn random_context(rng: &mut Rng, pc: u32) -> Context {
    const SPECIAL: [u32; 6] = [0, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 32];
    let mut ctx = new_context();
    for i in 0..32 {
        ctx.cpu.gpr[i] = if rng.next() % 3 == 0 {
            SPECIAL[rng.next() as usize % SPECIAL.len()]
        } else {
            rng.next()
        };
        ctx.cpu.fpr[i] = [rng.double(), rng.double()];
    }
    ctx.cpu.gpr[BASE_REG] = DATA + 0x800 + (rng.next() % 64) * 4;
    ctx.cpu.gpr[BASE_REG + 1] = (rng.next() % 64) * 4;
    for field in &mut ctx.cpu.cr {
        *field = (rng.next() % 16) as u8;
    }
    ctx.cpu.xer = rng.next();
    ctx.cpu.lr = rng.next();
    ctx.cpu.ctr = if rng.next() % 2 == 0 { 1 } else { rng.next() };
    ctx.cpu.fpscr = rng.next() % 4;
    ctx.cpu.pc = pc;
    ctx.cpu.instruction_count = 100;
    ctx
}

fn clone_context(src: &Context) -> Context {
    let mut dst = new_context();
    unsafe {
        ptr::copy_nonoverlapping(
            (src as *const Context).cast::<u8>(),
            (&mut dst as *mut Context).cast::<u8>(),
            std::mem::size_of::<Context>(),
        );
    }
    dst
}

fn is_nan(bits: u64) -> bool {
    (bits & !(1u64 << 63)) > 0x7FF0_0000_0000_0000
}

fn check_same_cpu(expected: &Cpu, actual: &Cpu, name: &str) {
    assert_eq!(expected.gpr, actual.gpr, "{name} gpr");
    for i in 0..32 {
        for half in 0..2 {
            let (l, r) = (expected.fpr[i][half], actual.fpr[i][half]);
            assert!(l == r || (is_nan(l) && is_nan(r)), "{name} fpr[{i}][{half}]");
        }
    }
    assert_eq!(expected.cr, actual.cr, "{name} cr");
    assert_eq!(expected.xer, actual.xer, "{name} xer");
    assert_eq!(expected.lr, actual.lr, "{name} lr");
    assert_eq!(expected.ctr, actual.ctr, "{name} ctr");
    assert_eq!(expected.pc, actual.pc, "{name} pc");
    assert_eq!(expected.fpscr, actual.fpscr, "{name} fpscr");
    assert_eq!(
        (expected.reservation_valid, expected.reservation_address, expected.reservation_value),
        (actual.reservation_valid, actual.reservation_address, actual.reservation_value),
        "{name} reservation"
    );
    assert_eq!(expected.instruction_count, actual.instruction_count, "{name} count");
}

fn fixture_words() -> Vec<u32> {
    let path = env!("NWIIU_INSTRUCTIONS_FIXTURE");
    let text = std::fs::read_to_string(path).expect("read instructions fixture");
    text.lines()
        .filter_map(|line| {
            let (_, hex) = line.split_once(": 0x")?;
            u32::from_str_radix(hex.trim(), 16).ok()
        })
        .collect()
}

fn check_matches_interpreter(words: &[u32], flat: bool) {
    let mut rng = Rng(1);
    let mut interpreted = Ram::new(words, flat);
    let mut recompiled = Ram::new(words, flat);
    let mut exec = Exec::new();
    let mut data = vec![0u8; DATA_SIZE as usize];
    for round in 0..40 {
        for byte in &mut data {
            *byte = rng.next() as u8;
        }
        interpreted.write_data(&data);
        recompiled.write_data(&data);
        for (idx, &word) in words.iter().enumerate() {
            let pc = CODE + (idx as u32) * 4;
            let mut expected = random_context(&mut rng, pc);
            if round % 2 == 0 {
                expected.cpu.reservation_valid = true;
                expected.cpu.reservation_address =
                    expected.cpu.gpr[BASE_REG].wrapping_add(expected.cpu.gpr[BASE_REG + 1]);
                expected.cpu.reservation_value = interpreted.read32(expected.cpu.reservation_address);
            }
            if !flat && round % 8 == 7 {
                expected.cpu.gpr[BASE_REG] = UNMAPPED;
            }
            let mut actual = clone_context(&expected);
            actual.cpu.native_instruction_endpoint = actual.cpu.instruction_count + 1;

            let mut interp_fault = NlFault::default();
            let expected_fault = catch_unwind(AssertUnwindSafe(|| unsafe {
                let ok = nl_executor_step(
                    &mut exec.0,
                    (&mut expected as *mut Context).cast(),
                    &mut interpreted.0,
                    &mut interp_fault,
                );
                (!ok).then(|| FaultInfo::from_raw(&interp_fault))
            }))
            .unwrap_or_else(|payload| {
                Some(*payload.downcast::<FaultInfo>().expect("FaultInfo payload"))
            });

            let actual_fault = catch_unwind(AssertUnwindSafe(|| unsafe {
                dispatch_recompiled_blocks_0000(&mut actual, &mut recompiled.0);
            }))
            .err()
            .map(|payload| *payload.downcast::<FaultInfo>().expect("FaultInfo payload"));

            let name = format!("{pc:08X} ({word:08X}) flat={flat}:");
            assert_eq!(expected_fault, actual_fault, "{name} fault");
            check_same_cpu(&expected.cpu, &actual.cpu, &name);
        }
        assert_eq!(interpreted.read_data(), recompiled.read_data(), "round {round} memory");
    }
}

fn check_waits_for_turn(words: &[u32]) {
    let mut ram = Ram::new(words, false);
    let mut ctx = new_context();
    ctx.cpu.pc = CODE;
    unsafe { dispatch_recompiled_blocks_0000(&mut ctx, &mut ram.0) };
    assert_eq!((ctx.cpu.pc, ctx.cpu.instruction_count), (CODE, 0));
    ctx.cpu.native_instruction_endpoint = 2;
    unsafe { dispatch_recompiled_blocks_0000(&mut ctx, &mut ram.0) };
    assert_eq!((ctx.cpu.pc, ctx.cpu.instruction_count), (CODE + 8, 2));
}

fn check_executor_reports_fault(words: &[u32]) {
    const LOAD_WORD: u32 = 0x8384_0010;
    let load_idx = words.iter().position(|&w| w == LOAD_WORD).expect("load word");
    let mut ram = Ram::new(words, false);
    let mut ctx = new_context();
    ctx.cpu.pc = CODE + (load_idx as u32) * 4;
    ctx.cpu.gpr[BASE_REG] = UNMAPPED;
    let mut exec = Exec::new();
    unsafe { register_recompiled_blocks_0000(&mut exec.0) };
    let mut fault = NlFault::default();
    LAST_FAULT.with(|slot| *slot.borrow_mut() = None);
    let end = unsafe {
        nl_executor_run_slice(
            &mut exec.0,
            (&mut ctx as *mut Context).cast(),
            &mut ram.0,
            10,
            1,
            &mut fault,
        )
    };
    assert_eq!(end, 5); // NL_SLICE_END_THREW
    let recorded = LAST_FAULT.with(|slot| slot.borrow_mut().take()).expect("recorded fault");
    assert_eq!(recorded.address, UNMAPPED + 0x10);
    assert_eq!(recorded.width, 4);
    assert_eq!(recorded.access, 0);
    assert_eq!(ctx.cpu.instruction_count, 1);
    assert_eq!(unsafe { nl_executor_dispatch_count(&exec.0) }, 1);
}

fn main() {
    let words = fixture_words();
    assert!(words.len() > 300, "fixture lists its instructions");
    check_matches_interpreter(&words, false);
    check_matches_interpreter(&words, true);
    check_waits_for_turn(&words);
    check_executor_reports_fault(&words);
    println!("recompiled_code_test: {} instructions verified (paged + flat)", words.len());
}
