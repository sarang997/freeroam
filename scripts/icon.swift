// Render the app mark from vector shapes into a standard macOS icon set.
import AppKit
let url = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
for n in [16,32,128,256,512] {
    for ratio in [1,2] {
        let s = n * ratio
        let img = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: s, pixelsHigh: s,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: img)!
        let g = NSGraphicsContext.current!.cgContext
        let k = CGFloat(s)/1024
        g.scaleBy(x:k,y:k)
        func tint(_ rgb:Int) -> CGColor {
            CGColor(red:CGFloat(rgb>>16)/255,green:CGFloat((rgb>>8)&255)/255,blue:CGFloat(rgb&255)/255,alpha:1)
        }
        let box = CGRect(x:84,y:84,width:856,height:856)
        g.addPath(CGPath(roundedRect:box,cornerWidth:192,cornerHeight:192,transform:nil))
        g.clip()
        g.drawLinearGradient(CGGradient(colorsSpace:CGColorSpaceCreateDeviceRGB(),colors:[tint(0x102736),tint(0x388888)] as CFArray,locations:nil)!,start:CGPoint(x:500,y:940),end:CGPoint(x:500,y:320),options:[.drawsAfterEndLocation])
        g.setFillColor(tint(0xFFB855))
        g.fillEllipse(in:CGRect(x:491,y:482,width:286,height:286))
        func poly(_ color:Int,_ p:[(Int,Int)]) {
            g.setFillColor(tint(color))
            g.addLines(between:p.map{CGPoint(x:$0.0,y:$0.1)})
            g.closePath()
            g.fillPath()
        }
        poly(0x428F8B,[(60,470),(230,604),(400,475),(714,715),(965,425),(965,70),(60,70)])
        poly(0xA8DDCD,[(617,640),(714,715),(840,570),(731,643),(712,619),(695,651)])
        poly(0x235658,[(40,340),(430,752),(817,295),(975,250),(975,60),(40,60)])
        poly(0x112F39,[(430,752),(481,510),(520,428),(501,303),(906,175)])
        poly(0xF8F4D6,[(258,569),(430,752),(610,541),(463,632),(433,591),(393,649),(366,605),(343,613)])
        poly(0x0D242E,[(30,465),(158,424),(532,286),(770,395),(970,520),(970,65),(30,65)])
        g.move(to:CGPoint(x:208,y:57))
        g.addCurve(to:CGPoint(x:615,y:236),control1:CGPoint(x:201,y:229),control2:CGPoint(x:520,y:189))
        g.addCurve(to:CGPoint(x:595,y:352),control1:CGPoint(x:771,y:305),control2:CGPoint(x:416,y:304))
        g.addCurve(to:CGPoint(x:740,y:201),control1:CGPoint(x:518,y:313),control2:CGPoint(x:933,y:322))
        g.addCurve(to:CGPoint(x:449,y:52),control1:CGPoint(x:653,y:147),control2:CGPoint(x:458,y:192))
        g.closePath()
        g.setFillColor(tint(0xFFC16D));g.fillPath()
        NSGraphicsContext.restoreGraphicsState()
        let name="icon_\(n)x\(n)"+(ratio==1 ? "" : "@2x")+".png"
        try img.representation(using:.png,properties:[:])!.write(to:url.appendingPathComponent(name))
    }
}
