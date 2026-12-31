// Draws the app icon. Regenerate wikirs.icns with:
//   swift assets/macos/icon.swift /tmp/wikirs.iconset
//   iconutil -c icns /tmp/wikirs.iconset -o assets/macos/wikirs.icns
import AppKit

let out = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)

func draw(_ pixels: Int) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let scale = CGFloat(pixels) / 1024
    NSGraphicsContext.current!.cgContext.scaleBy(x: scale, y: scale)
    // Apple's icon grid: an 824pt rounded square centred in 1024pt.
    let tile = NSBezierPath(
        roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 185, yRadius: 185)
    NSGradient(
        starting: NSColor(srgbRed: 0.93, green: 0.45, blue: 0.24, alpha: 1),
        ending: NSColor(srgbRed: 0.62, green: 0.20, blue: 0.12, alpha: 1))!.draw(in: tile, angle: -90)
    // `[[w]]`: a wiki Link.
    let text = NSMutableAttributedString()
    func add(_ s: String, _ alpha: CGFloat) {
        text.append(NSAttributedString(string: s, attributes: [
            .font: NSFont.monospacedSystemFont(ofSize: 250, weight: .bold),
            .foregroundColor: NSColor.white.withAlphaComponent(alpha),
            .kern: -14,
        ]))
    }
    add("[[", 0.65); add("w", 1); add("]]", 0.65)
    let size = text.size()
    text.draw(at: NSPoint(x: 512 - (size.width - 14) / 2, y: 520 - size.height / 2))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

for points in [16, 32, 128, 256, 512] {
    try draw(points).write(to: out.appendingPathComponent("icon_\(points)x\(points).png"))
    try draw(points * 2).write(to: out.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}
