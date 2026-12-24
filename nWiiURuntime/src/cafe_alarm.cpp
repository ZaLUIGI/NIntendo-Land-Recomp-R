#include "runtime/cafe_coreinit.h"

#include "runtime/cafe_runtime.h"
#include "runtime/machine.h"

namespace nwii::runtime {
namespace {
uint64_t join_registers(uint32_t high, uint32_t low) {
    return uint64_t{high} << 32 | low;
}
} // namespace

void CafeCoreinit::check_alarm(uint32_t alarm, uint32_t pc,
                               MemoryAccess access) const {
    validate_range(alarm, abi::kOsAlarmSize, pc, MemoryAccess::read);
    if (access == MemoryAccess::write) {
        validate_range(alarm, abi::kOsAlarmSize, pc, MemoryAccess::write);
    }
    if (abi::read_u32(memory_, alarm, abi::kAlarmTagOffset, pc) !=
        abi::kOsAlarmTag) {
        fault("invalid alarm", alarm, abi::kOsAlarmSize, pc,
              MemoryAccess::read);
    }
    if (machine_ == nullptr) {
        fault("alarm requires Cafe scheduler", alarm, abi::kOsAlarmSize, pc);
    }
}

void CafeCoreinit::arm_alarm(uint32_t alarm, uint64_t fire_tick,
                             uint64_t period, uint32_t callback,
                             uint32_t pc) {
    abi::write_u32(memory_, alarm, abi::kAlarmCallbackOffset, callback, pc);
    abi::write_u64(memory_, alarm, abi::kAlarmNextFireOffset, fire_tick, pc);
    abi::write_u64(memory_, alarm, abi::kAlarmPeriodOffset, period, pc);
    abi::write_u32(memory_, alarm, abi::kAlarmStateOffset, 1, pc);
    abi::write_u32(memory_, alarm, abi::kAlarmContextOffset, 0, pc);
    machine_->arm_alarm(alarm, fire_tick, period, callback);
}

void CafeCoreinit::register_alarm_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "OSCreateAlarm",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            validate_range(alarm, abi::kOsAlarmSize, cpu.pc,
                           MemoryAccess::write);
            if (machine_ != nullptr) {
                machine_->disarm_alarm(alarm);
            }
            for (uint32_t offset = 0; offset < abi::kOsAlarmSize;
                 offset += 4) {
                abi::write_u32(memory_, alarm, offset, 0, cpu.pc);
            }
            abi::write_u32(memory_, alarm, abi::kAlarmTagOffset,
                           abi::kOsAlarmTag, cpu.pc);
            abi::write_u32(
                memory_, alarm,
                abi::kAlarmThreadQueueOffset +
                    abi::kThreadQueueParentOffset,
                alarm, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetAlarmUserData",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            check_alarm(alarm, cpu.pc, MemoryAccess::write);
            abi::write_u32(memory_, alarm, abi::kAlarmUserDataOffset,
                           cpu.gpr[4], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetAlarmUserData",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            check_alarm(alarm, cpu.pc, MemoryAccess::read);
            cpu.gpr[3] = abi::read_u32(memory_, alarm,
                                       abi::kAlarmUserDataOffset, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetAlarm",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            check_alarm(alarm, cpu.pc, MemoryAccess::write);
            const uint64_t delay = join_registers(cpu.gpr[5], cpu.gpr[6]);
            arm_alarm(alarm, machine_->current_time_ticks() + delay, 0,
                      cpu.gpr[7], cpu.pc);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetPeriodicAlarm",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            check_alarm(alarm, cpu.pc, MemoryAccess::write);
            uint64_t start = join_registers(cpu.gpr[5], cpu.gpr[6]);
            const uint64_t interval = join_registers(cpu.gpr[7], cpu.gpr[8]);
            if (start == 0) {
                start = machine_->current_time_ticks() + interval;
            }
            arm_alarm(alarm, start, interval, cpu.gpr[9], cpu.pc);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSCancelAlarm",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t alarm = cpu.gpr[3];
            check_alarm(alarm, cpu.pc, MemoryAccess::write);
            const bool was_armed = machine_->disarm_alarm(alarm);
            abi::write_u32(memory_, alarm, abi::kAlarmStateOffset, 0, cpu.pc);
            machine_->wake_waiters(alarm);
            cpu.gpr[3] = was_armed;
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
