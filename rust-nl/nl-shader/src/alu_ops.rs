//! The GLSL expression each ALU opcode stands for.

const ALU_ADD: u32 = 0x00;
pub(crate) const ALU_MUL: u32 = 0x01;
const ALU_MUL_IEEE: u32 = 0x02;
const ALU_MAX: u32 = 0x03;
const ALU_MIN: u32 = 0x04;
const ALU_MAX_DX10: u32 = 0x05;
const ALU_MIN_DX10: u32 = 0x06;
const ALU_SETE: u32 = 0x08;
const ALU_SETNE: u32 = 0x0B;
const ALU_SETE_DX10: u32 = 0x0C;
const ALU_SETNE_DX10: u32 = 0x0F;
const ALU_FRACT: u32 = 0x10;
const ALU_TRUNC: u32 = 0x11;
const ALU_RNDNE: u32 = 0x13;
const ALU_FLOOR: u32 = 0x14;
pub(crate) const ALU_MOVA_FLOOR: u32 = 0x16;
pub(crate) const ALU_MOVA_INT: u32 = 0x18;
pub(crate) const ALU_MOV: u32 = 0x19;
pub(crate) const ALU_NOP: u32 = 0x1A;
const ALU_PRED_SETE: u32 = 0x20;
const ALU_PRED_SETNE: u32 = 0x23;
const ALU_KILLE: u32 = 0x2C;
const ALU_KILLNE: u32 = 0x2F;
const ALU_AND_INT: u32 = 0x30;
const ALU_OR_INT: u32 = 0x31;
const ALU_XOR_INT: u32 = 0x32;
const ALU_NOT_INT: u32 = 0x33;
const ALU_ADD_INT: u32 = 0x34;
const ALU_SUB_INT: u32 = 0x35;
const ALU_MAX_INT: u32 = 0x36;
const ALU_MIN_INT: u32 = 0x37;
const ALU_MAX_UINT: u32 = 0x38;
const ALU_MIN_UINT: u32 = 0x39;
const ALU_SETE_INT: u32 = 0x3A;
const ALU_SETNE_INT: u32 = 0x3D;
const ALU_SETGT_UINT: u32 = 0x3E;
const ALU_SETGE_UINT: u32 = 0x3F;
const ALU_PRED_SETE_INT: u32 = 0x42;
const ALU_PRED_SETNE_INT: u32 = 0x45;
const ALU_KILLE_INT: u32 = 0x46;
const ALU_KILLNE_INT: u32 = 0x49;
pub(crate) const ALU_DOT4: u32 = 0x50;
pub(crate) const ALU_DOT4_IEEE: u32 = 0x51;
pub(crate) const ALU_CUBE: u32 = 0x52;
const ALU_EXP_IEEE: u32 = 0x61;
const ALU_LOG_CLAMPED: u32 = 0x62;
const ALU_LOG_IEEE: u32 = 0x63;
const ALU_RECIP_CLAMPED: u32 = 0x64;
pub(crate) const ALU_RECIP_FF: u32 = 0x65;
const ALU_RECIP_IEEE: u32 = 0x66;
const ALU_RECIPSQRT_CLAMPED: u32 = 0x67;
pub(crate) const ALU_RECIPSQRT_FF: u32 = 0x68;
const ALU_RECIPSQRT_IEEE: u32 = 0x69;
const ALU_SQRT_IEEE: u32 = 0x6A;
const ALU_FLT_TO_INT: u32 = 0x6B;
const ALU_INT_TO_FLT: u32 = 0x6C;
const ALU_UINT_TO_FLT: u32 = 0x6D;
const ALU_SIN: u32 = 0x6E;
const ALU_COS: u32 = 0x6F;
const ALU_ASHR_INT: u32 = 0x70;
const ALU_LSHR_INT: u32 = 0x71;
const ALU_LSHL_INT: u32 = 0x72;
const ALU_MULLO_INT: u32 = 0x73;
const ALU_MULLO_UINT: u32 = 0x75;
const ALU_FLT_TO_UINT: u32 = 0x79;

// Three-operand opcodes are numbered apart from the others.
const OP3_MULTIPLY_ADD_ALT: u32 = 0x07;
const OP3_MULADD: u32 = 0x10;
const OP3_MULADD_M2: u32 = 0x11;
const OP3_MULADD_M4: u32 = 0x12;
const OP3_MULADD_D2: u32 = 0x13;
const OP3_MULADD_IEEE: u32 = 0x14;
const OP3_CNDE: u32 = 0x18;
const OP3_CNDGT: u32 = 0x19;
const OP3_CNDGE: u32 = 0x1A;
const OP3_CNDE_INT: u32 = 0x1C;
const OP3_CNDGT_INT: u32 = 0x1D;
const OP3_CNDGE_INT: u32 = 0x1E;

const LARGEST_FLOAT: &str = "3.40282347E+38";
const ADDRESS_MIN: i32 = -256;
const ADDRESS_MAX: i32 = 255;

pub(crate) fn is_unary(opcode: u32) -> bool {
    matches!(
        opcode,
        ALU_FRACT..=ALU_FLOOR
            | ALU_MOVA_FLOOR
            | ALU_MOVA_INT
            | ALU_MOV
            | ALU_NOT_INT
            | ALU_EXP_IEEE..=ALU_COS
            | ALU_FLT_TO_UINT
    )
}

/// Runs in the scalar unit, so its result is the previous scalar.
pub(crate) fn is_transcendental(opcode: u32) -> bool {
    matches!(
        opcode,
        ALU_EXP_IEEE..=ALU_COS | ALU_MULLO_INT | ALU_MULLO_UINT | ALU_FLT_TO_UINT
    )
}

fn as_int(value: &str) -> String {
    format!("floatBitsToInt({value})")
}

fn as_uint(value: &str) -> String {
    format!("floatBitsToUint({value})")
}

fn from_int(value: &str) -> String {
    format!("intBitsToFloat({value})")
}

fn from_uint(value: &str) -> String {
    format!("uintBitsToFloat({value})")
}

/// 1.0 or 0.0.
fn as_flag(condition: &str) -> String {
    format!("({condition} ? 1.0 : 0.0)")
}

/// An all-ones or all-zero bit pattern.
fn as_mask(condition: &str) -> String {
    format!("uintBitsToFloat({condition} ? 0xFFFFFFFFu : 0u)")
}

/// The compare opcodes come in groups of four: equal, greater, greater or
/// equal, not equal.
fn operator(position: u32) -> &'static str {
    ["==", ">", ">=", "!="][(position & 3) as usize]
}

fn compare_int(position: u32, a: &str, b: &str) -> String {
    format!("{} {} {}", as_int(a), operator(position), as_int(b))
}

fn set_value(opcode: u32, a: &str, b: &str) -> Option<String> {
    let compared = || format!("{a} {} {b}", operator(opcode));
    Some(match opcode {
        ALU_SETE..=ALU_SETNE => as_flag(&compared()),
        ALU_SETE_DX10..=ALU_SETNE_DX10 => from_int(&format!("({} ? -1 : 0)", compared())),
        ALU_SETE_INT..=ALU_SETNE_INT => as_mask(&compare_int(opcode - ALU_SETE_INT, a, b)),
        ALU_SETGT_UINT => as_mask(&format!("{} > {}", as_uint(a), as_uint(b))),
        ALU_SETGE_UINT => as_mask(&format!("{} >= {}", as_uint(a), as_uint(b))),
        _ => return None,
    })
}

fn integer_value(opcode: u32, a: &str, b: &str) -> Option<String> {
    let binary = |op| from_uint(&format!("{} {op} {}", as_uint(a), as_uint(b)));
    let signed = |name| from_int(&format!("{name}({}, {})", as_int(a), as_int(b)));
    let unsigned = |name| from_uint(&format!("{name}({}, {})", as_uint(a), as_uint(b)));
    let shift = |value: String, op| format!("{value} {op} ({} & 31u)", as_uint(b));
    Some(match opcode {
        ALU_AND_INT => binary("&"),
        ALU_OR_INT => binary("|"),
        ALU_XOR_INT => binary("^"),
        ALU_NOT_INT => from_uint(&format!("~{}", as_uint(a))),
        ALU_ADD_INT => binary("+"),
        ALU_SUB_INT => binary("-"),
        ALU_MAX_INT => signed("max"),
        ALU_MIN_INT => signed("min"),
        ALU_MAX_UINT => unsigned("max"),
        ALU_MIN_UINT => unsigned("min"),
        ALU_ASHR_INT => from_int(&shift(as_int(a), ">>")),
        ALU_LSHR_INT => from_uint(&shift(as_uint(a), ">>")),
        ALU_LSHL_INT => from_uint(&shift(as_uint(a), "<<")),
        ALU_MULLO_INT | ALU_MULLO_UINT => binary("*"),
        _ => return None,
    })
}

fn unary_value(opcode: u32, a: &str) -> Option<String> {
    Some(match opcode {
        ALU_FRACT => format!("fract({a})"),
        ALU_TRUNC => format!("trunc({a})"),
        ALU_RNDNE => format!("roundEven({a})"),
        ALU_FLOOR => format!("floor({a})"),
        ALU_MOV => a.to_owned(),
        ALU_EXP_IEEE => format!("exp2({a})"),
        ALU_LOG_CLAMPED | ALU_LOG_IEEE => format!("log2(max(0.0, {a}))"),
        ALU_RECIP_CLAMPED | ALU_RECIP_FF | ALU_RECIP_IEEE => format!("(1.0 / {a})"),
        ALU_RECIPSQRT_IEEE => format!("inversesqrt({a})"),
        ALU_SQRT_IEEE => format!("sqrt({a})"),
        ALU_FLT_TO_INT => from_int(&format!("int({a})")),
        ALU_INT_TO_FLT => format!("float({})", as_int(a)),
        ALU_UINT_TO_FLT => format!("float({})", as_uint(a)),
        ALU_SIN => format!("sin({a} * 6.2831853)"),
        ALU_COS => format!("cos({a} * 6.2831853)"),
        ALU_FLT_TO_UINT => from_uint(&format!("uint({a})")),
        _ => return None,
    })
}

/// The value of an instruction with up to two operands.
pub(crate) fn op2_value(opcode: u32, a: &str, b: &str) -> Option<String> {
    Some(match opcode {
        ALU_ADD => format!("{a} + {b}"),
        ALU_MUL | ALU_MUL_IEEE => format!("{a} * {b}"),
        ALU_MAX | ALU_MAX_DX10 => format!("max({a}, {b})"),
        ALU_MIN | ALU_MIN_DX10 => format!("min({a}, {b})"),
        _ => {
            return set_value(opcode, a, b)
                .or_else(|| integer_value(opcode, a, b))
                .or_else(|| unary_value(opcode, a));
        }
    })
}

fn clamped_to_largest(value: &str) -> String {
    format!("clamp({value}, -{LARGEST_FLOAT}, {LARGEST_FLOAT})")
}

/// Operations the one-stage path gives the hardware's result: the clamped and
/// flushed reciprocal and logarithm forms, and the multiply that returns zero
/// when either operand is zero.
pub(crate) fn exact_op2_value(opcode: u32, a: &str, b: &str) -> Option<String> {
    Some(match opcode {
        ALU_MUL => format!("mulLegacy({a}, {b})"),
        ALU_LOG_CLAMPED => format!("max(log2(max(0.0, {a})), -{LARGEST_FLOAT})"),
        ALU_RECIP_CLAMPED => clamped_to_largest(&format!("1.0 / {a}")),
        ALU_RECIP_FF => format!("flushInfinity(1.0 / {a})"),
        ALU_RECIPSQRT_CLAMPED => clamped_to_largest(&format!("1.0 / sqrt({a})")),
        ALU_RECIPSQRT_FF => format!("flushInfinity(1.0 / sqrt({a}))"),
        _ => return None,
    })
}

pub(crate) fn op3_value(opcode: u32, a: &str, b: &str, c: &str) -> Option<String> {
    let choose = |test: String| format!("({test} ? {b} : {c})");
    let sum = || format!("{a} * {b} + {c}");
    Some(match opcode {
        OP3_CNDE => choose(format!("{a} == 0.0")),
        OP3_CNDGT => choose(format!("{a} > 0.0")),
        OP3_CNDGE => choose(format!("{a} >= 0.0")),
        OP3_CNDE_INT => choose(format!("{} == 0", as_int(a))),
        OP3_CNDGT_INT => choose(format!("{} > 0", as_int(a))),
        OP3_CNDGE_INT => choose(format!("{} >= 0", as_int(a))),
        OP3_MULTIPLY_ADD_ALT | OP3_MULADD | OP3_MULADD_IEEE => sum(),
        OP3_MULADD_M2 => format!("2.0 * ({})", sum()),
        OP3_MULADD_M4 => format!("4.0 * ({})", sum()),
        OP3_MULADD_D2 => format!("0.5 * ({})", sum()),
        _ => return None,
    })
}

/// The multiply-adds whose product is zero when either operand is zero.
pub(crate) fn exact_op3_value(opcode: u32, a: &str, b: &str, c: &str) -> Option<String> {
    let sum = format!("mulLegacy({a}, {b}) + {c}");
    Some(match opcode {
        OP3_MULADD => sum,
        OP3_MULADD_M2 => format!("2.0 * ({sum})"),
        OP3_MULADD_M4 => format!("4.0 * ({sum})"),
        OP3_MULADD_D2 => format!("0.5 * ({sum})"),
        _ => return None,
    })
}

/// PRED_SET compares set the predicate as well as producing a value.
pub(crate) fn predicate_condition(opcode: u32, a: &str, b: &str) -> Option<String> {
    match opcode {
        ALU_PRED_SETE..=ALU_PRED_SETNE => Some(format!("{a} {} {b}", operator(opcode))),
        ALU_PRED_SETE_INT..=ALU_PRED_SETNE_INT => {
            Some(compare_int(opcode - ALU_PRED_SETE_INT, a, b))
        }
        _ => None,
    }
}

pub(crate) fn predicate_value(opcode: u32, flag: &str) -> String {
    if opcode >= ALU_PRED_SETE_INT {
        as_mask(flag)
    } else {
        as_flag(flag)
    }
}

/// KILLE, KILLGT, KILLGE, KILLNE and their integer forms.
pub(crate) fn kill_condition(opcode: u32, a: &str, b: &str) -> Option<String> {
    match opcode {
        ALU_KILLE..=ALU_KILLNE => Some(format!("{a} {} {b}", operator(opcode - ALU_KILLE))),
        ALU_KILLE_INT..=ALU_KILLNE_INT => Some(compare_int(opcode - ALU_KILLE_INT, a, b)),
        _ => None,
    }
}

/// The value MOVA puts in the address register.
pub(crate) fn address_value(opcode: u32, a: &str, clamp_before_conversion: bool) -> String {
    if opcode != ALU_MOVA_FLOOR {
        format!("clamp({}, {ADDRESS_MIN}, {ADDRESS_MAX})", as_int(a))
    } else if clamp_before_conversion {
        format!("int(clamp(floor({a}), {ADDRESS_MIN}.0, {ADDRESS_MAX}.0))")
    } else {
        format!("clamp(int(floor({a})), {ADDRESS_MIN}, {ADDRESS_MAX})")
    }
}

pub(crate) fn with_output_modifier(expression: String, modifier: u32) -> String {
    match modifier {
        1 => format!("2.0 * ({expression})"),
        2 => format!("4.0 * ({expression})"),
        3 => format!("0.5 * ({expression})"),
        _ => expression,
    }
}

pub(crate) fn clamp_if_asked(expression: String, w1: u32) -> String {
    if w1 >> 31 != 0 {
        format!("clamp({expression}, 0.0, 1.0)")
    } else {
        expression
    }
}
