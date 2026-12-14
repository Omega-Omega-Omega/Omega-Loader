// Expand these two strokes into closed vector contours. The macOS and
// iOS compatibility renderer fills certain open cubic strokes as areas.
import Foundation
import CoreGraphics

extension CGMutablePath {
    func move(_ x: CGFloat,_ y: CGFloat) { move(to: .init(x:x, y:y)) }
    func line(_ x: CGFloat,_ y: CGFloat) { addLine(to: .init(x:x, y:y)) }
    func quad(_ x1: CGFloat,_ y1: CGFloat,_ x: CGFloat,_ y: CGFloat) {
        addQuadCurve(to: .init(x:x, y:y), control: .init(x:x1,y:y1))
    }
    func cubic(_ x1: CGFloat,_ y1: CGFloat,_ x2: CGFloat,_ y2: CGFloat,_ x: CGFloat,_ y: CGFloat) {
        addCurve(to: .init(x:x,y:y), control1: .init(x:x1,y:y1), control2: .init(x:x2,y:y2))
    }
}

extension CGPath {
    func svg() -> String {
        var output = ""
        applyWithBlock { element in
            let e = element.pointee
            func xy(_ i: Int) -> String {
                let p = e.points[i]
                return String(format:"%.3f %.3f", Double(p.x), Double(p.y))
            }
            switch e.type {
            case .moveToPoint: output += "M" + xy(0)
            case .addLineToPoint: output += "L" + xy(0)
            case .addQuadCurveToPoint: output += "Q" + xy(0) + " " + xy(1)
            case .addCurveToPoint: output += "C" + xy(0) + " " + xy(1) + " " + xy(2)
            case .closeSubpath: output += "Z"
            @unknown default: fatalError("Unknown Core Graphics path command")
            }
        }
        return output
    }

    func outline(_ width: CGFloat) -> String {
        copy(strokingWithWidth: width, lineCap: .round, lineJoin: .round, miterLimit: 4).svg()
    }
}

let lip = CGMutablePath()
lip.move(0,700)
lip.cubic(201,684,369,656,501,576)
lip.cubic(679,471,802,233,848,0)

let omega = CGMutablePath()
omega.move(166,756)
omega.line(304,756)
omega.cubic(236,691,192,611,192,510)
omega.addArc(center: .init(x:512,y:510), radius:320, startAngle:.pi, endAngle:2 * .pi, clockwise:false)
omega.cubic(832,611,788,691,720,756)
omega.line(858,756)
omega.quad(868,756,868,766)
omega.line(868,824)
omega.quad(868,834,858,834)
omega.line(600,834)
omega.quad(590,834,590,824)
omega.line(590,736)
omega.cubic(590,729,594,724,602,721)
omega.cubic(683,688,738,607,738,510)
omega.addArc(center: .init(x:512,y:510), radius:226, startAngle:0, endAngle: -.pi, clockwise:true)
omega.cubic(286,607,341,688,422,721)
omega.cubic(430,724,434,729,434,736)
omega.line(434,824)
omega.quad(434,834,424,834)
omega.line(166,834)
omega.quad(156,834,156,824)
omega.line(156,766)
omega.quad(156,756,166,756)
omega.closeSubpath()

let paths = ["fold":lip.outline(7), "omega":omega.outline(19), "fill":omega.svg(), "seam":lip.svg()]
FileHandle.standardOutput.write(try JSONEncoder().encode(paths))
