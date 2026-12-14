// Presentation sheets use the native Icon Composer renders unchanged.
import AppKit

let input  = URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
let output = URL(fileURLWithPath:CommandLine.arguments[2],isDirectory:true)
let names = ["Omega Store","Omega Loader"]
let apps  = ["OmegaStore","OmegaLoader"]
let ink   = NSColor(srgbRed:0.09,green:0.11,blue:0.15,alpha:1)
let slate = NSColor(srgbRed:0.325,green:0.35,blue:0.40,alpha:1)
let paper = NSColor(srgbRed:0.953,green:0.96,blue:0.975,alpha:1)

func artboard(_ name: String, width: Int, height: Int, draw: () -> Void) throws {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:width,pixelsHigh:height,bitsPerSample:8,
                                  samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:bitmap)
    NSGraphicsContext.current?.imageInterpolation = .high
    draw()
    NSGraphicsContext.restoreGraphicsState()
    try bitmap.representation(using:.png,properties:[:])!.write(to: output.appendingPathComponent(name+".png"))
}

func label(_ text: String, center: CGFloat, y: CGFloat, size: CGFloat, weight: NSFont.Weight, color: NSColor) {
    let string = NSAttributedString(string:text,attributes:[
        .font: NSFont.systemFont(ofSize:size,weight:weight),
        .foregroundColor: color,
        .kern: size >= 40 ? -1.2 : -0.2
    ])
    string.draw(at:NSPoint(x:round(center-string.size().width/2),y:y))
}

func icon(_ index:Int, style:String, center:CGFloat, y:CGFloat, side:CGFloat, shadow:Bool = false) {
    let url = input.appendingPathComponent(apps[index]+"-"+style+".png")
    let image = NSImage(contentsOf:url)!
    NSGraphicsContext.saveGraphicsState()
    if shadow {
        let shade = NSShadow()
        shade.shadowOffset = NSSize(width:0,height: -15)
        shade.shadowBlurRadius = 32
        shade.shadowColor = NSColor(srgbRed:0.055,green:0.18,blue:0.42,alpha:0.2)
        shade.set()
    }
    image.draw(in:NSRect(x:center-side/2,y:y,width:side,height:side),from:.zero,operation:.sourceOver,fraction:1)
    NSGraphicsContext.restoreGraphicsState()
}

try artboard("Omega Icons",width:1600,height:900) {
    let base = NSRect(x:0,y:0,width:1600,height:900)
    NSGradient(starting:paper,ending:.white)?.draw(in:base,angle:90)
    for i in 0..<2 {
        let x = [480.0,1120.0][i]
        icon(i,style:"Default",center:x,y:266,side:514,shadow:true)
        label(names[i],center:x,y:146,size:53,weight:.semibold,color:ink)
        label(["iPhone and iPad","Mac"][i],center:x,y:98,size:30,weight:.regular,color:slate)
    }
}

try artboard("Appearances",width:1728,height:1016) {
    for dark in [false,true] {
        let y: CGFloat = dark ? 0 : 508
        let rect = NSRect(x:0,y:y,width:1728,height:508)
        if dark { NSColor(srgbRed:0.075,green:0.085,blue:0.11,alpha:1).setFill() }
        else { paper.setFill() }
        rect.fill()
        let text: NSColor = dark ? .white : ink
        let secondary: NSColor = dark ? .init(white:0.78,alpha:1) : slate
        let styles = dark ? ["Dark","ClearDark","TintedDark"] : ["Default","ClearLight","TintedLight"]
        for i in 0..<2 {
            let x = [454.0,1274.0][i]
            label(names[i],center:x,y:y+382,size:43,weight:.semibold,color:text)
            for variant in 0..<3 {
                let center = x+CGFloat(variant-1)*252
                icon(i,style:styles[variant],center:center,y:y+125,side:202)
                label([dark ? "Dark" : "Default","Clear","Tinted"][variant],center:center,y:y+60,
                      size:27,weight:.medium,color:secondary)
            }
        }
    }
}

try artboard("Full Faces/Artwork and Fold",width:1680,height:754) {
    NSGradient(starting:paper,ending:.white)?.draw(in:.init(x:0,y:0,width:1680,height:754),angle:90)
    for i in 0..<2 {
        let x = [450.0,1230.0][i]
        label(names[i],center:x,y:595,size:47,weight:.semibold,color:ink)
        icon(i,style:"Face",center:x-184,y:194,side:322,shadow:true)
        icon(i,style:"Default",center:x+184,y:194,side:322,shadow:true)
        label("Full artwork",center:x-184,y:106,size:29,weight:.medium,color:slate)
        label("With fold",center:x+184,y:106,size:29,weight:.medium,color:slate)
    }
}
