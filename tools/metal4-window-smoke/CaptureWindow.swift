import AppKit
import CoreGraphics

let title = CommandLine.arguments[1]
let path = CommandLine.arguments[2]
guard let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]],
      let window = windows.first(where: { ($0[kCGWindowName as String] as? String) == title }),
      let number = window[kCGWindowNumber as String] as? Int else {
    fputs("target window not found: \(title)\n", stderr)
    exit(2)
}
let capture = Process()
capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
capture.arguments = ["-x", "-l", String(number), path]
try capture.run()
capture.waitUntilExit()
guard capture.terminationStatus == 0,
      let image = NSImage(contentsOfFile: path),
      let bitmap = NSBitmapImageRep(data: image.tiffRepresentation!) else {
    fputs("window capture failed, status=\(capture.terminationStatus)\n", stderr)
    exit(3)
}
var matches = 0
for y in stride(from: 0, to: bitmap.pixelsHigh, by: 3) {
    for x in stride(from: 0, to: bitmap.pixelsWide, by: 3) {
        guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) else { continue }
        let r = Int((color.redComponent * 255).rounded())
        let g = Int((color.greenComponent * 255).rounded())
        let b = Int((color.blueComponent * 255).rounded())
        // The captured window is color-managed by WindowServer; the encoded
        // screen RGB values differ from the linear clear-color components.
        if g > 120 && g - r > 40 && g - b > 10 && r < 160 && b < 190 {
            matches += 1
        }
    }
}
print("window id=\(number) image=\(bitmap.pixelsWide)x\(bitmap.pixelsHigh) matching pixels=\(matches)")
