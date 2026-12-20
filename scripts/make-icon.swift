// Draws the Gnomac app icon (original artwork: a desktop window with a dock, on a deep blue squircle).
// swift scripts/make-icon.swift assets/AppIcon.iconset && iconutil -c icns assets/AppIcon.iconset -o assets/AppIcon.icns
import AppKit
let out = CommandLine.arguments[1]
try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
func draw(_ px: Int) -> Data {
    let s = CGFloat(px)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4,
                               hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let inset = s * 0.1, body = NSRect(x: inset, y: inset, width: s - 2 * inset, height: s - 2 * inset)
    // shadow + squircle
    let sh = NSShadow(); sh.shadowBlurRadius = s * 0.03; sh.shadowOffset = NSSize(width: 0, height: -s * 0.012)
    sh.shadowColor = NSColor.black.withAlphaComponent(0.35); sh.set()
    let sq = NSBezierPath(roundedRect: body, xRadius: s * 0.18, yRadius: s * 0.18)
    NSGradient(colors: [NSColor(red: 0.13, green: 0.36, blue: 0.85, alpha: 1), NSColor(red: 0.05, green: 0.12, blue: 0.38, alpha: 1)])!
        .draw(in: sq, angle: -90)
    NSShadow().set()
    // window
    let w = NSRect(x: body.minX + body.width * 0.14, y: body.minY + body.height * 0.2, width: body.width * 0.72, height: body.height * 0.58)
    let win = NSBezierPath(roundedRect: w, xRadius: s * 0.04, yRadius: s * 0.04)
    NSColor(white: 0.12, alpha: 1).setFill(); win.fill()
    NSColor(white: 1, alpha: 0.18).setStroke(); win.lineWidth = s * 0.006; win.stroke()
    // top bar
    let bar = NSRect(x: w.minX, y: w.maxY - w.height * 0.12, width: w.width, height: w.height * 0.12)
    NSColor(white: 0.03, alpha: 1).setFill(); NSBezierPath(roundedRect: bar, xRadius: s * 0.04, yRadius: s * 0.04).fill()
    NSColor.white.setFill()
    NSBezierPath(roundedRect: NSRect(x: w.midX - w.width * 0.08, y: bar.midY - bar.height * 0.18, width: w.width * 0.16, height: bar.height * 0.36),
                 xRadius: s * 0.01, yRadius: s * 0.01).fill()
    // activities pill
    NSColor(white: 1, alpha: 0.85).setFill()
    NSBezierPath(roundedRect: NSRect(x: w.minX + w.width * 0.04, y: bar.midY - bar.height * 0.2, width: w.width * 0.09, height: bar.height * 0.4),
                 xRadius: bar.height * 0.2, yRadius: bar.height * 0.2).fill()
    // dock with three app dots
    let dock = NSRect(x: w.midX - w.width * 0.24, y: w.minY + w.height * 0.08, width: w.width * 0.48, height: w.height * 0.2)
    NSColor(white: 0.25, alpha: 1).setFill(); NSBezierPath(roundedRect: dock, xRadius: dock.height * 0.35, yRadius: dock.height * 0.35).fill()
    let colors = [NSColor.systemOrange, NSColor.systemGreen, NSColor.systemTeal]
    for (i, c) in colors.enumerated() {
        let d = dock.height * 0.6, x = dock.minX + dock.width * (0.2 + 0.3 * CGFloat(i)) - d / 2
        c.setFill(); NSBezierPath(roundedRect: NSRect(x: x, y: dock.midY - d / 2, width: d, height: d), xRadius: d * 0.25, yRadius: d * 0.25).fill()
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}
for (name, px) in [("16x16", 16), ("16x16@2x", 32), ("32x32", 32), ("32x32@2x", 64), ("128x128", 128), ("128x128@2x", 256),
                   ("256x256", 256), ("256x256@2x", 512), ("512x512", 512), ("512x512@2x", 1024)] {
    try! draw(px).write(to: URL(fileURLWithPath: "\(out)/icon_\(name).png"))
}
