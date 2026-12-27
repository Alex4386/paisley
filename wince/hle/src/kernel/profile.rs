//! Optional guest PC sampling: which module the guest's instructions run in. Off unless `start` is called; then
//! `cpu::run` runs in slices of `every` instructions and counts the PC after each full slice.

use crate::emu::Emu;
use std::collections::HashMap;

const PAGE_SHIFT: u32 = 12;

pub(crate) struct PcProfile {
    pub(crate) every: u32,
    pages: HashMap<u32, u64>,
}

impl PcProfile {
    pub(crate) fn hit(&mut self, pc: u32) {
        *self.pages.entry(pc >> PAGE_SHIFT).or_insert(0) += 1;
    }
}

/// Starts sampling the PC every `every` guest instructions (clears earlier samples).
pub fn start(emu: &mut Emu, every: u32) {
    emu.kernel.profile = Some(PcProfile { every: every.max(1), pages: HashMap::new() });
}

/// Samples per module (name, samples), most first; PCs outside every module count as "(other)".
pub fn report(emu: &Emu) -> Vec<(String, u64)> {
    let Some(p) = &emu.kernel.profile else { return Vec::new() };
    let mods = crate::loader::modules_list(emu);
    let mut per: HashMap<String, u64> = HashMap::new();
    for (&page, &n) in &p.pages {
        let addr = page << PAGE_SHIFT;
        let name = mods
            .iter()
            .find(|m| m.size > 0 && addr >= m.base && addr - m.base < m.size)
            .map_or_else(|| "(other)".to_string(), |m| m.name.clone());
        *per.entry(name).or_insert(0) += n;
    }
    let mut v: Vec<(String, u64)> = per.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}
