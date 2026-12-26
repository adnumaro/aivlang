//! AArch64 instruction encoder for the closed set produced by `emit`.
//! Labels and PC are byte addresses. The caller serializes words little-endian.
//! Reject unrepresentable offsets instead of truncating fields.
use std::collections::BTreeMap;

pub(super) fn instruction(
    line: &str,
    pc: u64,
    labels: &BTreeMap<String, u64>,
) -> Result<u32, String> {
    if !pc.is_multiple_of(4) {
        return Err("Unaligned instruction".into());
    }
    encode(line.trim(), pc, labels).ok_or_else(|| {
        "Unsupported AArch64 instruction, unresolved label or value out of range".into()
    })
}

fn register(name: &str, class: char) -> Option<u32> {
    let n: u32 = name.strip_prefix(class)?.parse().ok()?;
    // In the integer classes register 31 needs an explicit SP or ZR spelling.
    (n < 32 && (n != 31 || !matches!(class, 'w' | 'x'))).then_some(n)
}

fn x(name: &str) -> Option<u32> {
    match name {
        "xzr" => Some(31),
        _ => register(name, 'x'),
    }
}

fn base(name: &str) -> Option<u32> {
    match name {
        "sp" => Some(31),
        _ => register(name, 'x'),
    }
}

fn vector(name: &str, lanes: &str) -> Option<u32> {
    register(name.strip_suffix(lanes)?, 'v')
}

fn immediate(s: &str, bits: u32) -> Option<u32> {
    let n = s.strip_prefix('#')?.parse().ok()?;
    (n < (1u32 << bits)).then_some(n)
}

fn signed(n: i128, bits: u32) -> Option<u32> {
    let bound = 1i128 << (bits - 1);
    (-bound..bound)
        .contains(&n)
        .then_some((n as u32) & ((1 << bits) - 1))
}

fn condition(c: &str) -> Option<u32> {
    Some(match c {
        "eq" => 0,
        "ne" => 1,
        "mi" => 4,
        "vs" => 6,
        "ls" => 9,
        "ge" => 10,
        "lt" => 11,
        "gt" => 12,
        "le" => 13,
        _ => return None,
    })
}

fn offset(s: &str, labels: &BTreeMap<String, u64>, scale: u32) -> Option<u32> {
    let bytes = if let Some(label) = s.strip_prefix(":lo12:") {
        *labels.get(label)? as u32 & 4095
    } else {
        immediate(s, 12 + scale)?
    };
    (bytes % (1 << scale) == 0).then_some(bytes >> scale)
}

fn memory(op: &str, args: &[&str], labels: &BTreeMap<String, u64>) -> Option<u32> {
    let (rt, rn, off) = match *args {
        [rt, addr] => (rt, addr.strip_suffix(']')?, "#0"),
        [rt, rn, off] => (rt, rn, off.strip_suffix(']')?),
        _ => return None,
    };
    let (opcode, class, scale) = match op {
        "ldr" if rt.starts_with('x') => (0xf9400000, 'x', 3),
        "str" if rt.starts_with('x') => (0xf9000000, 'x', 3),
        "ldr" => (0xb9400000, 'w', 2),
        "str" => (0xb9000000, 'w', 2),
        "ldrb" => (0x39400000, 'w', 0),
        "strb" => (0x39000000, 'w', 0),
        "ldrh" => (0x79400000, 'w', 1),
        _ => return None,
    };
    let rn = base(rn.strip_prefix('[')?)?;
    Some(opcode | offset(off, labels, scale)? << 10 | rn << 5 | register(rt, class)?)
}

fn encode(line: &str, pc: u64, labels: &BTreeMap<String, u64>) -> Option<u32> {
    let branch = |label: &str, bits| {
        let delta = i128::from(*labels.get(label)?) - i128::from(pc);
        if delta % 4 != 0 {
            return None;
        }
        signed(delta / 4, bits)
    };
    if line == "ret" {
        return Some(0xd65f03c0);
    }
    let (op, args) = line.split_once(' ')?;
    let args: Vec<_> = args.split(',').map(str::trim).collect();
    let s = |name| register(name, 's');
    let w = |name| register(name, 'w');
    let v = |name| vector(name, ".4s");
    Some(match (op, args.as_slice()) {
        ("b", [dest]) => 0x14000000 | branch(dest, 26)?,
        ("bl", [dest]) => 0x94000000 | branch(dest, 26)?,
        (op, [dest]) if op.starts_with("b.") => {
            0x54000000 | branch(dest, 19)? << 5 | condition(&op[2..])?
        }
        ("cbz" | "cbnz", [rt, dest]) => {
            let code = if op == "cbz" { 0xb4000000 } else { 0xb5000000 };
            code | branch(dest, 19)? << 5 | x(rt)?
        }
        ("adrp", [rd, label]) => {
            let pages = i128::from(*labels.get(*label)? >> 12) - i128::from(pc >> 12);
            let imm = signed(pages, 21)?;
            0x90000000 | (imm & 3) << 29 | (imm >> 2) << 5 | x(rd)?
        }
        ("add" | "sub", [rd, rn, imm]) => {
            let code = if op == "add" { 0x91000000 } else { 0xd1000000 };
            code | offset(imm, labels, 0)? << 10 | base(rn)? << 5 | base(rd)?
        }
        ("ldr" | "ldrb" | "ldrh" | "str" | "strb", args) => memory(op, args, labels)?,
        ("stp", ["x29", "x30", "[sp", "#-16]!"]) => 0xa9bf7bfd,
        ("ldp", ["x29", "x30", "[sp]", "#16"]) => 0xa8c17bfd,
        ("stp" | "ldp", [rt, rt2, addr]) => {
            let code = if op == "ldp" { 0xa9400000 } else { 0xa9000000 };
            let rn = base(addr.strip_prefix('[')?.strip_suffix(']')?)?;
            code | x(rt2)? << 10 | rn << 5 | x(rt)?
        }
        ("ldp" | "stp", [rt, rt2, addr, off]) => {
            let bytes = immediate(off.strip_suffix(']')?, 10)?;
            if bytes % 16 != 0 {
                return None;
            }
            let rn = base(addr.strip_prefix('[')?)?;
            let code = if op == "ldp" { 0xad400000 } else { 0xad000000 };
            code | (bytes / 16) << 15 | register(rt2, 'q')? << 10 | rn << 5 | register(rt, 'q')?
        }
        ("mov" | "movz", [rd, imm]) if imm.starts_with('#') => {
            0xd2800000 | immediate(imm, 16)? << 5 | x(rd)?
        }
        ("movk", [rd, imm, lsl]) => {
            let shift = immediate(lsl.strip_prefix("lsl ")?, 6)?;
            if shift % 16 != 0 {
                return None;
            }
            0xf2800000 | (shift / 16) << 21 | immediate(imm, 16)? << 5 | x(rd)?
        }
        ("mov", [rd, rn]) if *rd == "sp" || *rn == "sp" => 0x91000000 | base(rn)? << 5 | base(rd)?,
        ("mov", [rd, rn]) if rd.starts_with('w') => 0x2a0003e0 | w(rn)? << 16 | w(rd)?,
        ("mov", [rd, rn]) => 0xaa0003e0 | x(rn)? << 16 | x(rd)?,
        ("svc", [imm]) => 0xd4000001 | immediate(imm, 16)? << 5,
        ("lsl", [rd, rn, "#16"]) => 0x53103c00 | w(rn)? << 5 | w(rd)?,
        ("eor", [rd, rn, "#1"]) => 0xd2400000 | x(rn)? << 5 | x(rd)?,
        ("negs", [rd, rm]) => 0xeb0003e0 | x(rm)? << 16 | x(rd)?,
        ("cmp" | "cmn", [rn, imm]) if imm.starts_with('#') => {
            let code = if op == "cmp" { 0xf100001f } else { 0xb100001f };
            code | immediate(imm, 12)? << 10 | base(rn)? << 5
        }
        ("cmp", [rn, rm]) => 0xeb00001f | x(rm)? << 16 | x(rn)? << 5,
        ("cmp", [rn, rm, "asr #63"]) => 0xeb80fc1f | x(rm)? << 16 | x(rn)? << 5,
        ("cset", [rd, cond]) => 0x9a9f07e0 | (condition(cond)? ^ 1) << 12 | x(rd)?,
        ("csel", [rd, rn, rm, cond]) => {
            0x9a800000 | x(rm)? << 16 | condition(cond)? << 12 | x(rn)? << 5 | x(rd)?
        }
        ("msub", [rd, rn, rm, ra]) => {
            0x9b008000 | x(rm)? << 16 | x(ra)? << 10 | x(rn)? << 5 | x(rd)?
        }
        ("adds" | "subs" | "smulh" | "mul" | "sdiv", [rd, rn, rm]) => {
            let code = match op {
                "adds" => 0xab000000,
                "subs" => 0xeb000000,
                "smulh" => 0x9b407c00,
                "mul" => 0x9b007c00,
                "sdiv" => 0x9ac00c00,
                _ => return None,
            };
            code | x(rm)? << 16 | x(rn)? << 5 | x(rd)?
        }
        ("scvtf", [rd, rn]) => 0x9e220000 | x(rn)? << 5 | s(rd)?,
        ("fcvtzs", [rd, rn]) => 0x9e380000 | s(rn)? << 5 | x(rd)?,
        ("fsqrt", [rd, rn]) => 0x1e21c000 | s(rn)? << 5 | s(rd)?,
        ("fmov", [rd, rn]) if rd.starts_with('x') => 0x9e660000 | register(rn, 'd')? << 5 | x(rd)?,
        ("fmov", [rd, rn]) if rd.starts_with('d') => 0x9e670000 | x(rn)? << 5 | register(rd, 'd')?,
        ("fmov", [rd, rn]) if rd.starts_with('w') => 0x1e260000 | s(rn)? << 5 | w(rd)?,
        ("fmov", [rd, rn]) => 0x1e270000 | w(rn)? << 5 | s(rd)?,
        ("fcmp", [rn, rm]) if rn.starts_with('d') => {
            0x1e602000 | register(rm, 'd')? << 16 | register(rn, 'd')? << 5
        }
        ("fcmp", [rn, rm]) => 0x1e202000 | s(rm)? << 16 | s(rn)? << 5,
        ("movi", [rd, "#0"]) => 0x4f000400 | v(rd)?,
        ("dup", [rd, rn]) => 0x4e040c00 | w(rn)? << 5 | v(rd)?,
        ("shll", [rd, rn, "#16"]) => 0x2e613800 | vector(rn, ".4h")? << 5 | v(rd)?,
        ("shll2", [rd, rn, "#16"]) => 0x6e613800 | vector(rn, ".8h")? << 5 | v(rd)?,
        ("faddp", [rd, rn]) => 0x7e30d800 | vector(rn, ".2s")? << 5 | s(rd)?,
        ("fmla" | "fadd" | "fmul" | "faddp", [rd, rn, rm]) if rd.starts_with('v') => {
            let code = match op {
                "fmla" => 0x4e20cc00,
                "fadd" => 0x4e20d400,
                "fmul" => 0x6e20dc00,
                "faddp" => 0x6e20d400,
                _ => return None,
            };
            code | v(rm)? << 16 | v(rn)? << 5 | v(rd)?
        }
        ("fadd" | "fsub" | "fmul" | "fdiv", [rd, rn, rm]) => {
            let code = match op {
                "fadd" => 0x1e202800,
                "fsub" => 0x1e203800,
                "fmul" => 0x1e200800,
                "fdiv" => 0x1e201800,
                _ => return None,
            };
            if rd.starts_with('d') {
                let d = |name| register(name, 'd');
                return Some(code | 1 << 22 | d(rm)? << 16 | d(rn)? << 5 | d(rd)?);
            }
            code | s(rm)? << 16 | s(rn)? << 5 | s(rd)?
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_and_frame_instructions() {
        let labels = BTreeMap::new();
        for (src, word) in [
            ("mov x9,sp", 0x910003e9),
            ("stp x29,x30,[sp,#-16]!", 0xa9bf7bfd),
            ("sub sp,sp,#48", 0xd100c3ff),
            ("str x1,[sp,#8]", 0xf90007e1),
            ("ldr x0,[sp,#16]", 0xf9400be0),
            ("movz x0,#122", 0xd2800f40),
            ("movk x0,#1,lsl #16", 0xf2a00020),
            ("mov x0,x1", 0xaa0103e0),
            ("negs xzr,x0", 0xeb0003ff),
            ("smulh x2,x0,x1", 0x9b417c02),
            ("cmp x2,x0,asr #63", 0xeb80fc5f),
            ("cset x0,eq", 0x9a9f17e0),
            ("msub x0,x2,x1,x0", 0x9b018040),
            ("csel x0,xzr,x0,eq", 0x9a8003e0),
            ("ldp x29,x30,[sp],#16", 0xa8c17bfd),
            ("svc #0", 0xd4000001),
            ("ret", 0xd65f03c0),
        ] {
            assert_eq!(instruction(src, 0, &labels), Ok(word), "{src}");
        }
    }

    #[test]
    fn single_precision_and_neon() {
        let labels = BTreeMap::new();
        for (src, word) in [
            ("ldrh w0,[x0]", 0x79400000),
            ("lsl w0,w0,#16", 0x53103c00),
            ("scvtf s0,x0", 0x9e220000),
            ("fcvtzs x0,s0", 0x9e380000),
            ("fmov s1,w1", 0x1e270021),
            ("fadd s0,s0,s1", 0x1e212800),
            ("fsqrt s0,s0", 0x1e21c000),
            ("ldp q20,q21,[x1,#32]", 0xad415434),
            ("stp q14,q15,[x0,#224]", 0xad073c0e),
            ("dup v16.4s,w5", 0x4e040cb0),
            ("fmul v17.4s,v17.4s,v16.4s", 0x6e30de31),
            ("shll v4.4s,v16.4h,#16", 0x2e613a04),
            ("shll2 v5.4s,v16.8h,#16", 0x6e613a05),
            ("fmla v0.4s,v4.4s,v18.4s", 0x4e32cc80),
            ("fadd v0.4s,v0.4s,v1.4s", 0x4e21d400),
            ("faddp v0.4s,v0.4s,v0.4s", 0x6e20d400),
            ("faddp s0,v0.2s", 0x7e30d800),
        ] {
            assert_eq!(instruction(src, 0, &labels), Ok(word), "{src}");
        }
    }

    // The words are those of clang.
    #[test]
    fn double_precision() {
        let labels = BTreeMap::new();
        for (src, word) in [
            ("fmov d1,x1", 0x9e670021),
            ("fmov x0,d0", 0x9e660000),
            ("fadd d0,d0,d1", 0x1e612800),
            ("fsub d1,d0,d0", 0x1e603801),
            ("fmul d0,d0,d1", 0x1e610800),
            ("fdiv d0,d0,d1", 0x1e611800),
            ("fcmp d1,d1", 0x1e612020),
        ] {
            assert_eq!(instruction(src, 0, &labels), Ok(word), "{src}");
        }
        assert!(instruction("fadd d0,d0,s1", 0, &labels).is_err());
    }

    #[test]
    fn signed_branches_and_page_relocations() {
        let labels = BTreeMap::from([
            ("stack".to_string(), 0x237ed0),
            ("data".to_string(), 0x1288),
            ("back".to_string(), 0xffc),
            ("next".to_string(), 0x1008),
        ]);
        for (pc, src, word) in [
            (0x210770, "adrp x10,stack", 0xf000012a),
            (0x210774, "str x9,[x10,:lo12:stack]", 0xf9076949),
            (0x210778, "ldr x9,[x10,:lo12:stack]", 0xf9476949),
            (0x2ffc, "adrp x0,data", 0xf0ffffe0),
            (0x3000, "add x0,x0,:lo12:data", 0x910a2000),
            (0x1000, "b back", 0x17ffffff),
            (0x1000, "bl next", 0x94000002),
            (0x1000, "cbz x4,next", 0xb4000044),
            (0x1000, "b.ne back", 0x54ffffe1),
            (0x1000, "b.vs next", 0x54000046),
        ] {
            assert_eq!(instruction(src, pc, &labels), Ok(word), "{src}");
        }
    }

    #[test]
    fn rejects_bad_encodings_before_emission() {
        let labels = BTreeMap::from([
            ("unaligned".to_string(), 3),
            ("far".to_string(), 1 << 20),
            ("farther".to_string(), 1 << 27),
            ("distant".to_string(), 1 << 32),
        ]);
        assert!(instruction("ret", 1, &labels).is_err());
        for src in [
            "ret x1",
            "unknown",
            "b undefined",
            "b unaligned",
            "b.ne far",
            "cbz x0,far",
            "bl farther",
            "adrp x10,distant",
            "str x3,[x0,:lo12:unaligned]",
            "ldr x0,[x0,#7]",
            "ldp q1,q2,[x0,#1024]",
            "ldp q1,q2,[x0,#8]",
            "stp q1,q2,[x0,#1024]",
            "stp q1,q2,[x0,#12]",
            "dup v16.4s,x5",
            "fmul v17.4s,v17.4s,v16.8h",
            "movk x0,#1,lsl #32x",
            "movk x0,#1,lsl #24",
            "movz x0,#65536",
            "mov x0,w1",
            "mov sp,x31",
            "stp x0,x1,[xzr]",
            "sub sp,sp,#4096",
            "shll v0.4s,v0.8h,#16",
            "fmla v0.4s,v32.4s,v0.4s",
            "cset x1,broken",
        ] {
            assert!(instruction(src, 0, &labels).is_err(), "{src}");
        }
    }
}
