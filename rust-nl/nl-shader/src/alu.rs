//! ALU clauses: instruction groups, their operands and what they write.

use std::fmt::Write;

use crate::alu_ops::*;
use crate::emitter::{CHANNELS, Emitter, ShaderError, Stage, add_unique};
use crate::stage::NlUniformBlockRef;
use crate::texture::{HELPER_CUBE_LANES, HELPER_FLUSH_INFINITY, HELPER_LEGACY_MULTIPLY};

const CF_ALU: u32 = 0x08;
const CF_ALU_PUSH_BEFORE: u32 = 0x09;
const CF_ALU_POP_AFTER: u32 = 0x0A;
const CF_ALU_POP2_AFTER: u32 = 0x0B;
const CF_ALU_BREAK: u32 = 0x0E;
const CF_ALU_ELSE_AFTER: u32 = 0x0F;

const SELECT_KCACHE0: u32 = 128;
const SELECT_KCACHE1: u32 = 160;
const SELECT_KCACHE_END: u32 = 192;
const SELECT_ZERO: u32 = 248;
const SELECT_ONE: u32 = 249;
const SELECT_ONE_INT: u32 = 250;
const SELECT_MINUS_ONE_INT: u32 = 251;
const SELECT_HALF: u32 = 252;
const SELECT_LITERAL: u32 = 253;
const SELECT_PREVIOUS_VECTOR: u32 = 254;
const SELECT_PREVIOUS_SCALAR: u32 = 255;
const SELECT_CONSTANT_FILE: u32 = 256;

const GPR_COUNT: usize = 128;
const GROUP_UNITS: usize = 5;
const VECTOR_LANES: usize = 4;

#[derive(Clone, Copy)]
struct AluInstruction {
    w0: u32,
    w1: u32,
    offset: usize,
}

struct SourceFields {
    selector: u32,
    channel: usize,
    negate: bool,
    absolute: bool,
    relative: bool,
}

impl AluInstruction {
    fn is_op3(self) -> bool {
        (self.w1 >> 15) & 7 != 0
    }

    fn opcode(self) -> u32 {
        if self.is_op3() {
            (self.w1 >> 13) & 0x1F
        } else {
            (self.w1 >> 7) & 0x7FF
        }
    }

    fn is_op2(self, opcode: u32) -> bool {
        !self.is_op3() && self.opcode() == opcode
    }

    fn source_count(self) -> usize {
        if self.is_op3() {
            3
        } else if is_unary(self.opcode()) {
            1
        } else {
            2
        }
    }

    fn source(self, index: usize) -> SourceFields {
        let bit = |word: u32, at: u32| (word >> at) & 1 != 0;
        let (word, shift) = match index {
            0 => (self.w0, 0),
            1 => (self.w0, 13),
            _ => (self.w1, 0),
        };
        let fields = word >> shift;
        SourceFields {
            selector: fields & 0x1FF,
            relative: bit(fields, 9),
            channel: ((fields >> 10) & 3) as usize,
            negate: bit(fields, 12),
            absolute: !self.is_op3() && index < 2 && bit(self.w1, index as u32),
        }
    }

    fn writes_register(self) -> bool {
        self.is_op3() || (self.w1 >> 4) & 1 != 0
    }

    fn destination_channel(self) -> usize {
        ((self.w1 >> 29) & 3) as usize
    }

    fn index_mode(self) -> u32 {
        (self.w0 >> 26) & 7
    }
}

/// Which register channels, and previous-value slots, hold a value derived
/// from a CUBE result; a texture coordinate made of such channels is a cube
/// map lookup.
pub(crate) struct CubeTaint {
    registers: [[bool; 4]; GPR_COUNT],
    previous_vector: [bool; 4],
    previous_scalar: bool,
    /// A group reads the values from before it ran, so its writes wait here.
    pending: Vec<(TaintTarget, bool)>,
}

#[derive(Clone, Copy)]
enum TaintTarget {
    Register(usize, usize),
    PreviousVector(usize),
    PreviousScalar,
}

impl Default for CubeTaint {
    fn default() -> Self {
        Self {
            registers: [[false; 4]; GPR_COUNT],
            previous_vector: [false; 4],
            previous_scalar: false,
            pending: Vec::new(),
        }
    }
}

impl CubeTaint {
    pub(crate) fn register(&self, gpr: u32, channel: u32) -> bool {
        self.registers
            .get(gpr as usize)
            .and_then(|channels| channels.get(channel as usize))
            .is_some_and(|&tainted| tainted)
    }

    fn holds(&self, fields: &SourceFields) -> bool {
        if fields.relative {
            return false;
        }
        match fields.selector {
            SELECT_PREVIOUS_VECTOR => self.previous_vector[fields.channel],
            SELECT_PREVIOUS_SCALAR => self.previous_scalar,
            selector => self.register(selector, fields.channel as u32),
        }
    }

    /// A relative destination is not tracked.
    fn record_register(&mut self, instruction: AluInstruction, derived: bool) {
        if (instruction.w1 >> 28) & 1 != 0 {
            return;
        }
        let gpr = ((instruction.w1 >> 21) & 0x7F) as usize;
        let target = TaintTarget::Register(gpr, instruction.destination_channel());
        self.pending.push((target, derived));
    }

    fn record_previous_vector(&mut self, derived: bool) {
        for channel in 0..4 {
            self.pending
                .push((TaintTarget::PreviousVector(channel), derived));
        }
    }

    fn commit(&mut self) {
        for (target, tainted) in self.pending.drain(..) {
            match target {
                TaintTarget::Register(gpr, channel) => self.registers[gpr][channel] = tainted,
                TaintTarget::PreviousVector(channel) => self.previous_vector[channel] = tainted,
                TaintTarget::PreviousScalar => self.previous_scalar = tainted,
            }
        }
    }
}

fn register_index(index: u32, mode: u32, maximum: u32) -> Result<String, ShaderError> {
    let Some(channel) = CHANNELS.get(mode as usize) else {
        return Err(ShaderError::new(format!(
            "unsupported ALU index mode {mode}"
        )));
    };
    Ok(format!("clamp({index} + AR.{channel}, 0, {maximum})"))
}

fn destination(instruction: AluInstruction) -> Result<String, ShaderError> {
    let gpr = (instruction.w1 >> 21) & 0x7F;
    let channel = CHANNELS[instruction.destination_channel()];
    let index = if (instruction.w1 >> 28) & 1 != 0 {
        register_index(gpr, instruction.index_mode(), 127)?
    } else {
        gpr.to_string()
    };
    Ok(format!("R[{index}].{channel}"))
}

/// How many literal words follow a group.
fn literal_count(group: &[AluInstruction]) -> usize {
    group
        .iter()
        .flat_map(|instruction| {
            (0..instruction.source_count()).map(|index| instruction.source(index))
        })
        .filter(|fields| fields.selector == SELECT_LITERAL)
        .map(|fields| fields.channel + 1)
        .max()
        .unwrap_or(0)
}

impl Emitter<'_> {
    pub(crate) fn emit_alu(
        &mut self,
        out: &mut String,
        cf0: u32,
        cf1: u32,
    ) -> Result<(), ShaderError> {
        let start = (cf0 & 0x3F_FFFF) as usize * 8;
        let opcode = (cf1 >> 26) & 0xF;
        let known = matches!(
            opcode,
            CF_ALU | CF_ALU_PUSH_BEFORE | CF_ALU_POP_AFTER | CF_ALU_POP2_AFTER | CF_ALU_ELSE_AFTER
        );
        if !known && !(self.per_stage && opcode == CF_ALU_BREAK) {
            let reason = format!("unsupported ALU CF opcode {opcode:#x}");
            return Err(self.stage.fail(reason, start, cf0, cf1));
        }
        self.last_predicate = None;
        if opcode == CF_ALU_PUSH_BEFORE {
            out.push_str("  execStack[execStackIndex++] = execActive;\n");
        }
        out.push_str("  if (execActive) {\n");
        self.kcache = [((cf1 >> 2) & 0xFF) * 16, ((cf1 >> 10) & 0xFF) * 16];
        self.kcache_banks = [(cf0 >> 22) & 0xF, (cf0 >> 26) & 0xF];
        self.emit_groups(out, start, ((cf1 >> 18) & 0x7F) as usize + 1)?;
        if opcode == CF_ALU_BREAK {
            let Some(number) = self.open_loops.last() else {
                let reason = "loop break outside loop";
                return Err(self.stage.fail(reason, start, cf0, cf1));
            };
            let Some(predicate) = &self.last_predicate else {
                let reason = "ALU break without a predicate";
                return Err(self.stage.fail(reason, start, cf0, cf1));
            };
            _ = writeln!(
                out,
                "  if (!{predicate}) {{ execStackIndex = loopStack{number}; break; }}"
            );
        }
        out.push_str("  }\n");
        out.push_str(match opcode {
            CF_ALU_POP_AFTER => "  execActive = execStack[--execStackIndex];\n",
            CF_ALU_POP2_AFTER => "  execStackIndex -= 2; execActive = execStack[execStackIndex];\n",
            CF_ALU_ELSE_AFTER => "  if (execStack[execStackIndex - 1]) execActive = !execActive;\n",
            _ => "",
        });
        Ok(())
    }

    fn emit_groups(
        &mut self,
        out: &mut String,
        start: usize,
        slots: usize,
    ) -> Result<(), ShaderError> {
        let mut slot = 0;
        while slot < slots {
            let mut group = Vec::with_capacity(GROUP_UNITS);
            while group.len() < GROUP_UNITS && slot < slots {
                let offset = start + slot * 8;
                let instruction = AluInstruction {
                    w0: self.word(offset)?,
                    w1: self.word(offset + 4)?,
                    offset,
                };
                group.push(instruction);
                slot += 1;
                if instruction.w0 >> 31 != 0 {
                    break;
                }
            }
            let count = literal_count(&group);
            let literals = (0..count)
                .map(|i| self.word(start + slot * 8 + i * 4))
                .collect::<Result<Vec<_>, _>>()?;
            slot += count.div_ceil(2);
            self.emit_group(out, &group, &literals)?;
        }
        Ok(())
    }

    fn emit_group(
        &mut self,
        out: &mut String,
        group: &[AluInstruction],
        literals: &[u32],
    ) -> Result<(), ShaderError> {
        let group_id = self.group_index;
        self.group_index += 1;
        // Register writes land after every instruction of the group has read.
        let mut writes = String::new();
        let mut first = 0;
        if let Some(leader) = group.first().filter(|leader| !leader.is_op3()) {
            match leader.opcode() {
                ALU_DOT4 | ALU_DOT4_IEEE => {
                    self.emit_dot4(out, &mut writes, group, literals, group_id)?;
                    first = VECTOR_LANES;
                }
                ALU_CUBE => {
                    self.emit_cube(out, &mut writes, group, literals, group_id)?;
                    first = VECTOR_LANES;
                }
                _ => {}
            }
        }
        let mut used = [first != 0; 4];
        for (index, &instruction) in group.iter().enumerate().skip(first) {
            let suffix = format!("{group_id}_{index}");
            self.emit_instruction(out, &mut writes, instruction, literals, &suffix, &mut used)?;
        }
        out.push_str(&writes);
        self.cube_taint.commit();
        Ok(())
    }

    fn source(
        &mut self,
        instruction: AluInstruction,
        index: usize,
        literals: &[u32],
    ) -> Result<String, ShaderError> {
        let fields = instruction.source(index);
        let channel = CHANNELS[fields.channel];
        let mut value = match fields.selector {
            selector @ 0..SELECT_KCACHE0 => {
                let register = if fields.relative {
                    register_index(selector, instruction.index_mode(), 127)?
                } else {
                    selector.to_string()
                };
                format!("R[{register}].{channel}")
            }
            selector @ SELECT_KCACHE0..SELECT_KCACHE_END => {
                if fields.relative {
                    return Err(ShaderError::new("relative constant cache access"));
                }
                self.cached_constant(selector, channel)
            }
            selector @ SELECT_CONSTANT_FILE.. => {
                let constant = selector - SELECT_CONSTANT_FILE;
                let constant = if fields.relative {
                    register_index(constant, instruction.index_mode(), 255)?
                } else {
                    constant.to_string()
                };
                format!("c[{constant}].{channel}")
            }
            SELECT_ZERO => "0.0".into(),
            SELECT_ONE => "1.0".into(),
            SELECT_ONE_INT => "uintBitsToFloat(1u)".into(),
            SELECT_MINUS_ONE_INT => "uintBitsToFloat(0xFFFFFFFFu)".into(),
            SELECT_HALF => "0.5".into(),
            SELECT_LITERAL => {
                let Some(literal) = literals.get(fields.channel) else {
                    return Err(ShaderError::new("missing ALU literal"));
                };
                format!("uintBitsToFloat({literal}u)")
            }
            SELECT_PREVIOUS_VECTOR => format!("PV.{channel}"),
            SELECT_PREVIOUS_SCALAR => "PS".into(),
            selector => {
                return Err(ShaderError::new(format!(
                    "unsupported ALU source {selector:#x}"
                )));
            }
        };
        if fields.absolute {
            value = format!("abs({value})");
        }
        if fields.negate {
            value = format!("-({value})");
        }
        Ok(value)
    }

    /// A uniform block word seen through one of the two constant caches.
    fn cached_constant(&mut self, selector: u32, channel: char) -> String {
        let (cache, first) = if selector < SELECT_KCACHE1 {
            (0, SELECT_KCACHE0)
        } else {
            (1, SELECT_KCACHE1)
        };
        let block = self.kcache_banks[cache];
        let vector = self.kcache[cache] + selector - first;
        if self.per_stage {
            format!(
                "{}.{channel}",
                self.block_vector(block, &vector.to_string())
            )
        } else {
            let entry = NlUniformBlockRef { block, vector };
            let index = add_unique(&mut self.uniform_blocks, entry);
            format!("b[{index}].{channel}")
        }
    }

    fn source_from_cube(&self, instruction: AluInstruction, index: usize) -> bool {
        self.cube_taint.holds(&instruction.source(index))
    }

    fn emit_dot4(
        &mut self,
        out: &mut String,
        writes: &mut String,
        group: &[AluInstruction],
        literals: &[u32],
        group_id: u32,
    ) -> Result<(), ShaderError> {
        let Some(lanes) = group.first_chunk::<VECTOR_LANES>() else {
            return Err(ShaderError::new("DOT4 group without four lanes"));
        };
        let legacy = self.per_stage && lanes[0].opcode() == ALU_DOT4;
        let mut terms = Vec::with_capacity(VECTOR_LANES);
        let mut derived = false;
        for &lane in lanes {
            // The second operand is read first, which fixes the block order.
            let b = self.source(lane, 1, literals)?;
            let a = self.source(lane, 0, literals)?;
            terms.push(if legacy {
                self.helpers_used |= HELPER_LEGACY_MULTIPLY;
                format!("(mulLegacy({a}, {b}))")
            } else {
                format!("({a} * {b})")
            });
            derived |= self.source_from_cube(lane, 0) || self.source_from_cube(lane, 1);
        }
        // All four lanes carry the same modifiers.
        let sum = with_output_modifier(terms.join(" + "), (lanes[0].w1 >> 5) & 3);
        let result = format!("dotResult{group_id}");
        let sum = clamp_if_asked(sum, lanes[0].w1);
        _ = writeln!(out, "  float {result} = {sum};");
        for &lane in lanes {
            if (lane.w1 >> 4) & 1 != 0 {
                _ = writeln!(writes, "  {} = {result};", destination(lane)?);
                self.cube_taint.record_register(lane, derived);
            }
        }
        _ = writeln!(writes, "  PV = vec4({result});");
        self.cube_taint.record_previous_vector(derived);
        Ok(())
    }

    /// CUBE reads (z, z, x, y) and (y, x, z, z) across its four lanes, so the
    /// direction is rebuilt from lanes 0 and 1.
    fn emit_cube(
        &mut self,
        out: &mut String,
        writes: &mut String,
        group: &[AluInstruction],
        literals: &[u32],
        group_id: u32,
    ) -> Result<(), ShaderError> {
        let Some(lanes) = group.first_chunk::<VECTOR_LANES>() else {
            return Err(ShaderError::new("CUBE group without four lanes"));
        };
        let plain = |lane: &AluInstruction| {
            lane.is_op2(ALU_CUBE) && lane.w1 >> 31 == 0 && (lane.w1 >> 5) & 3 == 0
        };
        if !lanes.iter().all(plain) {
            return Err(ShaderError::new(
                "CUBE lane with another opcode or an output modifier",
            ));
        }
        let z = self.source(lanes[0], 0, literals)?;
        let y = self.source(lanes[0], 1, literals)?;
        let x = self.source(lanes[1], 1, literals)?;
        for (lane, index, expected) in [(1, 0, &z), (2, 0, &x), (3, 0, &y), (2, 1, &z), (3, 1, &z)]
        {
            if self.source(lanes[lane], index, literals)? != *expected {
                return Err(ShaderError::new("CUBE operands not laid out as one vector"));
            }
        }
        self.helpers_used |= HELPER_CUBE_LANES;
        self.cube_groups += 1;
        let result = format!("cubeResult{group_id}");
        _ = writeln!(out, "  vec4 {result} = cubeLanes(vec3({x}, {y}, {z}));");
        for (&lane, channel) in lanes.iter().zip(CHANNELS) {
            if (lane.w1 >> 4) & 1 != 0 {
                _ = writeln!(writes, "  {} = {result}.{channel};", destination(lane)?);
                self.cube_taint.record_register(lane, true);
            }
        }
        _ = writeln!(writes, "  PV = {result};");
        self.cube_taint.record_previous_vector(true);
        Ok(())
    }

    fn op2_expression(&mut self, opcode: u32, a: &str, b: &str) -> Option<String> {
        if self.per_stage
            && let Some(value) = exact_op2_value(opcode, a, b)
        {
            if opcode == ALU_MUL {
                self.helpers_used |= HELPER_LEGACY_MULTIPLY;
            }
            if opcode == ALU_RECIP_FF || opcode == ALU_RECIPSQRT_FF {
                self.helpers_used |= HELPER_FLUSH_INFINITY;
            }
            return Some(value);
        }
        op2_value(opcode, a, b)
    }

    fn op3_expression(
        &mut self,
        instruction: AluInstruction,
        first: &str,
        literals: &[u32],
    ) -> Result<String, ShaderError> {
        let second = self.source(instruction, 1, literals)?;
        let third = self.source(instruction, 2, literals)?;
        let opcode = instruction.opcode();
        if self.per_stage
            && let Some(value) = exact_op3_value(opcode, first, &second, &third)
        {
            self.helpers_used |= HELPER_LEGACY_MULTIPLY;
            return Ok(value);
        }
        op3_value(opcode, first, &second, &third).ok_or_else(|| {
            let reason = format!("unsupported ALU op3 {opcode:#x}");
            let AluInstruction { w0, w1, offset } = instruction;
            self.stage.fail(reason, offset, w0, w1)
        })
    }

    fn emit_instruction(
        &mut self,
        out: &mut String,
        writes: &mut String,
        instruction: AluInstruction,
        literals: &[u32],
        suffix: &str,
        used: &mut [bool; 4],
    ) -> Result<(), ShaderError> {
        if instruction.is_op2(ALU_NOP) {
            return Ok(());
        }
        let opcode = instruction.opcode();
        let first = self.source(instruction, 0, literals)?;
        let mut predicate = None;
        let mut address = None;
        let expression = if instruction.is_op3() {
            self.op3_expression(instruction, &first, literals)?
        } else {
            let second = if instruction.source_count() > 1 {
                self.source(instruction, 1, literals)?
            } else {
                String::new()
            };
            if let Some(condition) = kill_condition(opcode, &first, &second) {
                if self.stage != Stage::Pixel {
                    return Err(ShaderError::new("kill in vertex shader"));
                }
                _ = writeln!(out, "  if ({condition}) discard;");
                return Ok(());
            }
            let condition = predicate_condition(opcode, &first, &second);
            let mut expression = self.op2_expression(opcode, &first, &second);
            if opcode == ALU_MOVA_FLOOR || opcode == ALU_MOVA_INT {
                let value = address_value(opcode, &first, self.per_stage);
                expression = Some(if self.per_stage && opcode == ALU_MOVA_INT {
                    format!("intBitsToFloat({value})")
                } else {
                    format!("float({value})")
                });
                address = Some(value);
            }
            if let Some(condition) = condition {
                let flag = format!("pred{suffix}");
                _ = writeln!(out, "  bool {flag} = {condition};");
                expression = Some(predicate_value(opcode, &flag));
                self.last_predicate = Some(flag.clone());
                predicate = Some(flag);
            }
            let Some(expression) = expression else {
                let reason = format!("unsupported ALU op2 {opcode:#x}");
                let AluInstruction { w0, w1, offset } = instruction;
                return Err(self.stage.fail(reason, offset, w0, w1));
            };
            with_output_modifier(expression, (instruction.w1 >> 5) & 3)
        };
        let expression = clamp_if_asked(expression, instruction.w1);

        let channel = instruction.destination_channel();
        let scalar = (!instruction.is_op3() && is_transcendental(opcode)) || used[channel];
        used[channel] = true;
        let name = format!("alu{suffix}");
        _ = writeln!(out, "  float {name} = {expression};");
        if instruction.writes_register() {
            _ = writeln!(writes, "  {} = {name};", destination(instruction)?);
        }
        if let Some(address) = address {
            _ = writeln!(writes, "  AR.{} = {address};", CHANNELS[channel]);
        }
        if predicate.is_none() {
            if scalar {
                _ = writeln!(writes, "  PS = {name};");
            } else {
                _ = writeln!(writes, "  PV.{} = {name};", CHANNELS[channel]);
            }
        }
        if !instruction.is_op3() && (instruction.w1 >> 2) & 3 != 0 {
            let Some(flag) = &predicate else {
                return Err(ShaderError::new("predicate update without compare"));
            };
            if (instruction.w1 >> 3) & 1 != 0 {
                _ = writeln!(writes, "  predicateState = {flag};");
            }
            if (instruction.w1 >> 2) & 1 != 0 {
                _ = writeln!(writes, "  execActive = {flag};");
            }
        }
        if self.per_stage {
            let derived = (0..instruction.source_count())
                .any(|index| self.source_from_cube(instruction, index));
            self.record_taint(instruction, scalar, predicate.is_none(), derived);
        }
        Ok(())
    }

    fn record_taint(
        &mut self,
        instruction: AluInstruction,
        scalar: bool,
        sets_previous: bool,
        derived: bool,
    ) {
        if instruction.writes_register() {
            self.cube_taint.record_register(instruction, derived);
        }
        if sets_previous {
            let target = if scalar {
                TaintTarget::PreviousScalar
            } else {
                TaintTarget::PreviousVector(instruction.destination_channel())
            };
            self.cube_taint.pending.push((target, derived));
        }
    }
}
