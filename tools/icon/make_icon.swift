// Draws the Containerize app icon with Core Graphics and writes a macOS
// .iconset (every size Finder and the Dock use).
//
//   swift tools/icon/make_icon.swift <output.iconset> [preview.png]
//
// Layout follows Apple's macOS icon grid: a 1024 canvas with an 824 pt body
// (100 pt margin), a superellipse outline like Apple's continuous corners,
// and a soft shadow under the body.

import AppKit
import CoreGraphics

let canvas: CGFloat = 1024
let bodyRect = CGRect(x: 100, y: 100, width: 824, height: 824)

func rgb(_ hex: UInt32, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: alpha)
}

/// A superellipse (|x|^n + |y|^n = 1), close to Apple's icon shape.
func squircle(in rect: CGRect, n: CGFloat = 5) -> CGPath {
    let path = CGMutablePath()
    let (cx, cy) = (rect.midX, rect.midY)
    let (a, b) = (rect.width / 2, rect.height / 2)
    let steps = 720
    for i in 0...steps {
        let t = CGFloat(i) / CGFloat(steps) * 2 * .pi
        let (c, s) = (cos(t), sin(t))
        let x = cx + a * (c >= 0 ? 1 : -1) * pow(abs(c), 2 / n)
        let y = cy + b * (s >= 0 ? 1 : -1) * pow(abs(s), 2 / n)
        if i == 0 { path.move(to: CGPoint(x: x, y: y)) } else { path.addLine(to: CGPoint(x: x, y: y)) }
    }
    path.closeSubpath()
    return path
}

func polygon(_ points: [CGPoint]) -> CGPath {
    let path = CGMutablePath()
    path.addLines(between: points)
    path.closeSubpath()
    return path
}

func fillGradient(_ ctx: CGContext, _ path: CGPath, _ colors: [CGColor], from: CGPoint, to: CGPoint) {
    ctx.saveGState()
    ctx.addPath(path)
    ctx.clip()
    let gradient = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB), colors: colors as CFArray, locations: nil)!
    ctx.drawLinearGradient(gradient, start: from, end: to, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    ctx.restoreGState()
}

func lerp(_ a: CGPoint, _ b: CGPoint, _ t: CGFloat) -> CGPoint {
    CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t)
}

/// Draws the icon in 1024-pt space (Core Graphics: y grows upward).
func drawIcon(_ ctx: CGContext, detail: Bool) {
    let body = squircle(in: bodyRect)

    // Shadow under the body.
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: rgb(0x000000, 0.30))
    ctx.addPath(body)
    ctx.setFillColor(rgb(0x2b63e6))
    ctx.fillPath()
    ctx.restoreGState()

    // Body: a deep blue gradient with a soft glow from the top.
    fillGradient(ctx, body, [rgb(0x5fb0ff), rgb(0x2f6df0), rgb(0x1d43c9)],
                 from: CGPoint(x: 512, y: 924), to: CGPoint(x: 512, y: 100))
    ctx.saveGState()
    ctx.addPath(body)
    ctx.clip()
    let glow = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
                          colors: [rgb(0xffffff, 0.28), rgb(0xffffff, 0)] as CFArray, locations: nil)!
    ctx.drawRadialGradient(glow, startCenter: CGPoint(x: 512, y: 980), startRadius: 0,
                           endCenter: CGPoint(x: 512, y: 980), endRadius: 620, options: [])
    // Rim light along the inside edge.
    ctx.addPath(body)
    ctx.setStrokeColor(rgb(0xffffff, 0.22))
    ctx.setLineWidth(4)
    ctx.strokePath()
    ctx.restoreGState()

    // The container: an isometric box.
    // Sized and placed so the whole box sits at the optical center
    // (a touch above the true center).
    let (hw, rise, height): (CGFloat, CGFloat, CGFloat) = (218, 126, 244)
    let extent = rise * 2 + height
    let c = CGPoint(x: 512, y: 528 - extent / 2 + height / 2)  // center of the front edge
    let top = CGPoint(x: c.x, y: c.y + height / 2 + rise * 2)
    let left = CGPoint(x: c.x - hw, y: c.y + height / 2 + rise)
    let right = CGPoint(x: c.x + hw, y: c.y + height / 2 + rise)
    let front = CGPoint(x: c.x, y: c.y + height / 2)
    let down = { (p: CGPoint) in CGPoint(x: p.x, y: p.y - height) }
    let (leftB, rightB, frontB) = (down(left), down(right), down(front))

    // Its shadow on the body.
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -6), blur: 46, color: rgb(0x0b1f66, 0.55))
    ctx.addPath(polygon([leftB, frontB, rightB, CGPoint(x: c.x, y: frontB.y + rise * 0.6)]))
    ctx.setFillColor(rgb(0x0b1f66, 0.35))
    ctx.fillPath()
    ctx.restoreGState()

    let topFace = polygon([top, right, front, left])
    let leftFace = polygon([left, front, frontB, leftB])
    let rightFace = polygon([front, right, rightB, frontB])
    fillGradient(ctx, leftFace, [rgb(0xeef4ff), rgb(0xc9dafc)], from: left, to: frontB)
    fillGradient(ctx, rightFace, [rgb(0xa4bcf3), rgb(0x7393e0)], from: front, to: rightB)
    fillGradient(ctx, topFace, [rgb(0xffffff), rgb(0xe6efff)], from: top, to: front)

    // Corrugated sides, like a shipping container.
    if detail {
        let ribs = 4
        for (a, b, groove, shine) in [
            (left, front, rgb(0x9fb8ea, 0.75), rgb(0xffffff, 0.85)),
            (front, right, rgb(0x6f8fd8, 0.75), rgb(0xd7e3ff, 0.55)),
        ] {
            for i in 1...ribs {
                let t = CGFloat(i) / CGFloat(ribs + 1)
                let p = lerp(a, b, t)
                let inset: CGFloat = 30
                let start = CGPoint(x: p.x, y: p.y - inset)
                let end = CGPoint(x: p.x, y: p.y - height + inset)
                ctx.setLineCap(.round)
                ctx.setLineWidth(10)
                ctx.setStrokeColor(groove)
                ctx.move(to: start); ctx.addLine(to: end); ctx.strokePath()
                ctx.setLineWidth(4)
                ctx.setStrokeColor(shine)
                ctx.move(to: CGPoint(x: start.x - 7, y: start.y)); ctx.addLine(to: CGPoint(x: end.x - 7, y: end.y))
                ctx.strokePath()
            }
        }
    }

    // Crisp edges: a highlight along the top, a soft line down the front.
    ctx.setLineJoin(.round)
    ctx.setLineCap(.butt)
    ctx.setLineWidth(5)
    ctx.setStrokeColor(rgb(0xffffff, 0.9))
    ctx.move(to: left); ctx.addLine(to: front); ctx.addLine(to: right); ctx.strokePath()
    ctx.setLineWidth(3)
    ctx.setStrokeColor(rgb(0x5d7fd0, 0.35))
    ctx.move(to: front); ctx.addLine(to: frontB); ctx.strokePath()
}

func render(size: Int) -> Data {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.interpolationQuality = .high
    ctx.setShouldAntialias(true)
    let scale = CGFloat(size) / canvas
    ctx.scaleBy(x: scale, y: scale)
    drawIcon(ctx, detail: size >= 64)
    let image = ctx.makeImage()!
    let rep = NSBitmapImageRep(cgImage: image)
    return rep.representation(using: .png, properties: [:])!
}

let args = CommandLine.arguments
guard args.count >= 2 else {
    print("usage: swift make_icon.swift <output.iconset> [preview.png]")
    exit(1)
}
let iconset = URL(fileURLWithPath: args[1])
try? FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    try! render(size: base).write(to: iconset.appendingPathComponent("icon_\(base)x\(base).png"))
    try! render(size: base * 2).write(to: iconset.appendingPathComponent("icon_\(base)x\(base)@2x.png"))
}
if args.count >= 3 {
    try! render(size: 1024).write(to: URL(fileURLWithPath: args[2]))
}
print("wrote \(iconset.path)")
