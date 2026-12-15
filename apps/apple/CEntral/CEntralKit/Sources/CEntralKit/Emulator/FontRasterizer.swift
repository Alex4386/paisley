import CoreGraphics
import CoreText
import Foundation

/// font_metrics / font_glyph with Core Text. The requested height is the GDI cell height (ascent + descent,
/// internal leading included), so the point size is chosen to make the font's ascent+descent match it, like the
/// browser host (wince/src/host/fonts.ts). CE face names map to similar Apple fonts with Korean fallbacks.
/// Used only from the emulator thread.
final class FontRasterizer {
    struct Request: Hashable {
        var face: String
        var height: Int32
        var weight: Int32
        var italic: Bool
    }

    struct Metrics {
        var ascent: Int32
        var descent: Int32
        var internalLeading: Int32
        var avgCharWidth: Int32
        var maxCharWidth: Int32
    }

    private struct Resolved {
        var font: CTFont
        var metrics: Metrics
    }

    private struct GlyphKey: Hashable {
        var request: Request
        var scalar: UInt32
    }

    /// Transparent padding around the cell when rendering, for overhangs and italics.
    private static let glyphPad = 4
    /// Size used to measure a face's ascent/descent ratio.
    private static let measureSize: CGFloat = 100
    /// Shear of synthesised italics (tan of about 12 degrees).
    private static let italicShear: CGFloat = 0.21
    private static let glyphCacheMax = 8192
    private static let avgSample = "abcdefghijklmnopqrstuvwxyz"
    private static let wideSamples = ["W", "M", "@", "\u{AC00}", "\u{D55C}", "\u{6F22}"]

    private static let sans = ["Tahoma", "Verdana", "Helvetica Neue", "Arial"]
    private static let serif = ["Times New Roman", "Times", "AppleMyungjo"]
    private static let mono = ["Courier New", "Courier", "Menlo"]
    private static let korean = "Apple SD Gothic Neo"
    /// CE/Windows Korean faces that have no Apple counterpart of the same name.
    private static let koreanAliases: Set<String> = [
        "gulim", "gulimche", "dotum", "dotumche", "malgun gothic", "굴림", "굴림체", "돋움", "돋움체", "맑은 고딕",
    ]
    private static let generic: Set<String> = ["", "system", "ms shell dlg", "ms sans serif"]

    private var fonts: [Request: Resolved] = [:]
    private var glyphs: [GlyphKey: Data?] = [:]

    /// The first installed family of `face`'s own name and a sans/serif/mono stack, with a Korean cascade.
    private static func baseFont(face: String, size: CGFloat) -> CTFont {
        let f = face.trimmingCharacters(in: .whitespaces)
        let lower = f.lowercased()
        var stack: [String]
        if lower.range(of: "courier|che$|mono|fixed|consol|terminal", options: .regularExpression) != nil {
            stack = mono
        } else if lower.range(of: "times|batang|serif|georgia|myungjo|바탕|명조", options: .regularExpression) != nil,
                  !lower.contains("sans") {
            stack = serif
        } else {
            stack = sans
        }
        if koreanAliases.contains(lower) {
            stack.insert(korean, at: 0)
        } else if !generic.contains(lower) {
            stack.insert(f, at: 0)
        }
        stack.append(korean)
        let cascade = [CTFontDescriptorCreateWithNameAndSize(korean as CFString, size)] as CFArray
        for family in stack {
            let attrs: [CFString: Any] = [kCTFontFamilyNameAttribute: family, kCTFontCascadeListAttribute: cascade]
            let desc = CTFontDescriptorCreateWithAttributes(attrs as CFDictionary)
            let font = CTFontCreateWithFontDescriptor(desc, size, nil)
            let got = CTFontCopyFamilyName(font) as String
            if got.caseInsensitiveCompare(family) == .orderedSame { return font }
        }
        return CTFontCreateUIFontForLanguage(.system, size, "ko" as CFString)
            ?? CTFontCreateWithName("Helvetica" as CFString, size, nil)
    }

    private func resolve(_ r: Request) -> Resolved {
        if let hit = fonts[r] { return hit }
        let h = max(1, Int32(abs(Int(r.height))))
        let probe = Self.baseFont(face: r.face, size: Self.measureSize)
        let a = CTFontGetAscent(probe)
        let d = CTFontGetDescent(probe)
        let total = a + d > 0 ? (a + d) / Self.measureSize : 1.2
        let px = CGFloat(h) / total
        var font = Self.baseFont(face: r.face, size: px)
        var synthBold = false
        if r.weight >= HostConstants.fwSemibold {
            if let b = CTFontCreateCopyWithSymbolicTraits(font, px, nil, .traitBold, .traitBold) { font = b } else { synthBold = true }
        }
        if r.italic {
            if let i = CTFontCreateCopyWithSymbolicTraits(font, px, nil, .traitItalic, .traitItalic) {
                font = i
            } else {
                var shear = CGAffineTransform(a: 1, b: 0, c: Self.italicShear, d: 1, tx: 0, ty: 0)
                font = CTFontCreateCopyWithAttributes(font, px, &shear, nil)
            }
        }
        let ascent = min(h, Int32((a / (a + d) * CGFloat(h)).rounded()))
        let avg = max(1, Int32((Self.width(Self.avgSample, font) / CGFloat(Self.avgSample.count)).rounded()))
        var widest = avg
        for s in Self.wideSamples { widest = max(widest, Int32(Self.width(s, font).rounded(.up))) }
        let bold: Int32 = synthBold ? 1 : 0
        let m = Metrics(
            ascent: ascent, descent: h - ascent, internalLeading: max(0, h - Int32(px.rounded())),
            avgCharWidth: avg + bold, maxCharWidth: widest + bold
        )
        let res = Resolved(font: font, metrics: m)
        fonts[r] = res
        return res
    }

    private static func line(_ s: String, _ font: CTFont) -> CTLine {
        let attrs: [CFString: Any] = [kCTFontAttributeName: font, kCTForegroundColorAttributeName: CGColor(gray: 1, alpha: 1)]
        return CTLineCreateWithAttributedString(CFAttributedStringCreate(nil, s as CFString, attrs as CFDictionary))
    }

    private static func width(_ s: String, _ font: CTFont) -> CGFloat {
        CGFloat(CTLineGetTypographicBounds(line(s, font), nil, nil, nil))
    }

    func metrics(_ r: Request) -> Metrics {
        resolve(r).metrics
    }

    /// The packed glyph record (header + alpha), or nil if no installed font can draw the character.
    func glyph(_ r: Request, scalar: UInt32) -> Data? {
        let key = GlyphKey(request: r, scalar: scalar)
        if let hit = glyphs[key] { return hit }
        let g = render(r, scalar: scalar)
        if glyphs.count >= Self.glyphCacheMax { glyphs.removeAll() }
        glyphs[key] = g
        return g
    }

    private func render(_ r: Request, scalar: UInt32) -> Data? {
        guard let u = Unicode.Scalar(scalar) else { return nil }
        let res = resolve(r)
        let text = String(Character(u))
        let ln = Self.line(text, res.font)
        // Core Text falls back to LastResort (a box with the code point) when nothing can draw it.
        let runs = CTLineGetGlyphRuns(ln) as? [CTRun] ?? []
        for run in runs {
            let attrs = CTRunGetAttributes(run) as NSDictionary
            if let f = attrs[kCTFontAttributeName] {
                let name = CTFontCopyPostScriptName(f as! CTFont) as String
                if name == "LastResort" && !u.properties.isWhitespace { return nil }
            }
        }
        let synthBold = r.weight >= HostConstants.fwSemibold
            && !CTFontGetSymbolicTraits(res.font).contains(.traitBold)
        var advance = Int32(CGFloat(CTLineGetTypographicBounds(ln, nil, nil, nil)).rounded())
        let cellH = Int(res.metrics.ascent + res.metrics.descent)
        let pad = Self.glyphPad
        let w = Int(advance) + cellH + 2 * pad + 1
        let h = cellH + 2 * pad
        guard w > 0, h > 0,
              let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
        else { return nil }
        ctx.setFillColor(gray: 0, alpha: 1)
        ctx.fill(CGRect(x: 0, y: 0, width: w, height: h))
        ctx.setAllowsFontSmoothing(false)
        ctx.setShouldSmoothFonts(false)
        ctx.setShouldAntialias(true)
        // Core Graphics is y-up: the baseline sits pad + descent above the bottom edge.
        let baselineY = CGFloat(pad) + CGFloat(res.metrics.descent)
        ctx.textPosition = CGPoint(x: CGFloat(pad), y: baselineY)
        CTLineDraw(ln, ctx)
        if synthBold {
            ctx.textPosition = CGPoint(x: CGFloat(pad) + 1, y: baselineY)
            CTLineDraw(ln, ctx)
            advance += 1
        }
        guard let base = ctx.data?.assumingMemoryBound(to: UInt8.self) else { return nil }
        // Bitmap memory is top-down: row 0 is the top of the image.
        return Self.crop(base, rowBytes: ctx.bytesPerRow, w: w, h: h, origin: pad, advance: advance)
    }

    /// Crops the coverage to its inked bounding box and packs WceGlyphHeader + alpha. left/top are relative to the
    /// cell's top-left, which is at (origin, origin) in the bitmap.
    private static func crop(_ px: UnsafePointer<UInt8>, rowBytes: Int, w: Int, h: Int, origin: Int, advance: Int32) -> Data {
        var x0 = w, y0 = h, x1 = -1, y1 = -1
        for y in 0..<h {
            let row = px + y * rowBytes
            for x in 0..<w where row[x] != 0 {
                x0 = min(x0, x); x1 = max(x1, x)
                y0 = min(y0, y); y1 = max(y1, y)
            }
        }
        var out = Data()
        func put(_ v: Int32) { withUnsafeBytes(of: v.littleEndian) { out.append(contentsOf: $0) } }
        if x1 < 0 {
            for v in [0, 0, 0, 0, advance] { put(v) }
            return out
        }
        let gw = x1 - x0 + 1, gh = y1 - y0 + 1
        out.reserveCapacity(HostConstants.glyphHeaderBytes + gw * gh)
        for v in [Int32(gw), Int32(gh), Int32(x0 - origin), Int32(y0 - origin), advance] { put(v) }
        for y in y0...y1 {
            out.append(UnsafeBufferPointer(start: px + y * rowBytes + x0, count: gw))
        }
        return out
    }
}
