// Few blocks use both parameters.
#![allow(unused_variables)]

use nl_ppc::*;

fn block_00001000(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001000;
    // 0x00001000: 0x1C677FFF
    cpu.count();
    mulli(cpu, 3, 7, 32767);
}

fn block_00001004(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001004;
    // 0x00001004: 0x20677FFF
    cpu.count();
    subfic(cpu, 3, 7, 32767);
}

fn block_00001008(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001008;
    // 0x00001008: 0x30677FFF
    cpu.count();
    addic(cpu, 3, 7, 32767, false);
}

fn block_0000100c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000100C;
    // 0x0000100C: 0x34677FFF
    cpu.count();
    addic(cpu, 3, 7, 32767, true);
}

fn block_00001010(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001010;
    // 0x00001010: 0x38677FFF
    cpu.count();
    addi(cpu, 3, 7, 32767);
}

fn block_00001014(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001014;
    // 0x00001014: 0x3C677FFF
    cpu.count();
    addis(cpu, 3, 7, 32767);
}

fn block_00001018(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001018;
    // 0x00001018: 0x60677FFF
    cpu.count();
    ori(cpu, 7, 3, 0x7FFF);
}

fn block_0000101c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000101C;
    // 0x0000101C: 0x64677FFF
    cpu.count();
    ori(cpu, 7, 3, 0x7FFF0000);
}

fn block_00001020(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001020;
    // 0x00001020: 0x68677FFF
    cpu.count();
    xori(cpu, 7, 3, 0x7FFF);
}

fn block_00001024(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001024;
    // 0x00001024: 0x6C677FFF
    cpu.count();
    xori(cpu, 7, 3, 0x7FFF0000);
}

fn block_00001028(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001028;
    // 0x00001028: 0x70677FFF
    cpu.count();
    andi_dot(cpu, 7, 3, 0x7FFF);
}

fn block_0000102c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000102C;
    // 0x0000102C: 0x74677FFF
    cpu.count();
    andi_dot(cpu, 7, 3, 0x7FFF0000);
}

fn block_00001030(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001030;
    // 0x00001030: 0x29077FFF
    cpu.count();
    cmpli(cpu, 2, 7, 32767);
}

fn block_00001034(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001034;
    // 0x00001034: 0x2D077FFF
    cpu.count();
    cmpi(cpu, 2, 7, 32767);
}

fn block_00001038(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001038;
    // 0x00001038: 0x1C678000
    cpu.count();
    mulli(cpu, 3, 7, -32768);
}

fn block_0000103c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000103C;
    // 0x0000103C: 0x20678000
    cpu.count();
    subfic(cpu, 3, 7, -32768);
}

fn block_00001040(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001040;
    // 0x00001040: 0x30678000
    cpu.count();
    addic(cpu, 3, 7, -32768, false);
}

fn block_00001044(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001044;
    // 0x00001044: 0x34678000
    cpu.count();
    addic(cpu, 3, 7, -32768, true);
}

fn block_00001048(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001048;
    // 0x00001048: 0x38678000
    cpu.count();
    addi(cpu, 3, 7, -32768);
}

fn block_0000104c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000104C;
    // 0x0000104C: 0x3C678000
    cpu.count();
    addis(cpu, 3, 7, -32768);
}

fn block_00001050(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001050;
    // 0x00001050: 0x60678000
    cpu.count();
    ori(cpu, 7, 3, 0x8000);
}

fn block_00001054(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001054;
    // 0x00001054: 0x64678000
    cpu.count();
    ori(cpu, 7, 3, 0x80000000);
}

fn block_00001058(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001058;
    // 0x00001058: 0x68678000
    cpu.count();
    xori(cpu, 7, 3, 0x8000);
}

fn block_0000105c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000105C;
    // 0x0000105C: 0x6C678000
    cpu.count();
    xori(cpu, 7, 3, 0x80000000);
}

fn block_00001060(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001060;
    // 0x00001060: 0x70678000
    cpu.count();
    andi_dot(cpu, 7, 3, 0x8000);
}

fn block_00001064(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001064;
    // 0x00001064: 0x74678000
    cpu.count();
    andi_dot(cpu, 7, 3, 0x80000000);
}

fn block_00001068(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001068;
    // 0x00001068: 0x29078000
    cpu.count();
    cmpli(cpu, 2, 7, 32768);
}

fn block_0000106c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000106C;
    // 0x0000106C: 0x2D078000
    cpu.count();
    cmpi(cpu, 2, 7, -32768);
}

fn block_00001070(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001070;
    // 0x00001070: 0x1C67FFFF
    cpu.count();
    mulli(cpu, 3, 7, -1);
}

fn block_00001074(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001074;
    // 0x00001074: 0x2067FFFF
    cpu.count();
    subfic(cpu, 3, 7, -1);
}

fn block_00001078(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001078;
    // 0x00001078: 0x3067FFFF
    cpu.count();
    addic(cpu, 3, 7, -1, false);
}

fn block_0000107c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000107C;
    // 0x0000107C: 0x3467FFFF
    cpu.count();
    addic(cpu, 3, 7, -1, true);
}

fn block_00001080(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001080;
    // 0x00001080: 0x3867FFFF
    cpu.count();
    addi(cpu, 3, 7, -1);
}

fn block_00001084(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001084;
    // 0x00001084: 0x3C67FFFF
    cpu.count();
    addis(cpu, 3, 7, -1);
}

fn block_00001088(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001088;
    // 0x00001088: 0x6067FFFF
    cpu.count();
    ori(cpu, 7, 3, 0xFFFF);
}

fn block_0000108c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000108C;
    // 0x0000108C: 0x6467FFFF
    cpu.count();
    ori(cpu, 7, 3, 0xFFFF0000);
}

fn block_00001090(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001090;
    // 0x00001090: 0x6867FFFF
    cpu.count();
    xori(cpu, 7, 3, 0xFFFF);
}

fn block_00001094(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001094;
    // 0x00001094: 0x6C67FFFF
    cpu.count();
    xori(cpu, 7, 3, 0xFFFF0000);
}

fn block_00001098(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001098;
    // 0x00001098: 0x7067FFFF
    cpu.count();
    andi_dot(cpu, 7, 3, 0xFFFF);
}

fn block_0000109c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000109C;
    // 0x0000109C: 0x7467FFFF
    cpu.count();
    andi_dot(cpu, 7, 3, 0xFFFF0000);
}

fn block_000010a0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010A0;
    // 0x000010A0: 0x2907FFFF
    cpu.count();
    cmpli(cpu, 2, 7, 65535);
}

fn block_000010a4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010A4;
    // 0x000010A4: 0x2D07FFFF
    cpu.count();
    cmpi(cpu, 2, 7, -1);
}

fn block_000010a8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010A8;
    // 0x000010A8: 0x38600005
    cpu.count();
    addi(cpu, 3, 0, 5);
}

fn block_000010ac(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010AC;
    // 0x000010AC: 0x3C600005
    cpu.count();
    addis(cpu, 3, 0, 5);
}

fn block_000010b0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010B0;
    // 0x000010B0: 0x50E3003E
    cpu.count();
    rlwimi(cpu, 3, 7, 0, 0, 31, false);
}

fn block_000010b4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010B4;
    // 0x000010B4: 0x54E3003E
    cpu.count();
    rlwinm(cpu, 3, 7, 0, 0, 31, false);
}

fn block_000010b8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010B8;
    // 0x000010B8: 0x5CE3403E
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 0, 31, false);
}

fn block_000010bc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010BC;
    // 0x000010BC: 0x7CE30670
    cpu.count();
    srawi(cpu, 3, 7, 0, false);
}

fn block_000010c0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010C0;
    // 0x000010C0: 0x50E3003F
    cpu.count();
    rlwimi(cpu, 3, 7, 0, 0, 31, true);
}

fn block_000010c4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010C4;
    // 0x000010C4: 0x54E3003F
    cpu.count();
    rlwinm(cpu, 3, 7, 0, 0, 31, true);
}

fn block_000010c8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010C8;
    // 0x000010C8: 0x5CE3403F
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 0, 31, true);
}

fn block_000010cc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010CC;
    // 0x000010CC: 0x7CE30671
    cpu.count();
    srawi(cpu, 3, 7, 0, true);
}

fn block_000010d0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010D0;
    // 0x000010D0: 0x50E3460E
    cpu.count();
    rlwimi(cpu, 3, 7, 8, 24, 7, false);
}

fn block_000010d4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010D4;
    // 0x000010D4: 0x54E3460E
    cpu.count();
    rlwinm(cpu, 3, 7, 8, 24, 7, false);
}

fn block_000010d8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010D8;
    // 0x000010D8: 0x5CE3460E
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 24, 7, false);
}

fn block_000010dc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010DC;
    // 0x000010DC: 0x7CE34670
    cpu.count();
    srawi(cpu, 3, 7, 8, false);
}

fn block_000010e0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010E0;
    // 0x000010E0: 0x50E3460F
    cpu.count();
    rlwimi(cpu, 3, 7, 8, 24, 7, true);
}

fn block_000010e4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010E4;
    // 0x000010E4: 0x54E3460F
    cpu.count();
    rlwinm(cpu, 3, 7, 8, 24, 7, true);
}

fn block_000010e8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010E8;
    // 0x000010E8: 0x5CE3460F
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 24, 7, true);
}

fn block_000010ec(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010EC;
    // 0x000010EC: 0x7CE34671
    cpu.count();
    srawi(cpu, 3, 7, 8, true);
}

fn block_000010f0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010F0;
    // 0x000010F0: 0x50E3F94A
    cpu.count();
    rlwimi(cpu, 3, 7, 31, 5, 5, false);
}

fn block_000010f4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010F4;
    // 0x000010F4: 0x54E3F94A
    cpu.count();
    rlwinm(cpu, 3, 7, 31, 5, 5, false);
}

fn block_000010f8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010F8;
    // 0x000010F8: 0x5CE3414A
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 5, 5, false);
}

fn block_000010fc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000010FC;
    // 0x000010FC: 0x7CE3FE70
    cpu.count();
    srawi(cpu, 3, 7, 31, false);
}

fn block_00001100(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001100;
    // 0x00001100: 0x50E3F94B
    cpu.count();
    rlwimi(cpu, 3, 7, 31, 5, 5, true);
}

fn block_00001104(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001104;
    // 0x00001104: 0x54E3F94B
    cpu.count();
    rlwinm(cpu, 3, 7, 31, 5, 5, true);
}

fn block_00001108(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001108;
    // 0x00001108: 0x5CE3414B
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 5, 5, true);
}

fn block_0000110c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000110C;
    // 0x0000110C: 0x7CE3FE71
    cpu.count();
    srawi(cpu, 3, 7, 31, true);
}

fn block_00001110(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001110;
    // 0x00001110: 0x50E31C38
    cpu.count();
    rlwimi(cpu, 3, 7, 3, 16, 28, false);
}

fn block_00001114(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001114;
    // 0x00001114: 0x54E31C38
    cpu.count();
    rlwinm(cpu, 3, 7, 3, 16, 28, false);
}

fn block_00001118(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001118;
    // 0x00001118: 0x5CE34438
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 16, 28, false);
}

fn block_0000111c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000111C;
    // 0x0000111C: 0x7CE31E70
    cpu.count();
    srawi(cpu, 3, 7, 3, false);
}

fn block_00001120(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001120;
    // 0x00001120: 0x50E31C39
    cpu.count();
    rlwimi(cpu, 3, 7, 3, 16, 28, true);
}

fn block_00001124(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001124;
    // 0x00001124: 0x54E31C39
    cpu.count();
    rlwinm(cpu, 3, 7, 3, 16, 28, true);
}

fn block_00001128(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001128;
    // 0x00001128: 0x5CE34439
    cpu.count();
    rlwnm(cpu, 3, 7, 8, 16, 28, true);
}

fn block_0000112c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000112C;
    // 0x0000112C: 0x7CE31E71
    cpu.count();
    srawi(cpu, 3, 7, 3, true);
}

fn block_00001130(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001130;
    // 0x00001130: 0x7C674010
    cpu.count();
    subfc(cpu, 3, 7, 8, false);
}

fn block_00001134(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001134;
    // 0x00001134: 0x7C674014
    cpu.count();
    addc(cpu, 3, 7, 8, false);
}

fn block_00001138(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001138;
    // 0x00001138: 0x7C674016
    cpu.count();
    mulhwu(cpu, 3, 7, 8, false);
}

fn block_0000113c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000113C;
    // 0x0000113C: 0x7C674030
    cpu.count();
    slw(cpu, 7, 3, 8, false);
}

fn block_00001140(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001140;
    // 0x00001140: 0x7C674038
    cpu.count();
    and_(cpu, 7, 3, 8, false);
}

fn block_00001144(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001144;
    // 0x00001144: 0x7C674050
    cpu.count();
    subf(cpu, 3, 7, 8, false);
}

fn block_00001148(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001148;
    // 0x00001148: 0x7C674078
    cpu.count();
    andc(cpu, 7, 3, 8, false);
}

fn block_0000114c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000114C;
    // 0x0000114C: 0x7C674096
    cpu.count();
    mulhw(cpu, 3, 7, 8, false);
}

fn block_00001150(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001150;
    // 0x00001150: 0x7C6740F8
    cpu.count();
    nor_(cpu, 7, 3, 8, false);
}

fn block_00001154(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001154;
    // 0x00001154: 0x7C674110
    cpu.count();
    subfe(cpu, 3, 7, 8, false);
}

fn block_00001158(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001158;
    // 0x00001158: 0x7C674114
    cpu.count();
    adde(cpu, 3, 7, 8, false);
}

fn block_0000115c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000115C;
    // 0x0000115C: 0x7C6741D6
    cpu.count();
    mullw(cpu, 3, 7, 8, false);
}

fn block_00001160(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001160;
    // 0x00001160: 0x7C674214
    cpu.count();
    add(cpu, 3, 7, 8, false);
}

fn block_00001164(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001164;
    // 0x00001164: 0x7C674278
    cpu.count();
    xor_(cpu, 7, 3, 8, false);
}

fn block_00001168(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001168;
    // 0x00001168: 0x7C674338
    cpu.count();
    orc(cpu, 7, 3, 8, false);
}

fn block_0000116c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000116C;
    // 0x0000116C: 0x7C674378
    cpu.count();
    or_(cpu, 7, 3, 8, false);
}

fn block_00001170(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001170;
    // 0x00001170: 0x7C674396
    cpu.count();
    divwu(cpu, 3, 7, 8, false);
}

fn block_00001174(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001174;
    // 0x00001174: 0x7C6743D6
    cpu.count();
    divw(cpu, 3, 7, 8, false, false);
}

fn block_00001178(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001178;
    // 0x00001178: 0x7C674430
    cpu.count();
    srw(cpu, 7, 3, 8, false);
}

fn block_0000117c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000117C;
    // 0x0000117C: 0x7C674630
    cpu.count();
    sraw(cpu, 7, 3, 8, false);
}

fn block_00001180(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001180;
    // 0x00001180: 0x7C6747D6
    cpu.count();
    divw(cpu, 3, 7, 8, true, false);
}

fn block_00001184(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001184;
    // 0x00001184: 0x7C670034
    cpu.count();
    cntlzw(cpu, 7, 3, false);
}

fn block_00001188(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001188;
    // 0x00001188: 0x7C6700D0
    cpu.count();
    neg(cpu, 3, 7, false);
}

fn block_0000118c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000118C;
    // 0x0000118C: 0x7C670190
    cpu.count();
    subfze(cpu, 3, 7, false, false);
}

fn block_00001190(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001190;
    // 0x00001190: 0x7C670194
    cpu.count();
    addze(cpu, 3, 7, false, false);
}

fn block_00001194(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001194;
    // 0x00001194: 0x7C670590
    cpu.count();
    subfze(cpu, 3, 7, true, false);
}

fn block_00001198(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001198;
    // 0x00001198: 0x7C670594
    cpu.count();
    addze(cpu, 3, 7, true, false);
}

fn block_0000119c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000119C;
    // 0x0000119C: 0x7C670734
    cpu.count();
    extsh(cpu, 7, 3, false);
}

fn block_000011a0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011A0;
    // 0x000011A0: 0x7C670774
    cpu.count();
    extsb(cpu, 7, 3, false);
}

fn block_000011a4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011A4;
    // 0x000011A4: 0x7C674011
    cpu.count();
    subfc(cpu, 3, 7, 8, true);
}

fn block_000011a8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011A8;
    // 0x000011A8: 0x7C674015
    cpu.count();
    addc(cpu, 3, 7, 8, true);
}

fn block_000011ac(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011AC;
    // 0x000011AC: 0x7C674017
    cpu.count();
    mulhwu(cpu, 3, 7, 8, true);
}

fn block_000011b0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011B0;
    // 0x000011B0: 0x7C674031
    cpu.count();
    slw(cpu, 7, 3, 8, true);
}

fn block_000011b4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011B4;
    // 0x000011B4: 0x7C674039
    cpu.count();
    and_(cpu, 7, 3, 8, true);
}

fn block_000011b8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011B8;
    // 0x000011B8: 0x7C674051
    cpu.count();
    subf(cpu, 3, 7, 8, true);
}

fn block_000011bc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011BC;
    // 0x000011BC: 0x7C674079
    cpu.count();
    andc(cpu, 7, 3, 8, true);
}

fn block_000011c0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011C0;
    // 0x000011C0: 0x7C674097
    cpu.count();
    mulhw(cpu, 3, 7, 8, true);
}

fn block_000011c4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011C4;
    // 0x000011C4: 0x7C6740F9
    cpu.count();
    nor_(cpu, 7, 3, 8, true);
}

fn block_000011c8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011C8;
    // 0x000011C8: 0x7C674111
    cpu.count();
    subfe(cpu, 3, 7, 8, true);
}

fn block_000011cc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011CC;
    // 0x000011CC: 0x7C674115
    cpu.count();
    adde(cpu, 3, 7, 8, true);
}

fn block_000011d0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011D0;
    // 0x000011D0: 0x7C6741D7
    cpu.count();
    mullw(cpu, 3, 7, 8, true);
}

fn block_000011d4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011D4;
    // 0x000011D4: 0x7C674215
    cpu.count();
    add(cpu, 3, 7, 8, true);
}

fn block_000011d8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011D8;
    // 0x000011D8: 0x7C674279
    cpu.count();
    xor_(cpu, 7, 3, 8, true);
}

fn block_000011dc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011DC;
    // 0x000011DC: 0x7C674339
    cpu.count();
    orc(cpu, 7, 3, 8, true);
}

fn block_000011e0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011E0;
    // 0x000011E0: 0x7C674379
    cpu.count();
    or_(cpu, 7, 3, 8, true);
}

fn block_000011e4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011E4;
    // 0x000011E4: 0x7C674397
    cpu.count();
    divwu(cpu, 3, 7, 8, true);
}

fn block_000011e8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011E8;
    // 0x000011E8: 0x7C6743D7
    cpu.count();
    divw(cpu, 3, 7, 8, false, true);
}

fn block_000011ec(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011EC;
    // 0x000011EC: 0x7C674431
    cpu.count();
    srw(cpu, 7, 3, 8, true);
}

fn block_000011f0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011F0;
    // 0x000011F0: 0x7C674631
    cpu.count();
    sraw(cpu, 7, 3, 8, true);
}

fn block_000011f4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011F4;
    // 0x000011F4: 0x7C6747D7
    cpu.count();
    divw(cpu, 3, 7, 8, true, true);
}

fn block_000011f8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011F8;
    // 0x000011F8: 0x7C670035
    cpu.count();
    cntlzw(cpu, 7, 3, true);
}

fn block_000011fc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000011FC;
    // 0x000011FC: 0x7C6700D1
    cpu.count();
    neg(cpu, 3, 7, true);
}

fn block_00001200(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001200;
    // 0x00001200: 0x7C670191
    cpu.count();
    subfze(cpu, 3, 7, false, true);
}

fn block_00001204(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001204;
    // 0x00001204: 0x7C670195
    cpu.count();
    addze(cpu, 3, 7, false, true);
}

fn block_00001208(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001208;
    // 0x00001208: 0x7C670591
    cpu.count();
    subfze(cpu, 3, 7, true, true);
}

fn block_0000120c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000120C;
    // 0x0000120C: 0x7C670595
    cpu.count();
    addze(cpu, 3, 7, true, true);
}

fn block_00001210(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001210;
    // 0x00001210: 0x7C670735
    cpu.count();
    extsh(cpu, 7, 3, true);
}

fn block_00001214(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001214;
    // 0x00001214: 0x7C670775
    cpu.count();
    extsb(cpu, 7, 3, true);
}

fn block_00001218(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001218;
    // 0x00001218: 0x7D074000
    cpu.count();
    cmp(cpu, 2, 7, 8);
}

fn block_0000121c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000121C;
    // 0x0000121C: 0x7D074040
    cpu.count();
    cmpl(cpu, 2, 7, 8);
}

fn block_00001220(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001220;
    // 0x00001220: 0x7C274008
    cpu.count();
    tw(cpu, 0x1, 7, 8);
}

fn block_00001224(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001224;
    // 0x00001224: 0x7C474008
    cpu.count();
    tw(cpu, 0x2, 7, 8);
}

fn block_00001228(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001228;
    // 0x00001228: 0x7C874008
    cpu.count();
    tw(cpu, 0x4, 7, 8);
}

fn block_0000122c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000122C;
    // 0x0000122C: 0x7D074008
    cpu.count();
    tw(cpu, 0x8, 7, 8);
}

fn block_00001230(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001230;
    // 0x00001230: 0x7E074008
    cpu.count();
    tw(cpu, 0x10, 7, 8);
}

fn block_00001234(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001234;
    // 0x00001234: 0x7C600026
    cpu.count();
    mfcr(cpu, 3);
}

fn block_00001238(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001238;
    // 0x00001238: 0x7C6802A6
    cpu.count();
    mfspr(cpu, 3, 8);
}

fn block_0000123c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000123C;
    // 0x0000123C: 0x7C6803A6
    cpu.count();
    mtspr(cpu, 3, 8);
}

fn block_00001240(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001240;
    // 0x00001240: 0x7C6902A6
    cpu.count();
    mfspr(cpu, 3, 9);
}

fn block_00001244(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001244;
    // 0x00001244: 0x7C6903A6
    cpu.count();
    mtspr(cpu, 3, 9);
}

fn block_00001248(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001248;
    // 0x00001248: 0x7C62E3A6
    cpu.count();
    mtspr(cpu, 3, 898);
}

fn block_0000124c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000124C;
    // 0x0000124C: 0x7C04286C
    cpu.count();
    dcbst(cpu);
}

fn block_00001250(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001250;
    // 0x00001250: 0x7C0428AC
    cpu.count();
    dcbf(cpu);
}

fn block_00001254(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001254;
    // 0x00001254: 0x7C042FEC
    cpu.count();
    dcbz(cpu, memory, 4, 5);
}

fn block_00001258(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001258;
    // 0x00001258: 0x7C642828
    cpu.count();
    lwarx(cpu, memory, 3, 4, 5);
}

fn block_0000125c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000125C;
    // 0x0000125C: 0x7C64282E
    cpu.count();
    lwzx(cpu, memory, 3, 4, 5);
}

fn block_00001260(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001260;
    // 0x00001260: 0x7C64286E
    cpu.count();
    lwzux(cpu, memory, 3, 4, 5);
}

fn block_00001264(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001264;
    // 0x00001264: 0x7C6428AE
    cpu.count();
    lbzx(cpu, memory, 3, 4, 5);
}

fn block_00001268(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001268;
    // 0x00001268: 0x7C6428EE
    cpu.count();
    lbzux(cpu, memory, 3, 4, 5);
}

fn block_0000126c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000126C;
    // 0x0000126C: 0x7C64292E
    cpu.count();
    stwx(cpu, memory, 3, 4, 5);
}

fn block_00001270(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001270;
    // 0x00001270: 0x7C64296E
    cpu.count();
    stwux(cpu, memory, 3, 4, 5);
}

fn block_00001274(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001274;
    // 0x00001274: 0x7C6429AE
    cpu.count();
    stbx(cpu, memory, 3, 4, 5);
}

fn block_00001278(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001278;
    // 0x00001278: 0x7C6429EE
    cpu.count();
    stbux(cpu, memory, 3, 4, 5);
}

fn block_0000127c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000127C;
    // 0x0000127C: 0x7C642A2E
    cpu.count();
    lhzx(cpu, memory, 3, 4, 5);
}

fn block_00001280(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001280;
    // 0x00001280: 0x7C642A6E
    cpu.count();
    lhzux(cpu, memory, 3, 4, 5);
}

fn block_00001284(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001284;
    // 0x00001284: 0x7C642AAE
    cpu.count();
    lhax(cpu, memory, 3, 4, 5);
}

fn block_00001288(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001288;
    // 0x00001288: 0x7C642AEE
    cpu.count();
    lhaux(cpu, memory, 3, 4, 5);
}

fn block_0000128c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000128C;
    // 0x0000128C: 0x7C642B2E
    cpu.count();
    sthx(cpu, memory, 3, 4, 5);
}

fn block_00001290(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001290;
    // 0x00001290: 0x7C642B6E
    cpu.count();
    sthux(cpu, memory, 3, 4, 5);
}

fn block_00001294(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001294;
    // 0x00001294: 0x7C642C2C
    cpu.count();
    lwbrx(cpu, memory, 3, 4, 5);
}

fn block_00001298(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001298;
    // 0x00001298: 0x7C642C2E
    cpu.count();
    lfsx(cpu, memory, 3, 4, 5);
}

fn block_0000129c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000129C;
    // 0x0000129C: 0x7C642C6E
    cpu.count();
    lfsux(cpu, memory, 3, 4, 5);
}

fn block_000012a0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012A0;
    // 0x000012A0: 0x7C642D2C
    cpu.count();
    stwbrx(cpu, memory, 3, 4, 5);
}

fn block_000012a4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012A4;
    // 0x000012A4: 0x7C642D2E
    cpu.count();
    stfsx(cpu, memory, 3, 4, 5);
}

fn block_000012a8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012A8;
    // 0x000012A8: 0x7C642D6E
    cpu.count();
    stfsux(cpu, memory, 3, 4, 5);
}

fn block_000012ac(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012AC;
    // 0x000012AC: 0x7C642FAE
    cpu.count();
    stfiwx(cpu, memory, 3, 4, 5);
}

fn block_000012b0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012B0;
    // 0x000012B0: 0x7C64292D
    cpu.count();
    stwcx(cpu, memory, 3, 4, 5);
}

fn block_000012b4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012B4;
    // 0x000012B4: 0x7F8404AA
    cpu.count();
    lswi(cpu, memory, 28, 4, 0);
}

fn block_000012b8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012B8;
    // 0x000012B8: 0x7F8405AA
    cpu.count();
    stswi(cpu, memory, 28, 4, 0);
}

fn block_000012bc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012BC;
    // 0x000012BC: 0x7F840CAA
    cpu.count();
    lswi(cpu, memory, 28, 4, 1);
}

fn block_000012c0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012C0;
    // 0x000012C0: 0x7F840DAA
    cpu.count();
    stswi(cpu, memory, 28, 4, 1);
}

fn block_000012c4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012C4;
    // 0x000012C4: 0x7F843CAA
    cpu.count();
    lswi(cpu, memory, 28, 4, 7);
}

fn block_000012c8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012C8;
    // 0x000012C8: 0x7F843DAA
    cpu.count();
    stswi(cpu, memory, 28, 4, 7);
}

fn block_000012cc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012CC;
    // 0x000012CC: 0x83840010
    cpu.count();
    lwz(cpu, memory, 28, 4, 16);
}

fn block_000012d0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012D0;
    // 0x000012D0: 0x8384FFF0
    cpu.count();
    lwz(cpu, memory, 28, 4, -16);
}

fn block_000012d4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012D4;
    // 0x000012D4: 0x87840010
    cpu.count();
    lwzu(cpu, memory, 28, 4, 16);
}

fn block_000012d8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012D8;
    // 0x000012D8: 0x8784FFF0
    cpu.count();
    lwzu(cpu, memory, 28, 4, -16);
}

fn block_000012dc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012DC;
    // 0x000012DC: 0x8B840010
    cpu.count();
    lbz(cpu, memory, 28, 4, 16);
}

fn block_000012e0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012E0;
    // 0x000012E0: 0x8B84FFF0
    cpu.count();
    lbz(cpu, memory, 28, 4, -16);
}

fn block_000012e4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012E4;
    // 0x000012E4: 0x8F840010
    cpu.count();
    lbzu(cpu, memory, 28, 4, 16);
}

fn block_000012e8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012E8;
    // 0x000012E8: 0x8F84FFF0
    cpu.count();
    lbzu(cpu, memory, 28, 4, -16);
}

fn block_000012ec(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012EC;
    // 0x000012EC: 0x93840010
    cpu.count();
    stw(cpu, memory, 28, 4, 16);
}

fn block_000012f0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012F0;
    // 0x000012F0: 0x9384FFF0
    cpu.count();
    stw(cpu, memory, 28, 4, -16);
}

fn block_000012f4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012F4;
    // 0x000012F4: 0x97840010
    cpu.count();
    stwu(cpu, memory, 28, 4, 16);
}

fn block_000012f8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012F8;
    // 0x000012F8: 0x9784FFF0
    cpu.count();
    stwu(cpu, memory, 28, 4, -16);
}

fn block_000012fc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000012FC;
    // 0x000012FC: 0x9B840010
    cpu.count();
    stb(cpu, memory, 28, 4, 16);
}

fn block_00001300(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001300;
    // 0x00001300: 0x9B84FFF0
    cpu.count();
    stb(cpu, memory, 28, 4, -16);
}

fn block_00001304(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001304;
    // 0x00001304: 0x9F840010
    cpu.count();
    stbu(cpu, memory, 28, 4, 16);
}

fn block_00001308(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001308;
    // 0x00001308: 0x9F84FFF0
    cpu.count();
    stbu(cpu, memory, 28, 4, -16);
}

fn block_0000130c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000130C;
    // 0x0000130C: 0xA3840010
    cpu.count();
    lhz(cpu, memory, 28, 4, 16);
}

fn block_00001310(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001310;
    // 0x00001310: 0xA384FFF0
    cpu.count();
    lhz(cpu, memory, 28, 4, -16);
}

fn block_00001314(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001314;
    // 0x00001314: 0xA7840010
    cpu.count();
    lhzu(cpu, memory, 28, 4, 16);
}

fn block_00001318(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001318;
    // 0x00001318: 0xA784FFF0
    cpu.count();
    lhzu(cpu, memory, 28, 4, -16);
}

fn block_0000131c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000131C;
    // 0x0000131C: 0xAB840010
    cpu.count();
    lha(cpu, memory, 28, 4, 16);
}

fn block_00001320(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001320;
    // 0x00001320: 0xAB84FFF0
    cpu.count();
    lha(cpu, memory, 28, 4, -16);
}

fn block_00001324(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001324;
    // 0x00001324: 0xAF840010
    cpu.count();
    lhau(cpu, memory, 28, 4, 16);
}

fn block_00001328(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001328;
    // 0x00001328: 0xAF84FFF0
    cpu.count();
    lhau(cpu, memory, 28, 4, -16);
}

fn block_0000132c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000132C;
    // 0x0000132C: 0xB3840010
    cpu.count();
    sth(cpu, memory, 28, 4, 16);
}

fn block_00001330(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001330;
    // 0x00001330: 0xB384FFF0
    cpu.count();
    sth(cpu, memory, 28, 4, -16);
}

fn block_00001334(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001334;
    // 0x00001334: 0xB7840010
    cpu.count();
    sthu(cpu, memory, 28, 4, 16);
}

fn block_00001338(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001338;
    // 0x00001338: 0xB784FFF0
    cpu.count();
    sthu(cpu, memory, 28, 4, -16);
}

fn block_0000133c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000133C;
    // 0x0000133C: 0xBB840010
    cpu.count();
    lmw(cpu, memory, 28, 4, 16);
}

fn block_00001340(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001340;
    // 0x00001340: 0xBB84FFF0
    cpu.count();
    lmw(cpu, memory, 28, 4, -16);
}

fn block_00001344(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001344;
    // 0x00001344: 0xBF840010
    cpu.count();
    stmw(cpu, memory, 28, 4, 16);
}

fn block_00001348(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001348;
    // 0x00001348: 0xBF84FFF0
    cpu.count();
    stmw(cpu, memory, 28, 4, -16);
}

fn block_0000134c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000134C;
    // 0x0000134C: 0xC3840010
    cpu.count();
    lfs(cpu, memory, 28, 4, 16);
}

fn block_00001350(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001350;
    // 0x00001350: 0xC384FFF0
    cpu.count();
    lfs(cpu, memory, 28, 4, -16);
}

fn block_00001354(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001354;
    // 0x00001354: 0xC7840010
    cpu.count();
    lfsu(cpu, memory, 28, 4, 16);
}

fn block_00001358(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001358;
    // 0x00001358: 0xC784FFF0
    cpu.count();
    lfsu(cpu, memory, 28, 4, -16);
}

fn block_0000135c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000135C;
    // 0x0000135C: 0xCB840010
    cpu.count();
    lfd(cpu, memory, 28, 4, 16);
}

fn block_00001360(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001360;
    // 0x00001360: 0xCB84FFF0
    cpu.count();
    lfd(cpu, memory, 28, 4, -16);
}

fn block_00001364(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001364;
    // 0x00001364: 0xD3840010
    cpu.count();
    stfs(cpu, memory, 28, 4, 16);
}

fn block_00001368(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001368;
    // 0x00001368: 0xD384FFF0
    cpu.count();
    stfs(cpu, memory, 28, 4, -16);
}

fn block_0000136c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000136C;
    // 0x0000136C: 0xD7840010
    cpu.count();
    stfsu(cpu, memory, 28, 4, 16);
}

fn block_00001370(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001370;
    // 0x00001370: 0xD784FFF0
    cpu.count();
    stfsu(cpu, memory, 28, 4, -16);
}

fn block_00001374(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001374;
    // 0x00001374: 0xDB840010
    cpu.count();
    stfd(cpu, memory, 28, 4, 16);
}

fn block_00001378(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001378;
    // 0x00001378: 0xDB84FFF0
    cpu.count();
    stfd(cpu, memory, 28, 4, -16);
}

fn block_0000137c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000137C;
    // 0x0000137C: 0xDF840010
    cpu.count();
    stfdu(cpu, memory, 28, 4, 16);
}

fn block_00001380(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001380;
    // 0x00001380: 0xDF84FFF0
    cpu.count();
    stfdu(cpu, memory, 28, 4, -16);
}

fn block_00001384(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001384;
    // 0x00001384: 0xE0640FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, false, 0, -8);
}

fn block_00001388(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001388;
    // 0x00001388: 0xF0640FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, false, 0, -8);
}

fn block_0000138c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000138C;
    // 0x0000138C: 0xE4640FF8
    cpu.count();
    psq_lu(cpu, memory, 3, 4, false, 0, -8);
}

fn block_00001390(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001390;
    // 0x00001390: 0xF4640FF8
    cpu.count();
    psq_stu(cpu, memory, 3, 4, false, 0, -8);
}

fn block_00001394(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001394;
    // 0x00001394: 0xE0648FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, true, 0, -8);
}

fn block_00001398(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001398;
    // 0x00001398: 0xF0648FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, true, 0, -8);
}

fn block_0000139c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000139C;
    // 0x0000139C: 0xE4648FF8
    cpu.count();
    psq_lu(cpu, memory, 3, 4, true, 0, -8);
}

fn block_000013a0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013A0;
    // 0x000013A0: 0xF4648FF8
    cpu.count();
    psq_stu(cpu, memory, 3, 4, true, 0, -8);
}

fn block_000013a4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013A4;
    // 0x000013A4: 0xE0642FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, false, 2, -8);
}

fn block_000013a8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013A8;
    // 0x000013A8: 0xF0642FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, false, 2, -8);
}

fn block_000013ac(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013AC;
    // 0x000013AC: 0xE064AFF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, true, 2, -8);
}

fn block_000013b0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013B0;
    // 0x000013B0: 0xF064AFF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, true, 2, -8);
}

fn block_000013b4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013B4;
    // 0x000013B4: 0xE0643FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, false, 3, -8);
}

fn block_000013b8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013B8;
    // 0x000013B8: 0xF0643FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, false, 3, -8);
}

fn block_000013bc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013BC;
    // 0x000013BC: 0xE064BFF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, true, 3, -8);
}

fn block_000013c0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013C0;
    // 0x000013C0: 0xF064BFF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, true, 3, -8);
}

fn block_000013c4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013C4;
    // 0x000013C4: 0xE0644FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, false, 4, -8);
}

fn block_000013c8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013C8;
    // 0x000013C8: 0xF0644FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, false, 4, -8);
}

fn block_000013cc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013CC;
    // 0x000013CC: 0xE064CFF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, true, 4, -8);
}

fn block_000013d0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013D0;
    // 0x000013D0: 0xF064CFF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, true, 4, -8);
}

fn block_000013d4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013D4;
    // 0x000013D4: 0xE0645FF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, false, 5, -8);
}

fn block_000013d8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013D8;
    // 0x000013D8: 0xF0645FF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, false, 5, -8);
}

fn block_000013dc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013DC;
    // 0x000013DC: 0xE064DFF8
    cpu.count();
    psq_l(cpu, memory, 3, 4, true, 5, -8);
}

fn block_000013e0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013E0;
    // 0x000013E0: 0xF064DFF8
    cpu.count();
    psq_st(cpu, memory, 3, 4, true, 5, -8);
}

fn block_000013e4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013E4;
    // 0x000013E4: 0x40060040
    cpu.count();
    bc(cpu, 0x00001424, 0x0, 6, false);
}

fn block_000013e8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013E8;
    // 0x000013E8: 0x4006FFC1
    cpu.count();
    bc(cpu, 0x000013A8, 0x0, 6, true);
}

fn block_000013ec(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013EC;
    // 0x000013EC: 0x4C060020
    cpu.count();
    bclr(cpu, 0x0, 6, false);
}

fn block_000013f0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013F0;
    // 0x000013F0: 0x40460040
    cpu.count();
    bc(cpu, 0x00001430, 0x2, 6, false);
}

fn block_000013f4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013F4;
    // 0x000013F4: 0x4046FFC1
    cpu.count();
    bc(cpu, 0x000013B4, 0x2, 6, true);
}

fn block_000013f8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013F8;
    // 0x000013F8: 0x4C460020
    cpu.count();
    bclr(cpu, 0x2, 6, false);
}

fn block_000013fc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000013FC;
    // 0x000013FC: 0x40860040
    cpu.count();
    bc(cpu, 0x0000143C, 0x4, 6, false);
}

fn block_00001400(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001400;
    // 0x00001400: 0x4086FFC1
    cpu.count();
    bc(cpu, 0x000013C0, 0x4, 6, true);
}

fn block_00001404(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001404;
    // 0x00001404: 0x4C860020
    cpu.count();
    bclr(cpu, 0x4, 6, false);
}

fn block_00001408(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001408;
    // 0x00001408: 0x4C860421
    cpu.count();
    bcctr(cpu, 0x4, 6, true);
}

fn block_0000140c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000140C;
    // 0x0000140C: 0x41060040
    cpu.count();
    bc(cpu, 0x0000144C, 0x8, 6, false);
}

fn block_00001410(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001410;
    // 0x00001410: 0x4106FFC1
    cpu.count();
    bc(cpu, 0x000013D0, 0x8, 6, true);
}

fn block_00001414(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001414;
    // 0x00001414: 0x4D060020
    cpu.count();
    bclr(cpu, 0x8, 6, false);
}

fn block_00001418(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001418;
    // 0x00001418: 0x41460040
    cpu.count();
    bc(cpu, 0x00001458, 0xA, 6, false);
}

fn block_0000141c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000141C;
    // 0x0000141C: 0x4146FFC1
    cpu.count();
    bc(cpu, 0x000013DC, 0xA, 6, true);
}

fn block_00001420(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001420;
    // 0x00001420: 0x4D460020
    cpu.count();
    bclr(cpu, 0xA, 6, false);
}

fn block_00001424(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001424;
    // 0x00001424: 0x41860040
    cpu.count();
    bc(cpu, 0x00001464, 0xC, 6, false);
}

fn block_00001428(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001428;
    // 0x00001428: 0x4186FFC1
    cpu.count();
    bc(cpu, 0x000013E8, 0xC, 6, true);
}

fn block_0000142c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000142C;
    // 0x0000142C: 0x4D860020
    cpu.count();
    bclr(cpu, 0xC, 6, false);
}

fn block_00001430(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001430;
    // 0x00001430: 0x4D860421
    cpu.count();
    bcctr(cpu, 0xC, 6, true);
}

fn block_00001434(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001434;
    // 0x00001434: 0x42060040
    cpu.count();
    bc(cpu, 0x00001474, 0x10, 6, false);
}

fn block_00001438(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001438;
    // 0x00001438: 0x4206FFC1
    cpu.count();
    bc(cpu, 0x000013F8, 0x10, 6, true);
}

fn block_0000143c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000143C;
    // 0x0000143C: 0x4E060020
    cpu.count();
    bclr(cpu, 0x10, 6, false);
}

fn block_00001440(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001440;
    // 0x00001440: 0x42460040
    cpu.count();
    bc(cpu, 0x00001480, 0x12, 6, false);
}

fn block_00001444(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001444;
    // 0x00001444: 0x4246FFC1
    cpu.count();
    bc(cpu, 0x00001404, 0x12, 6, true);
}

fn block_00001448(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001448;
    // 0x00001448: 0x4E460020
    cpu.count();
    bclr(cpu, 0x12, 6, false);
}

fn block_0000144c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000144C;
    // 0x0000144C: 0x42860040
    cpu.count();
    bc(cpu, 0x0000148C, 0x14, 6, false);
}

fn block_00001450(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001450;
    // 0x00001450: 0x4286FFC1
    cpu.count();
    bc(cpu, 0x00001410, 0x14, 6, true);
}

fn block_00001454(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001454;
    // 0x00001454: 0x4E860020
    cpu.count();
    bclr(cpu, 0x14, 6, false);
}

fn block_00001458(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001458;
    // 0x00001458: 0x4E860421
    cpu.count();
    bcctr(cpu, 0x14, 6, true);
}

fn block_0000145c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000145C;
    // 0x0000145C: 0x48000100
    cpu.count();
    b(cpu, 0x0000155C, false);
}

fn block_00001460(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001460;
    // 0x00001460: 0x4BFFFF01
    cpu.count();
    b(cpu, 0x00001360, true);
}

fn block_00001464(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001464;
    // 0x00001464: 0x48002002
    cpu.count();
    b(cpu, 0x00002000, false);
}

fn block_00001468(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001468;
    // 0x00001468: 0x4C00012C
    cpu.count();
    isync(cpu);
}

fn block_0000146c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000146C;
    // 0x0000146C: 0x4CA65982
    cpu.count();
    crxor(cpu, 5, 6, 11);
}

fn block_00001470(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001470;
    // 0x00001470: 0x4CA65A42
    cpu.count();
    creqv(cpu, 5, 6, 11);
}

fn block_00001474(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001474;
    // 0x00001474: 0xEC674024
    cpu.count();
    fdivs(cpu, 3, 7, 8);
}

fn block_00001478(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001478;
    // 0x00001478: 0xEC674028
    cpu.count();
    fsubs(cpu, 3, 7, 8);
}

fn block_0000147c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000147C;
    // 0x0000147C: 0xEC67402A
    cpu.count();
    fadds(cpu, 3, 7, 8);
}

fn block_00001480(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001480;
    // 0x00001480: 0xEC670272
    cpu.count();
    fmuls(cpu, 3, 7, 9);
}

fn block_00001484(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001484;
    // 0x00001484: 0xEC674278
    cpu.count();
    fmsubs(cpu, 3, 7, 8, 9);
}

fn block_00001488(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001488;
    // 0x00001488: 0xEC67427A
    cpu.count();
    fmadds(cpu, 3, 7, 8, 9);
}

fn block_0000148c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000148C;
    // 0x0000148C: 0xEC67427C
    cpu.count();
    fnmsubs(cpu, 3, 7, 8, 9);
}

fn block_00001490(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001490;
    // 0x00001490: 0xFC674024
    cpu.count();
    fdiv(cpu, 3, 7, 8);
}

fn block_00001494(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001494;
    // 0x00001494: 0xFC674028
    cpu.count();
    fsub(cpu, 3, 7, 8);
}

fn block_00001498(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001498;
    // 0x00001498: 0xFC67402A
    cpu.count();
    fadd(cpu, 3, 7, 8);
}

fn block_0000149c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000149C;
    // 0x0000149C: 0xFC670272
    cpu.count();
    fmul(cpu, 3, 7, 9);
}

fn block_000014a0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014A0;
    // 0x000014A0: 0xFC674278
    cpu.count();
    fmsub(cpu, 3, 7, 8, 9);
}

fn block_000014a4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014A4;
    // 0x000014A4: 0xFC67427A
    cpu.count();
    fmadd(cpu, 3, 7, 8, 9);
}

fn block_000014a8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014A8;
    // 0x000014A8: 0xFC67427C
    cpu.count();
    fnmsub(cpu, 3, 7, 8, 9);
}

fn block_000014ac(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014AC;
    // 0x000014AC: 0xEC604030
    cpu.count();
    fres(cpu, 3, 8);
}

fn block_000014b0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014B0;
    // 0x000014B0: 0xFC67426E
    cpu.count();
    fsel(cpu, 3, 7, 9, 8);
}

fn block_000014b4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014B4;
    // 0x000014B4: 0xFD074000
    cpu.count();
    fcmpu(cpu, 2, 7, 8);
}

fn block_000014b8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014B8;
    // 0x000014B8: 0xFC604018
    cpu.count();
    frsp(cpu, 3, 8);
}

fn block_000014bc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014BC;
    // 0x000014BC: 0xFC60401C
    cpu.count();
    fctiw(cpu, 3, 8);
}

fn block_000014c0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014C0;
    // 0x000014C0: 0xFC60401E
    cpu.count();
    fctiwz(cpu, 3, 8);
}

fn block_000014c4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014C4;
    // 0x000014C4: 0xFC604034
    cpu.count();
    frsqrte(cpu, 3, 8);
}

fn block_000014c8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014C8;
    // 0x000014C8: 0xFC604050
    cpu.count();
    fneg(cpu, 3, 8);
}

fn block_000014cc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014CC;
    // 0x000014CC: 0xFC604090
    cpu.count();
    fmr(cpu, 3, 8);
}

fn block_000014d0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014D0;
    // 0x000014D0: 0xFC604110
    cpu.count();
    fnabs(cpu, 3, 8);
}

fn block_000014d4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014D4;
    // 0x000014D4: 0xFC604210
    cpu.count();
    fabs(cpu, 3, 8);
}

fn block_000014d8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014D8;
    // 0x000014D8: 0x10674420
    cpu.count();
    ps_merge00(cpu, 3, 7, 8);
}

fn block_000014dc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014DC;
    // 0x000014DC: 0x10674460
    cpu.count();
    ps_merge01(cpu, 3, 7, 8);
}

fn block_000014e0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014E0;
    // 0x000014E0: 0x106744A0
    cpu.count();
    ps_merge10(cpu, 3, 7, 8);
}

fn block_000014e4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014E4;
    // 0x000014E4: 0x106744E0
    cpu.count();
    ps_merge11(cpu, 3, 7, 8);
}

fn block_000014e8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014E8;
    // 0x000014E8: 0x10674024
    cpu.count();
    ps_div(cpu, 3, 7, 8);
}

fn block_000014ec(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014EC;
    // 0x000014EC: 0x10674028
    cpu.count();
    ps_sub(cpu, 3, 7, 8);
}

fn block_000014f0(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014F0;
    // 0x000014F0: 0x1067402A
    cpu.count();
    ps_add(cpu, 3, 7, 8);
}

fn block_000014f4(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014F4;
    // 0x000014F4: 0x10670258
    cpu.count();
    ps_muls0(cpu, 3, 7, 9);
}

fn block_000014f8(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014F8;
    // 0x000014F8: 0x1067025A
    cpu.count();
    ps_muls1(cpu, 3, 7, 9);
}

fn block_000014fc(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x000014FC;
    // 0x000014FC: 0x10670272
    cpu.count();
    ps_mul(cpu, 3, 7, 9);
}

fn block_00001500(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001500;
    // 0x00001500: 0x10674254
    cpu.count();
    ps_sum0(cpu, 3, 7, 9, 8);
}

fn block_00001504(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001504;
    // 0x00001504: 0x10674256
    cpu.count();
    ps_sum1(cpu, 3, 7, 9, 8);
}

fn block_00001508(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001508;
    // 0x00001508: 0x1067425C
    cpu.count();
    ps_madds0(cpu, 3, 7, 9, 8);
}

fn block_0000150c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000150C;
    // 0x0000150C: 0x1067425E
    cpu.count();
    ps_madds1(cpu, 3, 7, 9, 8);
}

fn block_00001510(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001510;
    // 0x00001510: 0x1067426E
    cpu.count();
    ps_sel(cpu, 3, 7, 9, 8);
}

fn block_00001514(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001514;
    // 0x00001514: 0x10674278
    cpu.count();
    ps_msub(cpu, 3, 7, 9, 8);
}

fn block_00001518(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001518;
    // 0x00001518: 0x1067427A
    cpu.count();
    ps_madd(cpu, 3, 7, 9, 8);
}

fn block_0000151c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000151C;
    // 0x0000151C: 0x1067427C
    cpu.count();
    ps_nmsub(cpu, 3, 7, 9, 8);
}

fn block_00001520(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001520;
    // 0x00001520: 0x1067427E
    cpu.count();
    ps_nmadd(cpu, 3, 7, 9, 8);
}

fn block_00001524(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001524;
    // 0x00001524: 0x10604034
    cpu.count();
    ps_rsqrte(cpu, 3, 8);
}

fn block_00001528(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001528;
    // 0x00001528: 0x10604050
    cpu.count();
    ps_neg(cpu, 3, 8);
}

fn block_0000152c(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x0000152C;
    // 0x0000152C: 0x10604090
    cpu.count();
    ps_mr(cpu, 3, 8);
}

fn block_00001530(cpu: &mut Cpu, memory: &mut FlatMemory) {
    cpu.pc = 0x00001530;
    // 0x00001530: 0x11074040
    cpu.count();
    ps_cmpo0(cpu, 2, 7, 8);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn dispatch_recompiled_blocks_0000(cpu: &mut Cpu, memory: &mut Memory) {
    let flat = &mut memory.flat(cpu);
    let original = cpu.runs_original(0x00001000, 0x00001534);
    loop {
        match cpu.pc {
            0x00001000 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001000, 1, &[])) => block_00001000(cpu, flat),
            0x00001004 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001004, 1, &[])) => block_00001004(cpu, flat),
            0x00001008 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001008, 1, &[])) => block_00001008(cpu, flat),
            0x0000100C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000100C, 1, &[])) => block_0000100c(cpu, flat),
            0x00001010 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001010, 1, &[])) => block_00001010(cpu, flat),
            0x00001014 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001014, 1, &[])) => block_00001014(cpu, flat),
            0x00001018 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001018, 1, &[])) => block_00001018(cpu, flat),
            0x0000101C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000101C, 1, &[])) => block_0000101c(cpu, flat),
            0x00001020 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001020, 1, &[])) => block_00001020(cpu, flat),
            0x00001024 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001024, 1, &[])) => block_00001024(cpu, flat),
            0x00001028 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001028, 1, &[])) => block_00001028(cpu, flat),
            0x0000102C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000102C, 1, &[])) => block_0000102c(cpu, flat),
            0x00001030 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001030, 1, &[])) => block_00001030(cpu, flat),
            0x00001034 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001034, 1, &[])) => block_00001034(cpu, flat),
            0x00001038 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001038, 1, &[])) => block_00001038(cpu, flat),
            0x0000103C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000103C, 1, &[])) => block_0000103c(cpu, flat),
            0x00001040 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001040, 1, &[])) => block_00001040(cpu, flat),
            0x00001044 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001044, 1, &[])) => block_00001044(cpu, flat),
            0x00001048 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001048, 1, &[])) => block_00001048(cpu, flat),
            0x0000104C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000104C, 1, &[])) => block_0000104c(cpu, flat),
            0x00001050 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001050, 1, &[])) => block_00001050(cpu, flat),
            0x00001054 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001054, 1, &[])) => block_00001054(cpu, flat),
            0x00001058 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001058, 1, &[])) => block_00001058(cpu, flat),
            0x0000105C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000105C, 1, &[])) => block_0000105c(cpu, flat),
            0x00001060 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001060, 1, &[])) => block_00001060(cpu, flat),
            0x00001064 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001064, 1, &[])) => block_00001064(cpu, flat),
            0x00001068 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001068, 1, &[])) => block_00001068(cpu, flat),
            0x0000106C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000106C, 1, &[])) => block_0000106c(cpu, flat),
            0x00001070 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001070, 1, &[])) => block_00001070(cpu, flat),
            0x00001074 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001074, 1, &[])) => block_00001074(cpu, flat),
            0x00001078 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001078, 1, &[])) => block_00001078(cpu, flat),
            0x0000107C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000107C, 1, &[])) => block_0000107c(cpu, flat),
            0x00001080 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001080, 1, &[])) => block_00001080(cpu, flat),
            0x00001084 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001084, 1, &[])) => block_00001084(cpu, flat),
            0x00001088 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001088, 1, &[])) => block_00001088(cpu, flat),
            0x0000108C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000108C, 1, &[])) => block_0000108c(cpu, flat),
            0x00001090 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001090, 1, &[])) => block_00001090(cpu, flat),
            0x00001094 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001094, 1, &[])) => block_00001094(cpu, flat),
            0x00001098 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001098, 1, &[])) => block_00001098(cpu, flat),
            0x0000109C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000109C, 1, &[])) => block_0000109c(cpu, flat),
            0x000010A0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010A0, 1, &[])) => block_000010a0(cpu, flat),
            0x000010A4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010A4, 1, &[])) => block_000010a4(cpu, flat),
            0x000010A8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010A8, 1, &[])) => block_000010a8(cpu, flat),
            0x000010AC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010AC, 1, &[])) => block_000010ac(cpu, flat),
            0x000010B0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010B0, 1, &[])) => block_000010b0(cpu, flat),
            0x000010B4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010B4, 1, &[])) => block_000010b4(cpu, flat),
            0x000010B8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010B8, 1, &[])) => block_000010b8(cpu, flat),
            0x000010BC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010BC, 1, &[])) => block_000010bc(cpu, flat),
            0x000010C0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010C0, 1, &[])) => block_000010c0(cpu, flat),
            0x000010C4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010C4, 1, &[])) => block_000010c4(cpu, flat),
            0x000010C8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010C8, 1, &[])) => block_000010c8(cpu, flat),
            0x000010CC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010CC, 1, &[])) => block_000010cc(cpu, flat),
            0x000010D0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010D0, 1, &[])) => block_000010d0(cpu, flat),
            0x000010D4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010D4, 1, &[])) => block_000010d4(cpu, flat),
            0x000010D8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010D8, 1, &[])) => block_000010d8(cpu, flat),
            0x000010DC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010DC, 1, &[])) => block_000010dc(cpu, flat),
            0x000010E0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010E0, 1, &[])) => block_000010e0(cpu, flat),
            0x000010E4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010E4, 1, &[])) => block_000010e4(cpu, flat),
            0x000010E8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010E8, 1, &[])) => block_000010e8(cpu, flat),
            0x000010EC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010EC, 1, &[])) => block_000010ec(cpu, flat),
            0x000010F0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010F0, 1, &[])) => block_000010f0(cpu, flat),
            0x000010F4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010F4, 1, &[])) => block_000010f4(cpu, flat),
            0x000010F8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010F8, 1, &[])) => block_000010f8(cpu, flat),
            0x000010FC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000010FC, 1, &[])) => block_000010fc(cpu, flat),
            0x00001100 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001100, 1, &[])) => block_00001100(cpu, flat),
            0x00001104 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001104, 1, &[])) => block_00001104(cpu, flat),
            0x00001108 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001108, 1, &[])) => block_00001108(cpu, flat),
            0x0000110C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000110C, 1, &[])) => block_0000110c(cpu, flat),
            0x00001110 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001110, 1, &[])) => block_00001110(cpu, flat),
            0x00001114 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001114, 1, &[])) => block_00001114(cpu, flat),
            0x00001118 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001118, 1, &[])) => block_00001118(cpu, flat),
            0x0000111C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000111C, 1, &[])) => block_0000111c(cpu, flat),
            0x00001120 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001120, 1, &[])) => block_00001120(cpu, flat),
            0x00001124 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001124, 1, &[])) => block_00001124(cpu, flat),
            0x00001128 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001128, 1, &[])) => block_00001128(cpu, flat),
            0x0000112C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000112C, 1, &[])) => block_0000112c(cpu, flat),
            0x00001130 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001130, 1, &[])) => block_00001130(cpu, flat),
            0x00001134 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001134, 1, &[])) => block_00001134(cpu, flat),
            0x00001138 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001138, 1, &[])) => block_00001138(cpu, flat),
            0x0000113C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000113C, 1, &[])) => block_0000113c(cpu, flat),
            0x00001140 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001140, 1, &[])) => block_00001140(cpu, flat),
            0x00001144 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001144, 1, &[])) => block_00001144(cpu, flat),
            0x00001148 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001148, 1, &[])) => block_00001148(cpu, flat),
            0x0000114C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000114C, 1, &[])) => block_0000114c(cpu, flat),
            0x00001150 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001150, 1, &[])) => block_00001150(cpu, flat),
            0x00001154 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001154, 1, &[])) => block_00001154(cpu, flat),
            0x00001158 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001158, 1, &[])) => block_00001158(cpu, flat),
            0x0000115C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000115C, 1, &[])) => block_0000115c(cpu, flat),
            0x00001160 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001160, 1, &[])) => block_00001160(cpu, flat),
            0x00001164 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001164, 1, &[])) => block_00001164(cpu, flat),
            0x00001168 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001168, 1, &[])) => block_00001168(cpu, flat),
            0x0000116C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000116C, 1, &[])) => block_0000116c(cpu, flat),
            0x00001170 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001170, 1, &[])) => block_00001170(cpu, flat),
            0x00001174 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001174, 1, &[])) => block_00001174(cpu, flat),
            0x00001178 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001178, 1, &[])) => block_00001178(cpu, flat),
            0x0000117C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000117C, 1, &[])) => block_0000117c(cpu, flat),
            0x00001180 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001180, 1, &[])) => block_00001180(cpu, flat),
            0x00001184 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001184, 1, &[])) => block_00001184(cpu, flat),
            0x00001188 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001188, 1, &[])) => block_00001188(cpu, flat),
            0x0000118C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000118C, 1, &[])) => block_0000118c(cpu, flat),
            0x00001190 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001190, 1, &[])) => block_00001190(cpu, flat),
            0x00001194 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001194, 1, &[])) => block_00001194(cpu, flat),
            0x00001198 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001198, 1, &[])) => block_00001198(cpu, flat),
            0x0000119C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000119C, 1, &[])) => block_0000119c(cpu, flat),
            0x000011A0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011A0, 1, &[])) => block_000011a0(cpu, flat),
            0x000011A4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011A4, 1, &[])) => block_000011a4(cpu, flat),
            0x000011A8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011A8, 1, &[])) => block_000011a8(cpu, flat),
            0x000011AC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011AC, 1, &[])) => block_000011ac(cpu, flat),
            0x000011B0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011B0, 1, &[])) => block_000011b0(cpu, flat),
            0x000011B4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011B4, 1, &[])) => block_000011b4(cpu, flat),
            0x000011B8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011B8, 1, &[])) => block_000011b8(cpu, flat),
            0x000011BC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011BC, 1, &[])) => block_000011bc(cpu, flat),
            0x000011C0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011C0, 1, &[])) => block_000011c0(cpu, flat),
            0x000011C4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011C4, 1, &[])) => block_000011c4(cpu, flat),
            0x000011C8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011C8, 1, &[])) => block_000011c8(cpu, flat),
            0x000011CC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011CC, 1, &[])) => block_000011cc(cpu, flat),
            0x000011D0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011D0, 1, &[])) => block_000011d0(cpu, flat),
            0x000011D4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011D4, 1, &[])) => block_000011d4(cpu, flat),
            0x000011D8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011D8, 1, &[])) => block_000011d8(cpu, flat),
            0x000011DC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011DC, 1, &[])) => block_000011dc(cpu, flat),
            0x000011E0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011E0, 1, &[])) => block_000011e0(cpu, flat),
            0x000011E4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011E4, 1, &[])) => block_000011e4(cpu, flat),
            0x000011E8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011E8, 1, &[])) => block_000011e8(cpu, flat),
            0x000011EC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011EC, 1, &[])) => block_000011ec(cpu, flat),
            0x000011F0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011F0, 1, &[])) => block_000011f0(cpu, flat),
            0x000011F4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011F4, 1, &[])) => block_000011f4(cpu, flat),
            0x000011F8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011F8, 1, &[])) => block_000011f8(cpu, flat),
            0x000011FC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000011FC, 1, &[])) => block_000011fc(cpu, flat),
            0x00001200 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001200, 1, &[])) => block_00001200(cpu, flat),
            0x00001204 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001204, 1, &[])) => block_00001204(cpu, flat),
            0x00001208 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001208, 1, &[])) => block_00001208(cpu, flat),
            0x0000120C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000120C, 1, &[])) => block_0000120c(cpu, flat),
            0x00001210 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001210, 1, &[])) => block_00001210(cpu, flat),
            0x00001214 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001214, 1, &[])) => block_00001214(cpu, flat),
            0x00001218 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001218, 1, &[])) => block_00001218(cpu, flat),
            0x0000121C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000121C, 1, &[])) => block_0000121c(cpu, flat),
            0x00001220 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001220, 1, &[])) => block_00001220(cpu, flat),
            0x00001224 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001224, 1, &[])) => block_00001224(cpu, flat),
            0x00001228 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001228, 1, &[])) => block_00001228(cpu, flat),
            0x0000122C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000122C, 1, &[])) => block_0000122c(cpu, flat),
            0x00001230 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001230, 1, &[])) => block_00001230(cpu, flat),
            0x00001234 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001234, 1, &[])) => block_00001234(cpu, flat),
            0x00001238 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001238, 1, &[])) => block_00001238(cpu, flat),
            0x0000123C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000123C, 1, &[])) => block_0000123c(cpu, flat),
            0x00001240 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001240, 1, &[])) => block_00001240(cpu, flat),
            0x00001244 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001244, 1, &[])) => block_00001244(cpu, flat),
            0x00001248 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001248, 1, &[])) => block_00001248(cpu, flat),
            0x0000124C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000124C, 1, &[])) => block_0000124c(cpu, flat),
            0x00001250 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001250, 1, &[])) => block_00001250(cpu, flat),
            0x00001254 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001254, 1, &[])) => block_00001254(cpu, flat),
            0x00001258 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001258, 1, &[])) => block_00001258(cpu, flat),
            0x0000125C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000125C, 1, &[])) => block_0000125c(cpu, flat),
            0x00001260 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001260, 1, &[])) => block_00001260(cpu, flat),
            0x00001264 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001264, 1, &[])) => block_00001264(cpu, flat),
            0x00001268 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001268, 1, &[])) => block_00001268(cpu, flat),
            0x0000126C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000126C, 1, &[])) => block_0000126c(cpu, flat),
            0x00001270 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001270, 1, &[])) => block_00001270(cpu, flat),
            0x00001274 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001274, 1, &[])) => block_00001274(cpu, flat),
            0x00001278 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001278, 1, &[])) => block_00001278(cpu, flat),
            0x0000127C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000127C, 1, &[])) => block_0000127c(cpu, flat),
            0x00001280 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001280, 1, &[])) => block_00001280(cpu, flat),
            0x00001284 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001284, 1, &[])) => block_00001284(cpu, flat),
            0x00001288 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001288, 1, &[])) => block_00001288(cpu, flat),
            0x0000128C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000128C, 1, &[])) => block_0000128c(cpu, flat),
            0x00001290 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001290, 1, &[])) => block_00001290(cpu, flat),
            0x00001294 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001294, 1, &[])) => block_00001294(cpu, flat),
            0x00001298 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001298, 1, &[])) => block_00001298(cpu, flat),
            0x0000129C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000129C, 1, &[])) => block_0000129c(cpu, flat),
            0x000012A0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012A0, 1, &[])) => block_000012a0(cpu, flat),
            0x000012A4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012A4, 1, &[])) => block_000012a4(cpu, flat),
            0x000012A8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012A8, 1, &[])) => block_000012a8(cpu, flat),
            0x000012AC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012AC, 1, &[])) => block_000012ac(cpu, flat),
            0x000012B0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012B0, 1, &[])) => block_000012b0(cpu, flat),
            0x000012B4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012B4, 1, &[])) => block_000012b4(cpu, flat),
            0x000012B8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012B8, 1, &[])) => block_000012b8(cpu, flat),
            0x000012BC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012BC, 1, &[])) => block_000012bc(cpu, flat),
            0x000012C0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012C0, 1, &[])) => block_000012c0(cpu, flat),
            0x000012C4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012C4, 1, &[])) => block_000012c4(cpu, flat),
            0x000012C8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012C8, 1, &[])) => block_000012c8(cpu, flat),
            0x000012CC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012CC, 1, &[])) => block_000012cc(cpu, flat),
            0x000012D0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012D0, 1, &[])) => block_000012d0(cpu, flat),
            0x000012D4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012D4, 1, &[])) => block_000012d4(cpu, flat),
            0x000012D8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012D8, 1, &[])) => block_000012d8(cpu, flat),
            0x000012DC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012DC, 1, &[])) => block_000012dc(cpu, flat),
            0x000012E0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012E0, 1, &[])) => block_000012e0(cpu, flat),
            0x000012E4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012E4, 1, &[])) => block_000012e4(cpu, flat),
            0x000012E8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012E8, 1, &[])) => block_000012e8(cpu, flat),
            0x000012EC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012EC, 1, &[])) => block_000012ec(cpu, flat),
            0x000012F0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012F0, 1, &[])) => block_000012f0(cpu, flat),
            0x000012F4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012F4, 1, &[])) => block_000012f4(cpu, flat),
            0x000012F8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012F8, 1, &[])) => block_000012f8(cpu, flat),
            0x000012FC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000012FC, 1, &[])) => block_000012fc(cpu, flat),
            0x00001300 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001300, 1, &[])) => block_00001300(cpu, flat),
            0x00001304 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001304, 1, &[])) => block_00001304(cpu, flat),
            0x00001308 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001308, 1, &[])) => block_00001308(cpu, flat),
            0x0000130C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000130C, 1, &[])) => block_0000130c(cpu, flat),
            0x00001310 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001310, 1, &[])) => block_00001310(cpu, flat),
            0x00001314 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001314, 1, &[])) => block_00001314(cpu, flat),
            0x00001318 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001318, 1, &[])) => block_00001318(cpu, flat),
            0x0000131C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000131C, 1, &[])) => block_0000131c(cpu, flat),
            0x00001320 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001320, 1, &[])) => block_00001320(cpu, flat),
            0x00001324 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001324, 1, &[])) => block_00001324(cpu, flat),
            0x00001328 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001328, 1, &[])) => block_00001328(cpu, flat),
            0x0000132C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000132C, 1, &[])) => block_0000132c(cpu, flat),
            0x00001330 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001330, 1, &[])) => block_00001330(cpu, flat),
            0x00001334 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001334, 1, &[])) => block_00001334(cpu, flat),
            0x00001338 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001338, 1, &[])) => block_00001338(cpu, flat),
            0x0000133C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000133C, 1, &[])) => block_0000133c(cpu, flat),
            0x00001340 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001340, 1, &[])) => block_00001340(cpu, flat),
            0x00001344 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001344, 1, &[])) => block_00001344(cpu, flat),
            0x00001348 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001348, 1, &[])) => block_00001348(cpu, flat),
            0x0000134C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000134C, 1, &[])) => block_0000134c(cpu, flat),
            0x00001350 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001350, 1, &[])) => block_00001350(cpu, flat),
            0x00001354 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001354, 1, &[])) => block_00001354(cpu, flat),
            0x00001358 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001358, 1, &[])) => block_00001358(cpu, flat),
            0x0000135C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000135C, 1, &[])) => block_0000135c(cpu, flat),
            0x00001360 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001360, 1, &[])) => block_00001360(cpu, flat),
            0x00001364 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001364, 1, &[])) => block_00001364(cpu, flat),
            0x00001368 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001368, 1, &[])) => block_00001368(cpu, flat),
            0x0000136C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000136C, 1, &[])) => block_0000136c(cpu, flat),
            0x00001370 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001370, 1, &[])) => block_00001370(cpu, flat),
            0x00001374 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001374, 1, &[])) => block_00001374(cpu, flat),
            0x00001378 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001378, 1, &[])) => block_00001378(cpu, flat),
            0x0000137C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000137C, 1, &[])) => block_0000137c(cpu, flat),
            0x00001380 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001380, 1, &[])) => block_00001380(cpu, flat),
            0x00001384 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001384, 1, &[])) => block_00001384(cpu, flat),
            0x00001388 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001388, 1, &[])) => block_00001388(cpu, flat),
            0x0000138C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000138C, 1, &[])) => block_0000138c(cpu, flat),
            0x00001390 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001390, 1, &[])) => block_00001390(cpu, flat),
            0x00001394 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001394, 1, &[])) => block_00001394(cpu, flat),
            0x00001398 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001398, 1, &[])) => block_00001398(cpu, flat),
            0x0000139C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000139C, 1, &[])) => block_0000139c(cpu, flat),
            0x000013A0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013A0, 1, &[])) => block_000013a0(cpu, flat),
            0x000013A4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013A4, 1, &[])) => block_000013a4(cpu, flat),
            0x000013A8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013A8, 1, &[])) => block_000013a8(cpu, flat),
            0x000013AC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013AC, 1, &[])) => block_000013ac(cpu, flat),
            0x000013B0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013B0, 1, &[])) => block_000013b0(cpu, flat),
            0x000013B4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013B4, 1, &[])) => block_000013b4(cpu, flat),
            0x000013B8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013B8, 1, &[])) => block_000013b8(cpu, flat),
            0x000013BC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013BC, 1, &[])) => block_000013bc(cpu, flat),
            0x000013C0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013C0, 1, &[])) => block_000013c0(cpu, flat),
            0x000013C4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013C4, 1, &[])) => block_000013c4(cpu, flat),
            0x000013C8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013C8, 1, &[])) => block_000013c8(cpu, flat),
            0x000013CC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013CC, 1, &[])) => block_000013cc(cpu, flat),
            0x000013D0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013D0, 1, &[])) => block_000013d0(cpu, flat),
            0x000013D4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013D4, 1, &[])) => block_000013d4(cpu, flat),
            0x000013D8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013D8, 1, &[])) => block_000013d8(cpu, flat),
            0x000013DC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013DC, 1, &[])) => block_000013dc(cpu, flat),
            0x000013E0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013E0, 1, &[])) => block_000013e0(cpu, flat),
            0x000013E4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013E4, 1, &[])) => block_000013e4(cpu, flat),
            0x000013E8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013E8, 1, &[])) => block_000013e8(cpu, flat),
            0x000013EC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013EC, 1, &[])) => block_000013ec(cpu, flat),
            0x000013F0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013F0, 1, &[])) => block_000013f0(cpu, flat),
            0x000013F4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013F4, 1, &[])) => block_000013f4(cpu, flat),
            0x000013F8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013F8, 1, &[])) => block_000013f8(cpu, flat),
            0x000013FC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000013FC, 1, &[])) => block_000013fc(cpu, flat),
            0x00001400 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001400, 1, &[])) => block_00001400(cpu, flat),
            0x00001404 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001404, 1, &[])) => block_00001404(cpu, flat),
            0x00001408 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001408, 1, &[])) => block_00001408(cpu, flat),
            0x0000140C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000140C, 1, &[])) => block_0000140c(cpu, flat),
            0x00001410 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001410, 1, &[])) => block_00001410(cpu, flat),
            0x00001414 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001414, 1, &[])) => block_00001414(cpu, flat),
            0x00001418 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001418, 1, &[])) => block_00001418(cpu, flat),
            0x0000141C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000141C, 1, &[])) => block_0000141c(cpu, flat),
            0x00001420 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001420, 1, &[])) => block_00001420(cpu, flat),
            0x00001424 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001424, 1, &[])) => block_00001424(cpu, flat),
            0x00001428 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001428, 1, &[])) => block_00001428(cpu, flat),
            0x0000142C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000142C, 1, &[])) => block_0000142c(cpu, flat),
            0x00001430 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001430, 1, &[])) => block_00001430(cpu, flat),
            0x00001434 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001434, 1, &[])) => block_00001434(cpu, flat),
            0x00001438 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001438, 1, &[])) => block_00001438(cpu, flat),
            0x0000143C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000143C, 1, &[])) => block_0000143c(cpu, flat),
            0x00001440 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001440, 1, &[])) => block_00001440(cpu, flat),
            0x00001444 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001444, 1, &[])) => block_00001444(cpu, flat),
            0x00001448 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001448, 1, &[])) => block_00001448(cpu, flat),
            0x0000144C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000144C, 1, &[])) => block_0000144c(cpu, flat),
            0x00001450 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001450, 1, &[])) => block_00001450(cpu, flat),
            0x00001454 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001454, 1, &[])) => block_00001454(cpu, flat),
            0x00001458 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001458, 1, &[])) => block_00001458(cpu, flat),
            0x0000145C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000145C, 1, &[])) => block_0000145c(cpu, flat),
            0x00001460 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001460, 1, &[])) => block_00001460(cpu, flat),
            0x00001464 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001464, 1, &[])) => block_00001464(cpu, flat),
            0x00001468 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001468, 1, &[])) => block_00001468(cpu, flat),
            0x0000146C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000146C, 1, &[])) => block_0000146c(cpu, flat),
            0x00001470 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001470, 1, &[])) => block_00001470(cpu, flat),
            0x00001474 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001474, 1, &[])) => block_00001474(cpu, flat),
            0x00001478 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001478, 1, &[])) => block_00001478(cpu, flat),
            0x0000147C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000147C, 1, &[])) => block_0000147c(cpu, flat),
            0x00001480 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001480, 1, &[])) => block_00001480(cpu, flat),
            0x00001484 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001484, 1, &[])) => block_00001484(cpu, flat),
            0x00001488 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001488, 1, &[])) => block_00001488(cpu, flat),
            0x0000148C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000148C, 1, &[])) => block_0000148c(cpu, flat),
            0x00001490 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001490, 1, &[])) => block_00001490(cpu, flat),
            0x00001494 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001494, 1, &[])) => block_00001494(cpu, flat),
            0x00001498 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001498, 1, &[])) => block_00001498(cpu, flat),
            0x0000149C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000149C, 1, &[])) => block_0000149c(cpu, flat),
            0x000014A0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014A0, 1, &[])) => block_000014a0(cpu, flat),
            0x000014A4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014A4, 1, &[])) => block_000014a4(cpu, flat),
            0x000014A8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014A8, 1, &[])) => block_000014a8(cpu, flat),
            0x000014AC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014AC, 1, &[])) => block_000014ac(cpu, flat),
            0x000014B0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014B0, 1, &[])) => block_000014b0(cpu, flat),
            0x000014B4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014B4, 1, &[])) => block_000014b4(cpu, flat),
            0x000014B8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014B8, 1, &[])) => block_000014b8(cpu, flat),
            0x000014BC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014BC, 1, &[])) => block_000014bc(cpu, flat),
            0x000014C0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014C0, 1, &[])) => block_000014c0(cpu, flat),
            0x000014C4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014C4, 1, &[])) => block_000014c4(cpu, flat),
            0x000014C8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014C8, 1, &[])) => block_000014c8(cpu, flat),
            0x000014CC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014CC, 1, &[])) => block_000014cc(cpu, flat),
            0x000014D0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014D0, 1, &[])) => block_000014d0(cpu, flat),
            0x000014D4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014D4, 1, &[])) => block_000014d4(cpu, flat),
            0x000014D8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014D8, 1, &[])) => block_000014d8(cpu, flat),
            0x000014DC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014DC, 1, &[])) => block_000014dc(cpu, flat),
            0x000014E0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014E0, 1, &[])) => block_000014e0(cpu, flat),
            0x000014E4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014E4, 1, &[])) => block_000014e4(cpu, flat),
            0x000014E8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014E8, 1, &[])) => block_000014e8(cpu, flat),
            0x000014EC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014EC, 1, &[])) => block_000014ec(cpu, flat),
            0x000014F0 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014F0, 1, &[])) => block_000014f0(cpu, flat),
            0x000014F4 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014F4, 1, &[])) => block_000014f4(cpu, flat),
            0x000014F8 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014F8, 1, &[])) => block_000014f8(cpu, flat),
            0x000014FC if cpu.has_time(1) && (original || cpu.may_run(flat, 0x000014FC, 1, &[])) => block_000014fc(cpu, flat),
            0x00001500 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001500, 1, &[])) => block_00001500(cpu, flat),
            0x00001504 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001504, 1, &[])) => block_00001504(cpu, flat),
            0x00001508 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001508, 1, &[])) => block_00001508(cpu, flat),
            0x0000150C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000150C, 1, &[])) => block_0000150c(cpu, flat),
            0x00001510 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001510, 1, &[])) => block_00001510(cpu, flat),
            0x00001514 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001514, 1, &[])) => block_00001514(cpu, flat),
            0x00001518 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001518, 1, &[])) => block_00001518(cpu, flat),
            0x0000151C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000151C, 1, &[])) => block_0000151c(cpu, flat),
            0x00001520 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001520, 1, &[])) => block_00001520(cpu, flat),
            0x00001524 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001524, 1, &[])) => block_00001524(cpu, flat),
            0x00001528 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001528, 1, &[])) => block_00001528(cpu, flat),
            0x0000152C if cpu.has_time(1) && (original || cpu.may_run(flat, 0x0000152C, 1, &[])) => block_0000152c(cpu, flat),
            0x00001530 if cpu.has_time(1) && (original || cpu.may_run(flat, 0x00001530, 1, &[])) => block_00001530(cpu, flat),
            _ => return,
        }
    }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn register_recompiled_blocks_0000(executor: &mut Executor) {
    for (address, count) in [
        (0x00001000, 1),
        (0x00001004, 1),
        (0x00001008, 1),
        (0x0000100C, 1),
        (0x00001010, 1),
        (0x00001014, 1),
        (0x00001018, 1),
        (0x0000101C, 1),
        (0x00001020, 1),
        (0x00001024, 1),
        (0x00001028, 1),
        (0x0000102C, 1),
        (0x00001030, 1),
        (0x00001034, 1),
        (0x00001038, 1),
        (0x0000103C, 1),
        (0x00001040, 1),
        (0x00001044, 1),
        (0x00001048, 1),
        (0x0000104C, 1),
        (0x00001050, 1),
        (0x00001054, 1),
        (0x00001058, 1),
        (0x0000105C, 1),
        (0x00001060, 1),
        (0x00001064, 1),
        (0x00001068, 1),
        (0x0000106C, 1),
        (0x00001070, 1),
        (0x00001074, 1),
        (0x00001078, 1),
        (0x0000107C, 1),
        (0x00001080, 1),
        (0x00001084, 1),
        (0x00001088, 1),
        (0x0000108C, 1),
        (0x00001090, 1),
        (0x00001094, 1),
        (0x00001098, 1),
        (0x0000109C, 1),
        (0x000010A0, 1),
        (0x000010A4, 1),
        (0x000010A8, 1),
        (0x000010AC, 1),
        (0x000010B0, 1),
        (0x000010B4, 1),
        (0x000010B8, 1),
        (0x000010BC, 1),
        (0x000010C0, 1),
        (0x000010C4, 1),
        (0x000010C8, 1),
        (0x000010CC, 1),
        (0x000010D0, 1),
        (0x000010D4, 1),
        (0x000010D8, 1),
        (0x000010DC, 1),
        (0x000010E0, 1),
        (0x000010E4, 1),
        (0x000010E8, 1),
        (0x000010EC, 1),
        (0x000010F0, 1),
        (0x000010F4, 1),
        (0x000010F8, 1),
        (0x000010FC, 1),
        (0x00001100, 1),
        (0x00001104, 1),
        (0x00001108, 1),
        (0x0000110C, 1),
        (0x00001110, 1),
        (0x00001114, 1),
        (0x00001118, 1),
        (0x0000111C, 1),
        (0x00001120, 1),
        (0x00001124, 1),
        (0x00001128, 1),
        (0x0000112C, 1),
        (0x00001130, 1),
        (0x00001134, 1),
        (0x00001138, 1),
        (0x0000113C, 1),
        (0x00001140, 1),
        (0x00001144, 1),
        (0x00001148, 1),
        (0x0000114C, 1),
        (0x00001150, 1),
        (0x00001154, 1),
        (0x00001158, 1),
        (0x0000115C, 1),
        (0x00001160, 1),
        (0x00001164, 1),
        (0x00001168, 1),
        (0x0000116C, 1),
        (0x00001170, 1),
        (0x00001174, 1),
        (0x00001178, 1),
        (0x0000117C, 1),
        (0x00001180, 1),
        (0x00001184, 1),
        (0x00001188, 1),
        (0x0000118C, 1),
        (0x00001190, 1),
        (0x00001194, 1),
        (0x00001198, 1),
        (0x0000119C, 1),
        (0x000011A0, 1),
        (0x000011A4, 1),
        (0x000011A8, 1),
        (0x000011AC, 1),
        (0x000011B0, 1),
        (0x000011B4, 1),
        (0x000011B8, 1),
        (0x000011BC, 1),
        (0x000011C0, 1),
        (0x000011C4, 1),
        (0x000011C8, 1),
        (0x000011CC, 1),
        (0x000011D0, 1),
        (0x000011D4, 1),
        (0x000011D8, 1),
        (0x000011DC, 1),
        (0x000011E0, 1),
        (0x000011E4, 1),
        (0x000011E8, 1),
        (0x000011EC, 1),
        (0x000011F0, 1),
        (0x000011F4, 1),
        (0x000011F8, 1),
        (0x000011FC, 1),
        (0x00001200, 1),
        (0x00001204, 1),
        (0x00001208, 1),
        (0x0000120C, 1),
        (0x00001210, 1),
        (0x00001214, 1),
        (0x00001218, 1),
        (0x0000121C, 1),
        (0x00001220, 1),
        (0x00001224, 1),
        (0x00001228, 1),
        (0x0000122C, 1),
        (0x00001230, 1),
        (0x00001234, 1),
        (0x00001238, 1),
        (0x0000123C, 1),
        (0x00001240, 1),
        (0x00001244, 1),
        (0x00001248, 1),
        (0x0000124C, 1),
        (0x00001250, 1),
        (0x00001254, 1),
        (0x00001258, 1),
        (0x0000125C, 1),
        (0x00001260, 1),
        (0x00001264, 1),
        (0x00001268, 1),
        (0x0000126C, 1),
        (0x00001270, 1),
        (0x00001274, 1),
        (0x00001278, 1),
        (0x0000127C, 1),
        (0x00001280, 1),
        (0x00001284, 1),
        (0x00001288, 1),
        (0x0000128C, 1),
        (0x00001290, 1),
        (0x00001294, 1),
        (0x00001298, 1),
        (0x0000129C, 1),
        (0x000012A0, 1),
        (0x000012A4, 1),
        (0x000012A8, 1),
        (0x000012AC, 1),
        (0x000012B0, 1),
        (0x000012B4, 1),
        (0x000012B8, 1),
        (0x000012BC, 1),
        (0x000012C0, 1),
        (0x000012C4, 1),
        (0x000012C8, 1),
        (0x000012CC, 1),
        (0x000012D0, 1),
        (0x000012D4, 1),
        (0x000012D8, 1),
        (0x000012DC, 1),
        (0x000012E0, 1),
        (0x000012E4, 1),
        (0x000012E8, 1),
        (0x000012EC, 1),
        (0x000012F0, 1),
        (0x000012F4, 1),
        (0x000012F8, 1),
        (0x000012FC, 1),
        (0x00001300, 1),
        (0x00001304, 1),
        (0x00001308, 1),
        (0x0000130C, 1),
        (0x00001310, 1),
        (0x00001314, 1),
        (0x00001318, 1),
        (0x0000131C, 1),
        (0x00001320, 1),
        (0x00001324, 1),
        (0x00001328, 1),
        (0x0000132C, 1),
        (0x00001330, 1),
        (0x00001334, 1),
        (0x00001338, 1),
        (0x0000133C, 1),
        (0x00001340, 1),
        (0x00001344, 1),
        (0x00001348, 1),
        (0x0000134C, 1),
        (0x00001350, 1),
        (0x00001354, 1),
        (0x00001358, 1),
        (0x0000135C, 1),
        (0x00001360, 1),
        (0x00001364, 1),
        (0x00001368, 1),
        (0x0000136C, 1),
        (0x00001370, 1),
        (0x00001374, 1),
        (0x00001378, 1),
        (0x0000137C, 1),
        (0x00001380, 1),
        (0x00001384, 1),
        (0x00001388, 1),
        (0x0000138C, 1),
        (0x00001390, 1),
        (0x00001394, 1),
        (0x00001398, 1),
        (0x0000139C, 1),
        (0x000013A0, 1),
        (0x000013A4, 1),
        (0x000013A8, 1),
        (0x000013AC, 1),
        (0x000013B0, 1),
        (0x000013B4, 1),
        (0x000013B8, 1),
        (0x000013BC, 1),
        (0x000013C0, 1),
        (0x000013C4, 1),
        (0x000013C8, 1),
        (0x000013CC, 1),
        (0x000013D0, 1),
        (0x000013D4, 1),
        (0x000013D8, 1),
        (0x000013DC, 1),
        (0x000013E0, 1),
        (0x000013E4, 1),
        (0x000013E8, 1),
        (0x000013EC, 1),
        (0x000013F0, 1),
        (0x000013F4, 1),
        (0x000013F8, 1),
        (0x000013FC, 1),
        (0x00001400, 1),
        (0x00001404, 1),
        (0x00001408, 1),
        (0x0000140C, 1),
        (0x00001410, 1),
        (0x00001414, 1),
        (0x00001418, 1),
        (0x0000141C, 1),
        (0x00001420, 1),
        (0x00001424, 1),
        (0x00001428, 1),
        (0x0000142C, 1),
        (0x00001430, 1),
        (0x00001434, 1),
        (0x00001438, 1),
        (0x0000143C, 1),
        (0x00001440, 1),
        (0x00001444, 1),
        (0x00001448, 1),
        (0x0000144C, 1),
        (0x00001450, 1),
        (0x00001454, 1),
        (0x00001458, 1),
        (0x0000145C, 1),
        (0x00001460, 1),
        (0x00001464, 1),
        (0x00001468, 1),
        (0x0000146C, 1),
        (0x00001470, 1),
        (0x00001474, 1),
        (0x00001478, 1),
        (0x0000147C, 1),
        (0x00001480, 1),
        (0x00001484, 1),
        (0x00001488, 1),
        (0x0000148C, 1),
        (0x00001490, 1),
        (0x00001494, 1),
        (0x00001498, 1),
        (0x0000149C, 1),
        (0x000014A0, 1),
        (0x000014A4, 1),
        (0x000014A8, 1),
        (0x000014AC, 1),
        (0x000014B0, 1),
        (0x000014B4, 1),
        (0x000014B8, 1),
        (0x000014BC, 1),
        (0x000014C0, 1),
        (0x000014C4, 1),
        (0x000014C8, 1),
        (0x000014CC, 1),
        (0x000014D0, 1),
        (0x000014D4, 1),
        (0x000014D8, 1),
        (0x000014DC, 1),
        (0x000014E0, 1),
        (0x000014E4, 1),
        (0x000014E8, 1),
        (0x000014EC, 1),
        (0x000014F0, 1),
        (0x000014F4, 1),
        (0x000014F8, 1),
        (0x000014FC, 1),
        (0x00001500, 1),
        (0x00001504, 1),
        (0x00001508, 1),
        (0x0000150C, 1),
        (0x00001510, 1),
        (0x00001514, 1),
        (0x00001518, 1),
        (0x0000151C, 1),
        (0x00001520, 1),
        (0x00001524, 1),
        (0x00001528, 1),
        (0x0000152C, 1),
        (0x00001530, 1),
    ] {
        executor.register(address, count, dispatch_recompiled_blocks_0000);
    }
}
