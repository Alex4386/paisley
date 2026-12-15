#if os(iOS)
import UIKit

/// Hardware keyboard (UIKeyboardHIDUsage) → Windows CE virtual-key codes.
enum IOSKeyMap {
    private static let named: [UIKeyboardHIDUsage: UInt32] = [
        .keyboardDeleteOrBackspace: VK.back, .keyboardTab: VK.tab, .keyboardReturnOrEnter: VK.returnKey,
        .keypadEnter: VK.returnKey, .keyboardLeftShift: VK.shift, .keyboardRightShift: VK.shift,
        .keyboardLeftControl: VK.control, .keyboardRightControl: VK.control, .keyboardLeftAlt: VK.menu,
        .keyboardRightAlt: VK.menu, .keyboardEscape: VK.escape, .keyboardSpacebar: VK.space,
        .keyboardPageUp: VK.prior, .keyboardPageDown: VK.next, .keyboardEnd: VK.end, .keyboardHome: VK.home,
        .keyboardLeftArrow: VK.left, .keyboardUpArrow: VK.up, .keyboardRightArrow: VK.right,
        .keyboardDownArrow: VK.down, .keyboardInsert: VK.insert, .keyboardDeleteForward: VK.delete,
        .keypadAsterisk: VK.multiply, .keypadPlus: VK.add, .keypadHyphen: VK.subtract, .keypadPeriod: VK.decimal,
        .keypadSlash: VK.divide, .keyboardSemicolon: VK.oem1, .keyboardEqualSign: VK.oemPlus,
        .keyboardComma: VK.oemComma, .keyboardHyphen: VK.oemMinus, .keyboardPeriod: VK.oemPeriod,
        .keyboardSlash: VK.oem2, .keyboardGraveAccentAndTilde: VK.oem3, .keyboardOpenBracket: VK.oem4,
        .keyboardBackslash: VK.oem5, .keyboardCloseBracket: VK.oem6, .keyboardQuote: VK.oem7,
    ]

    static func vk(_ usage: UIKeyboardHIDUsage) -> UInt32? {
        let r = usage.rawValue
        if (UIKeyboardHIDUsage.keyboardA.rawValue...UIKeyboardHIDUsage.keyboardZ.rawValue).contains(r) {
            return VK.letterA + UInt32(r - UIKeyboardHIDUsage.keyboardA.rawValue)
        }
        // HID orders the digit row 1..9, 0.
        if (UIKeyboardHIDUsage.keyboard1.rawValue...UIKeyboardHIDUsage.keyboard9.rawValue).contains(r) {
            return VK.digit0 + 1 + UInt32(r - UIKeyboardHIDUsage.keyboard1.rawValue)
        }
        if usage == .keyboard0 { return VK.digit0 }
        if (UIKeyboardHIDUsage.keypad1.rawValue...UIKeyboardHIDUsage.keypad9.rawValue).contains(r) {
            return VK.numpad0 + 1 + UInt32(r - UIKeyboardHIDUsage.keypad1.rawValue)
        }
        if usage == .keypad0 { return VK.numpad0 }
        if (UIKeyboardHIDUsage.keyboardF1.rawValue...UIKeyboardHIDUsage.keyboardF12.rawValue).contains(r) {
            return VK.f1 + UInt32(r - UIKeyboardHIDUsage.keyboardF1.rawValue)
        }
        return named[usage]
    }
}
#endif
