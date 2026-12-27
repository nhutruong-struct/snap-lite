// Draws the SnapLite icon for macOS and writes it to SnapLite.icns beside this file:
//
//     swift tools/macos/make-icon.swift
//
// The same viewfinder as in tools/make-icon.ps1, in the shape that macOS has for icons: 824 of 1024 pixels, with a shadow around it.
import AppKit
import SwiftUI

let folder = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let set = FileManager.default.temporaryDirectory.appendingPathComponent("SnapLite.iconset")

func color(_ r: Double, _ g: Double, _ b: Double) -> CGColor { CGColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: 1) }

func draw(_ size: Int) -> CGImage {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let g = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let all = Double(size) / 1024
    // From here on as on paper: from the top, in the units of the design, 32 of them for the shape.
    g.scaleBy(x: all, y: all)
    g.translateBy(x: 0, y: 1024)
    g.scaleBy(x: 1, y: -1)
    let shape = RoundedRectangle(cornerRadius: 185.4, style: .continuous).path(in: CGRect(x: 100, y: 100, width: 824, height: 824)).cgPath
    g.saveGState()
    g.setShadow(offset: CGSize(width: 0, height: -10 * all), blur: 24 * all, color: CGColor(gray: 0, alpha: 0.3))
    g.addPath(shape)
    g.setFillColor(color(18, 141, 167))
    g.fillPath()
    g.restoreGState()
    g.addPath(shape)
    g.clip()
    let gradient = CGGradient(colorsSpace: space, colors: [color(20, 184, 166), color(15, 98, 168)] as CFArray, locations: nil)!
    g.drawLinearGradient(gradient, start: CGPoint(x: 100, y: 100), end: CGPoint(x: 924, y: 924), options: [])
    g.translateBy(x: 100, y: 100)
    g.scaleBy(x: 824 / 32, y: 824 / 32)
    g.setStrokeColor(.white)
    g.setFillColor(.white)
    // Thin lines would be lost in the small ones.
    g.setLineWidth(max(2.8, 1.6 / (all * 824 / 32)))
    g.setLineCap(.round)
    g.setLineJoin(.round)
    for (x, y, dx, dy) in [(7.0, 7.0, 5.5, 5.5), (25, 7, -5.5, 5.5), (25, 25, -5.5, -5.5), (7, 25, 5.5, -5.5)] {
        g.addLines(between: [CGPoint(x: x + dx, y: y), CGPoint(x: x, y: y), CGPoint(x: x, y: y + dy)])
        g.strokePath()
    }
    g.fillEllipse(in: CGRect(x: 16 - 3.6, y: 16 - 3.6, width: 7.2, height: 7.2))
    return g.makeImage()!
}

try? FileManager.default.removeItem(at: set)
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        let png = NSBitmapImageRep(cgImage: draw(points * scale)).representation(using: .png, properties: [:])!
        try png.write(to: set.appendingPathComponent(name))
    }
}
let make = Process()
make.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
make.arguments = ["--convert", "icns", "--output", folder.appendingPathComponent("SnapLite.icns").path, set.path]
try make.run()
make.waitUntilExit()
try FileManager.default.removeItem(at: set)
exit(make.terminationStatus)
