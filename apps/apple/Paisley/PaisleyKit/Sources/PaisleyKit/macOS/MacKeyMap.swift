#if os(macOS)
import AppKit
import Carbon.HIToolbox

/// macOS virtual key codes (kVK_*) → Windows CE virtual-key codes.
enum MacKeyMap {
    private static let letters: [Int: Character] = [
        kVK_ANSI_A: "A", kVK_ANSI_B: "B", kVK_ANSI_C: "C", kVK_ANSI_D: "D", kVK_ANSI_E: "E", kVK_ANSI_F: "F",
        kVK_ANSI_G: "G", kVK_ANSI_H: "H", kVK_ANSI_I: "I", kVK_ANSI_J: "J", kVK_ANSI_K: "K", kVK_ANSI_L: "L",
        kVK_ANSI_M: "M", kVK_ANSI_N: "N", kVK_ANSI_O: "O", kVK_ANSI_P: "P", kVK_ANSI_Q: "Q", kVK_ANSI_R: "R",
        kVK_ANSI_S: "S", kVK_ANSI_T: "T", kVK_ANSI_U: "U", kVK_ANSI_V: "V", kVK_ANSI_W: "W", kVK_ANSI_X: "X",
        kVK_ANSI_Y: "Y", kVK_ANSI_Z: "Z",
    ]
    private static let digits: [Int: UInt32] = [
        kVK_ANSI_0: 0, kVK_ANSI_1: 1, kVK_ANSI_2: 2, kVK_ANSI_3: 3, kVK_ANSI_4: 4,
        kVK_ANSI_5: 5, kVK_ANSI_6: 6, kVK_ANSI_7: 7, kVK_ANSI_8: 8, kVK_ANSI_9: 9,
    ]
    private static let keypad: [Int: UInt32] = [
        kVK_ANSI_Keypad0: 0, kVK_ANSI_Keypad1: 1, kVK_ANSI_Keypad2: 2, kVK_ANSI_Keypad3: 3, kVK_ANSI_Keypad4: 4,
        kVK_ANSI_Keypad5: 5, kVK_ANSI_Keypad6: 6, kVK_ANSI_Keypad7: 7, kVK_ANSI_Keypad8: 8, kVK_ANSI_Keypad9: 9,
    ]
    private static let functionKeys: [Int] = [
        kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10, kVK_F11, kVK_F12,
    ]
    private static let named: [Int: UInt32] = [
        kVK_Delete: VK.back, kVK_Tab: VK.tab, kVK_Return: VK.returnKey, kVK_ANSI_KeypadEnter: VK.returnKey,
        kVK_Shift: VK.shift, kVK_RightShift: VK.shift, kVK_Control: VK.control, kVK_RightControl: VK.control,
        kVK_Option: VK.menu, kVK_RightOption: VK.menu, kVK_Escape: VK.escape, kVK_Space: VK.space,
        kVK_PageUp: VK.prior, kVK_PageDown: VK.next, kVK_End: VK.end, kVK_Home: VK.home,
        kVK_LeftArrow: VK.left, kVK_UpArrow: VK.up, kVK_RightArrow: VK.right, kVK_DownArrow: VK.down,
        kVK_Help: VK.insert, kVK_ForwardDelete: VK.delete,
        kVK_ANSI_KeypadMultiply: VK.multiply, kVK_ANSI_KeypadPlus: VK.add, kVK_ANSI_KeypadMinus: VK.subtract,
        kVK_ANSI_KeypadDecimal: VK.decimal, kVK_ANSI_KeypadDivide: VK.divide,
        kVK_ANSI_Semicolon: VK.oem1, kVK_ANSI_Equal: VK.oemPlus, kVK_ANSI_Comma: VK.oemComma,
        kVK_ANSI_Minus: VK.oemMinus, kVK_ANSI_Period: VK.oemPeriod, kVK_ANSI_Slash: VK.oem2,
        kVK_ANSI_Grave: VK.oem3, kVK_ANSI_LeftBracket: VK.oem4, kVK_ANSI_Backslash: VK.oem5,
        kVK_ANSI_RightBracket: VK.oem6, kVK_ANSI_Quote: VK.oem7,
    ]

    static func vk(keyCode: UInt16) -> UInt32? {
        let k = Int(keyCode)
        if let c = letters[k] { return VK.letterA + UInt32(c.asciiValue! - Character("A").asciiValue!) }
        if let d = digits[k] { return VK.digit0 + d }
        if let d = keypad[k] { return VK.numpad0 + d }
        if let i = functionKeys.firstIndex(of: k) { return VK.f1 + UInt32(i) }
        return named[k]
    }

    /// The modifier flag a modifier key toggles (for flagsChanged).
    static func modifierFlag(keyCode: UInt16) -> NSEvent.ModifierFlags? {
        switch Int(keyCode) {
        case kVK_Shift, kVK_RightShift: return .shift
        case kVK_Control, kVK_RightControl: return .control
        case kVK_Option, kVK_RightOption: return .option
        default: return nil
        }
    }
}
#endif
