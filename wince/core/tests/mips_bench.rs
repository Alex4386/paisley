//! MIPS interpreter throughput: a counted loop with a load, a store, ALU work and a branch with a filled delay slot.
//! Run with `cargo test -p wince-core --test mips_bench -- --ignored --nocapture`.

#[path = "common/mips.rs"]
mod m;
use m::*;

#[test]
#[ignore]
fn mips_loop_throughput() {
    const ITER: u32 = 20_000_000;
    let mut code = li(T0, ITER).to_vec();
    code.extend([
        addiu(S0, ZERO, 0),
        lui(S1, DATA >> 16),
        // loop:
        mem(LW, T1, 0, S1),
        alu(ADDU, T1, T1, T0),
        mem(SW, T1, 0, S1),
        addiu(T0, T0, -1),
        bne(T0, ZERO, -5),
        addiu(S0, S0, 1), // delay slot
    ]);
    let mut c = setup();
    code.push(brk(END));
    load_at(&mut c, CODE, &code);
    let t = std::time::Instant::now();
    while c.run(1_000_000) == EXIT_BUDGET {}
    let dt = t.elapsed().as_secs_f64();
    assert_eq!(c.exit_reason(), EXIT_BKPT);
    assert_eq!(c.reg(S0 as usize), ITER);
    // Five steps per iteration (the branch and its slot count as one), six MIPS instructions.
    let steps = c.insn_count() as f64;
    println!("{:.1} M steps/s, {:.1} M MIPS instructions/s", steps / dt / 1e6, steps * 6.0 / 5.0 / dt / 1e6);
}
