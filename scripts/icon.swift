// Draws the app icon: a small galaxy of stars and faint lines on the night ground.
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon.png"
let size = 1024
let space = CGColorSpace(name: CGColorSpace.sRGB)!
let c = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
func colour(_ hex: Int, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255,
            blue: CGFloat(hex & 255) / 255, alpha: a)
}
func glow(_ p: CGPoint, _ radius: CGFloat, _ hex: Int, _ a: CGFloat) {
    let g = CGGradient(colorsSpace: space, colors: [colour(hex, a), colour(hex, a * 0.3), colour(hex, 0)] as CFArray,
                       locations: [0, 0.35, 1])!
    c.drawRadialGradient(g, startCenter: p, startRadius: 0, endCenter: p, endRadius: radius, options: [])
}

let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
c.addPath(CGPath(roundedRect: tile, cornerWidth: 186, cornerHeight: 186, transform: nil))
c.clip()
c.setFillColor(colour(0x05070d))
c.fill(tile)
glow(CGPoint(x: 420, y: 600), 520, 0x2b2f7a, 0.55)
glow(CGPoint(x: 700, y: 340), 440, 0x4a2a70, 0.4)

var seed: UInt64 = 7
func random() -> CGFloat {
    seed = seed &* 6364136223846793005 &+ 1442695040888963407
    return CGFloat(seed >> 33) / CGFloat(1 << 31)
}
for _ in 0..<150 {
    let p = CGPoint(x: 100 + random() * 824, y: 100 + random() * 824)
    glow(p, 3 + random() * 5, 0xc4d5ff, 0.2 + random() * 0.35)
}
let centre = CGPoint(x: 512, y: 512)
let stars: [(CGFloat, CGFloat, Int, CGFloat)] = [
    (300, 640, 0xc4d5ff, 20), (690, 720, 0x74d3c4, 24), (760, 500, 0xffb08a, 26), (640, 290, 0xa793ff, 22),
    (340, 320, 0x9fd67a, 18), (240, 470, 0xc4d5ff, 14), (500, 770, 0xffb08a, 14), (810, 640, 0xc4d5ff, 12),
    (470, 250, 0x74d3c4, 14),
]
c.setLineWidth(4)
for (x, y, hex, _) in stars {
    c.setStrokeColor(colour(hex, 0.38))
    c.move(to: centre)
    c.addLine(to: CGPoint(x: x, y: y))
    c.strokePath()
}
c.setStrokeColor(colour(0xc4d5ff, 0.2))
for (a, b) in [(0, 5), (1, 6), (2, 7), (3, 8), (8, 4)] {
    c.move(to: CGPoint(x: stars[a].0, y: stars[a].1))
    c.addLine(to: CGPoint(x: stars[b].0, y: stars[b].1))
    c.strokePath()
}
for (x, y, hex, r) in stars {
    glow(CGPoint(x: x, y: y), r * 3.6, hex, 0.85)
    c.setFillColor(colour(hex))
    c.fillEllipse(in: CGRect(x: x - r, y: y - r, width: r * 2, height: r * 2))
}
glow(centre, 250, 0xffd8a1, 0.8)
c.setFillColor(colour(0xfff1dc))
c.fillEllipse(in: CGRect(x: 512 - 54, y: 512 - 54, width: 108, height: 108))

let png = NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
try! png.write(to: URL(fileURLWithPath: out))
