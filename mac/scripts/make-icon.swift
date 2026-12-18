// Draws the app's icon: the seven bars of the mark, one of them amber, on a dark tile.
//   swift mac/scripts/make-icon.swift mac/Resources     (writes AppIcon.icns there)
// The bars are the same heights as in the wordmark (docs/images).
import AppKit

let out = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ".")
let teal = NSColor(srgbRed: 0x33 / 255, green: 0xCD / 255, blue: 0xC5 / 255, alpha: 1)
let amber = NSColor(srgbRed: 0xFF / 255, green: 0xCA / 255, blue: 0x4F / 255, alpha: 1)
let heights: [CGFloat] = [84, 132, 198, 258, 300, 222, 108]

func draw(_ side: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = CGFloat(side) / 1024
    // The tile: Apple's grid puts an 824 point square in a 1024 point picture.
    let tile = NSRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s)
    let shape = NSBezierPath(roundedRect: tile, xRadius: 186 * s, yRadius: 186 * s)
    NSGradient(starting: NSColor(srgbRed: 0.09, green: 0.11, blue: 0.14, alpha: 1), ending: NSColor(srgbRed: 0.02, green: 0.025, blue: 0.035, alpha: 1))!.draw(in: shape, angle: -90)
    NSColor(white: 1, alpha: 0.08).setStroke()
    let edge = NSBezierPath(roundedRect: tile.insetBy(dx: 1.5 * s, dy: 1.5 * s), xRadius: 185 * s, yRadius: 185 * s)
    edge.lineWidth = 3 * s
    edge.stroke()
    // The bars, standing on one line, centred in the tile.
    let width: CGFloat = 50, pitch: CGFloat = 88, tallest: CGFloat = 400
    let total = pitch * 6 + width
    let left = (1024 - total) / 2, base = (1024 - tallest) / 2
    for (i, h) in heights.enumerated() {
        let height = max(width, h / 300 * tallest)
        let bar = NSRect(x: (left + CGFloat(i) * pitch) * s, y: base * s, width: width * s, height: height * s)
        (i == 4 ? amber : teal).setFill()
        NSBezierPath(roundedRect: bar, xRadius: width / 2 * s, yRadius: width / 2 * s).fill()
    }
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let set = out.appendingPathComponent("AppIcon.iconset")
try? FileManager.default.removeItem(at: set)
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for (points, scale) in [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
    let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
    try draw(points * scale).write(to: set.appendingPathComponent(name))
}
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", set.path, "-o", out.appendingPathComponent("AppIcon.icns").path]
try tool.run()
tool.waitUntilExit()
guard tool.terminationStatus == 0 else { fatalError("iconutil failed") }
try? FileManager.default.removeItem(at: set)
