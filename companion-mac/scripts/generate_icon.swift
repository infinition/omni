import AppKit
import CoreGraphics

let outPath = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "omni.png"
let size: CGFloat = 1024

let colorSpace = CGColorSpaceCreateDeviceRGB()
guard let ctx = CGContext(
    data: nil,
    width: Int(size),
    height: Int(size),
    bitsPerComponent: 8,
    bytesPerRow: Int(size) * 4,
    space: colorSpace,
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fatalError("Failed to create CGContext")
}

// macOS squircle background
let rect = CGRect(x: 64, y: 64, width: size - 128, height: size - 128)
let bgPath = CGPath(roundedRect: rect, cornerWidth: 210, cornerHeight: 210, transform: nil)
ctx.addPath(bgPath)
ctx.clip()

let colors = [
    CGColor(red: 0.04, green: 0.08, blue: 0.14, alpha: 1.0),
    CGColor(red: 0.01, green: 0.02, blue: 0.04, alpha: 1.0)
] as CFArray
if let grad = CGGradient(colorsSpace: colorSpace, colors: colors, locations: [0.0, 1.0]) {
    ctx.drawLinearGradient(grad, start: CGPoint(x: 0, y: size), end: CGPoint(x: size, y: 0), options: [])
}

// Outer glowing cyan/mint orbital ring ("Omni")
ctx.setLineWidth(54)
ctx.setStrokeColor(CGColor(red: 0.15, green: 0.85, blue: 0.96, alpha: 0.95))
ctx.addEllipse(in: CGRect(x: 240, y: 240, width: 544, height: 544))
ctx.strokePath()

// Inner subtle purple ring
ctx.setLineWidth(20)
ctx.setStrokeColor(CGColor(red: 0.58, green: 0.38, blue: 0.98, alpha: 0.85))
ctx.addEllipse(in: CGRect(x: 344, y: 344, width: 336, height: 336))
ctx.strokePath()

// Center luminous core dot
ctx.setFillColor(CGColor(red: 0.96, green: 0.99, blue: 1.0, alpha: 1.0))
ctx.fillEllipse(in: CGRect(x: 454, y: 454, width: 116, height: 116))

guard let img = ctx.makeImage() else { fatalError("makeImage failed") }
let rep = NSBitmapImageRep(cgImage: img)
guard let png = rep.representation(using: .png, properties: [:]) else { fatalError("PNG encode failed") }
try png.write(to: URL(fileURLWithPath: outPath))
print("Generated Omni icon at \(outPath)")
