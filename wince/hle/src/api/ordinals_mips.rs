//! coredll.dll ordinals that differ on MIPS. The ARM coredll exports its compiler runtime helpers (`__addd`,
//! `__rt_sdiv64by64`, `setjmp`, ...) at 2000-2054; the MIPS (and SH) coredll exports a different helper set
//! (`_adds`, `_addd`, ..., the names of the CE 5.0 SDK's SH-4 coredll.lib) at those ordinals, which no public .def
//! lists. This table was recovered from the call sites in MIPS CE images (GiNi SF T4 build, 12 modules):
//! - arity and register use per ordinal (float in a0 / double in a0:a1, result in v0 or v0:v1);
//! - data flow between helpers (2032's result feeds the single-precision ops, 2034's double comes from 2027, ...);
//! - known constants and idioms: 2036(int) / 360000.0 through 2029, `if (x < 0) x = 0` / `if (x > 1) x = 1`
//!   clamps and min/max selects through 2048 and 2052, `if (x == 0) x = 1` through 2050, MFC TRY blocks
//!   (`if (2000(&jmp_buf) == 0)`), and 2005 dividing a 64-bit product by a sign-extended int.
//!
//! Each entry names the HLE export with the same semantics (the ARM name), so the existing implementations serve
//! both CPUs. An ordinal in `MIPS_HELPER_RANGE` but not listed has no known meaning: it resolves to nothing rather
//! than to the ARM helper of that number.

/// Ordinals whose meaning on MIPS comes from `MIPS_COREDLL` only.
pub const MIPS_HELPER_RANGE: std::ops::RangeInclusive<u16> = 2000..=2054;

/// (ordinal, HLE export with the same behavior), sorted by ordinal.
pub static MIPS_COREDLL: &[(u16, &str)] = &[
    (2000, "setjmp"),            // _setjmp: jmp_buf in a0, 0 on the direct return
    (2005, "__rt_sdiv64by64"),   // 64-bit signed division: dividend in a0:a1, divisor in a2:a3
    (2010, "__i64tod"),          // _i64tod
    (2022, "__adds"),            // _adds
    (2023, "__addd"),            // _addd
    (2024, "__subs"),            // _subs
    (2025, "__subd"),            // _subd
    (2026, "__muls"),            // _muls
    (2027, "__muld"),            // _muld
    (2028, "__divs"),            // _divs
    (2029, "__divd"),            // _divd
    (2030, "__stoi"),            // _stoi
    (2031, "__stou"),            // _stou
    (2032, "__itos"),            // _itos
    (2033, "__utos"),            // _utos
    (2034, "__dtoi"),            // _dtoi
    (2035, "__dtou"),            // _dtou
    (2036, "__itod"),            // _itod
    (2037, "__utod"),            // _utod
    (2038, "__stod"),            // _stod
    (2039, "__dtos"),            // _dtos
    (2042, "__lts"),             // _lts (single compares: the same order as the double ones)
    (2043, "__les"),             // _les
    (2044, "__eqs"),             // _eqs
    (2045, "__ges"),             // _ges
    (2046, "__gts"),             // _gts
    (2047, "__nes"),             // _nes
    (2048, "__ltd"),             // _ltd
    (2049, "__led"),             // _led
    (2050, "__eqd"),             // _eqd
    (2051, "__ged"),             // _ged
    (2052, "__gtd"),             // _gtd
    (2053, "__ned"),             // _ned
];

/// The HLE export a MIPS image means by coredll ordinal `ordinal`: Some(Some(name)) when the table knows it,
/// Some(None) when the ordinal is in the helper range but unknown, None when MIPS and ARM agree.
pub fn mips_coredll(ordinal: u16) -> Option<Option<&'static str>> {
    if !MIPS_HELPER_RANGE.contains(&ordinal) {
        return None;
    }
    Some(MIPS_COREDLL.binary_search_by_key(&ordinal, |e| e.0).ok().map(|i| MIPS_COREDLL[i].1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wince_core::abi::{ARCH_ARM, ARCH_MIPS};

    #[test]
    fn mips_coredll_helpers_differ_from_arm() {
        assert!(MIPS_COREDLL.windows(2).all(|w| w[0].0 < w[1].0), "sorted for binary search");
        assert_eq!(crate::api::export_name_for(ARCH_MIPS, "coredll.dll", 2029), Some("__divd"));
        assert_eq!(crate::api::export_name_for(ARCH_ARM, "coredll.dll", 2029), Some("__ltd"));
        assert_eq!(crate::api::export_name_for(ARCH_MIPS, "COREDLL.DLL", 2000), Some("setjmp"));
        // Unknown on MIPS: not the ARM helper of that number.
        assert_eq!(crate::api::export_name_for(ARCH_MIPS, "coredll.dll", 2003), None);
        // Outside the helper range both CPUs agree.
        assert_eq!(
            crate::api::export_name_for(ARCH_MIPS, "coredll.dll", 1095),
            crate::api::export_name_for(ARCH_ARM, "coredll.dll", 1095)
        );
    }
}
