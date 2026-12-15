import Foundation

/// Windows CE virtual-key codes (winuser.h; identical on CE) and the characters TranslateMessage produces for
/// control keys. Same table as wince/src/shell/constants.ts.
enum VK {
    static let back: UInt32 = 0x08
    static let tab: UInt32 = 0x09
    static let returnKey: UInt32 = 0x0D
    static let shift: UInt32 = 0x10
    static let control: UInt32 = 0x11
    static let menu: UInt32 = 0x12
    static let escape: UInt32 = 0x1B
    static let space: UInt32 = 0x20
    static let prior: UInt32 = 0x21
    static let next: UInt32 = 0x22
    static let end: UInt32 = 0x23
    static let home: UInt32 = 0x24
    static let left: UInt32 = 0x25
    static let up: UInt32 = 0x26
    static let right: UInt32 = 0x27
    static let down: UInt32 = 0x28
    static let insert: UInt32 = 0x2D
    static let delete: UInt32 = 0x2E
    /// '0'..'9' are 0x30..0x39, 'A'..'Z' are 0x41..0x5A.
    static let digit0: UInt32 = 0x30
    static let letterA: UInt32 = 0x41
    static let numpad0: UInt32 = 0x60
    static let multiply: UInt32 = 0x6A
    static let add: UInt32 = 0x6B
    static let subtract: UInt32 = 0x6D
    static let decimal: UInt32 = 0x6E
    static let divide: UInt32 = 0x6F
    static let f1: UInt32 = 0x70
    static let oem1: UInt32 = 0xBA // ;:
    static let oemPlus: UInt32 = 0xBB
    static let oemComma: UInt32 = 0xBC
    static let oemMinus: UInt32 = 0xBD
    static let oemPeriod: UInt32 = 0xBE
    static let oem2: UInt32 = 0xBF // /?
    static let oem3: UInt32 = 0xC0 // `~
    static let oem4: UInt32 = 0xDB // [{
    static let oem5: UInt32 = 0xDC // \|
    static let oem6: UInt32 = 0xDD // ]}
    static let oem7: UInt32 = 0xDE // '"

    /// WM_CHAR characters of control keys.
    private static let controlChars: [UInt32: UInt32] = [back: 0x08, tab: 0x09, returnKey: 0x0D, escape: 0x1B]

    /// The character a key produces (0 = none): control characters for Backspace/Tab/Enter/Escape, else a single
    /// printable character as typed, unless Ctrl/Alt/Cmd is held.
    static func character(vk: UInt32, typed: String?, modified: Bool) -> UInt32 {
        if let c = controlChars[vk] { return c }
        guard !modified, let typed, typed.unicodeScalars.count == 1, let s = typed.unicodeScalars.first,
              s.value >= 0x20, s.value != 0x7F, !(0xF700...0xF8FF).contains(s.value)
        else { return 0 }
        return s.value
    }
}
