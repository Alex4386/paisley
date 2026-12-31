//! x86 register-only instructions against reference results recorded on a host x86 CPU (see
//! common/x86_ref_data.rs): group-1 ALU ops in all sizes and forms, INC/DEC/NEG/NOT/MUL/IMUL/DIV/IDIV, shifts and
//! rotates with every count class, SHLD/SHRD, BT*, BSF/BSR, MOVZX/MOVSX, BSWAP, CMOVcc, SETcc, XCHG, XADD,
//! CMPXCHG, CBW/CWDE/CWD/CDQ, LAHF/SAHF/CMC/CLC/STC, TEST, LEA and MOV.

#[path = "common/x86.rs"]
mod x86h;
#[path = "common/x86_ref_data.rs"]
mod x86_ref_data;

use x86_ref_data::VECTORS;
use x86h::*;

/// Register numbers of the vector arrays (ESP is never an operand).
const SLOTS: [usize; 7] = [EAX, ECX, EDX, EBX, EBP, ESI, EDI];

#[test]
fn reference_vectors() {
    assert!(VECTORS.len() > 400);
    let mut bad = Vec::new();
    for (k, &(code, rin, fin, rout, fout, fmask, rmask)) in VECTORS.iter().enumerate() {
        let mut c = setup();
        let mut bytes = code.to_vec();
        bytes.push(0xCC); // int3
        load(&mut c, &bytes);
        for (i, &r) in SLOTS.iter().enumerate() {
            c.set_reg(r, rin[i]);
        }
        c.set_reg(EFLAGS, fin);
        let exit = c.run(10);
        let mut ok = exit == EXIT_BKPT && c.exit_args() == (CODE + code.len() as u32, 3);
        for (i, &r) in SLOTS.iter().enumerate() {
            if rmask & (1 << i) != 0 && c.reg(r) != rout[i] {
                ok = false;
            }
        }
        if (c.reg(EFLAGS) ^ fout) & fmask & ARITH != 0 {
            ok = false;
        }
        assert_eq!(c.reg(ESP), STACK_TOP);
        if !ok {
            let got: Vec<u32> = SLOTS.iter().map(|&r| c.reg(r)).collect();
            bad.push(format!(
                "#{k} {code:02x?}: got {got:x?} fl {:#x}, want {rout:x?} fl {fout:#x} (mask {fmask:#x})",
                c.reg(EFLAGS)
            ));
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
