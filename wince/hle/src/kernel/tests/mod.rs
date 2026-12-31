//! Kernel unit tests. They run real wince-core ARM (and MIPS, x86) code through the scheduler with a test-only thunk resolver.

pub(crate) mod util;

mod arch_mips;
mod arch_x86;
mod audit;
mod implicit;
mod mapping;
mod memory;
mod sched;
mod sync;
mod time;
