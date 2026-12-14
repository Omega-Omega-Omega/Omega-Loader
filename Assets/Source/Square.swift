import Foundation
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers

// Crop the gutter outside the design and explicitly write RGB PNG files.
let dir = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let destination = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
for app in ["OmegaStore", "OmegaLoader"] {
    for style in ["Default","Dark"] {
        let source = dir.appendingPathComponent("\(app)-\(style).png")
        let output = destination.appendingPathComponent(app + (style == "Dark" ? "-Dark" : "") + ".png")
        guard let provider = CGImageSourceCreateWithURL(source as CFURL,nil),
              let image = CGImageSourceCreateImageAtIndex(provider,0,nil),
              image.width == 1280, image.height == 1280,
              let crop = image.cropping(to: .init(x:128,y:128,width:1024,height:1024)),
              let rgb = CGColorSpace(name:CGColorSpace.sRGB),
              let context = CGContext(data:nil, width:1024, height:1024, bitsPerComponent:8, bytesPerRow:0,
                                      space:rgb, bitmapInfo:CGImageAlphaInfo.noneSkipLast.rawValue),
              let writer = CGImageDestinationCreateWithURL(output as CFURL,UTType.png.identifier as CFString,1,nil)
        else { fatalError("Expected an Icon Composer export at " + source.path) }
        context.draw(crop, in:.init(x:0,y:0,width:1024,height:1024))
        CGImageDestinationAddImage(writer, context.makeImage()!, nil)
        precondition(CGImageDestinationFinalize(writer))
    }
}
