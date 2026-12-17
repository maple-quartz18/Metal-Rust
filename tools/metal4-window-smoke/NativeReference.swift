import AppKit
import Metal
import QuartzCore

final class Reference: NSObject, NSApplicationDelegate {
    let device = MTLCreateSystemDefaultDevice()!
    var window: NSWindow!
    var layer: CAMetalLayer!
    var queue: MTLCommandQueue!
    var count = 0
    var presentedCount = 0
    var lastPresentedTime: CFTimeInterval = 0
    var drawableID: Int = 0
    var nonzeroPresentedTimes = 0
    let useTransactionPresentation = CommandLine.arguments.contains("--transaction")
    let useDrawablePresentAtTime = CommandLine.arguments.contains("--present-at-time")
    let useDirectDrawablePresent = CommandLine.arguments.contains("--drawable-present")
    let useMetal4 = CommandLine.arguments.contains("--metal4")
    let displaySyncOverride: Bool? = CommandLine.arguments.contains("--display-sync-on") ? true
        : CommandLine.arguments.contains("--display-sync-off") ? false : nil
    let oneShot = CommandLine.arguments.contains("--single-frame")
    func applicationDidFinishLaunching(_ notification: Notification) {
        queue = device.makeCommandQueue()!
        window = NSWindow(contentRect: NSRect(x: 200, y: 200, width: 128, height: 128), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.title = "Metal native presentation control"
        window.setFrameOrigin(NSPoint(x: 200, y: 200))
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 128, height: 128))
        layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.presentsWithTransaction = useTransactionPresentation
        if let displaySyncOverride { layer.displaySyncEnabled = displaySyncOverride }
        view.wantsLayer = true
        layer.frame = view.bounds
        layer.drawableSize = CGSize(width: 128, height: 128)
        view.layer = layer
        window.contentView = view
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        window.orderFrontRegardless()
        print("native presentsWithTransaction=\(layer.presentsWithTransaction)")
        print("native uses MTLDrawable.presentAtTime=\(useDrawablePresentAtTime)")
        print("native uses MTLDrawable.present=\(useDirectDrawablePresent)")
        print("native displaySyncEnabled=\(layer.displaySyncEnabled)")
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            if self.useMetal4 { self.drawMetal4() } else { self.draw() }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { self.finish() }
    }
    func draw() {
        guard let drawable = layer.nextDrawable(), let command = queue.makeCommandBuffer() else { fputs("drawable unavailable\n", stderr); exit(1) }
        let desc = MTLRenderPassDescriptor()
        desc.colorAttachments[0].texture = drawable.texture
        desc.colorAttachments[0].loadAction = .clear
        desc.colorAttachments[0].storeAction = .store
        desc.colorAttachments[0].clearColor = MTLClearColor(red: 0.1, green: 0.6, blue: 0.3, alpha: 1.0)
        command.makeRenderCommandEncoder(descriptor: desc)!.endEncoding()
        drawable.addPresentedHandler { presented in
            self.presentedCount += 1
            self.lastPresentedTime = presented.presentedTime
            self.drawableID = presented.drawableID
            if presented.presentedTime > 0 { self.nonzeroPresentedTimes += 1 }
            if !self.oneShot {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.draw() }
            }
        }
        if useDrawablePresentAtTime {
            drawable.present(at: CACurrentMediaTime() + 0.25)
        } else if useDirectDrawablePresent {
            drawable.present()
        } else {
            command.present(drawable)
        }
        command.commit()
        count += 1
    }
    func drawMetal4() {
        guard let drawable = layer.nextDrawable(),
              let commandQueue = device.makeMTL4CommandQueue(),
              let allocator = device.makeCommandAllocator(),
              let command = device.makeCommandBuffer() else {
            fputs("Metal 4 drawable or command objects unavailable\n", stderr)
            exit(1)
        }
        let descriptor = MTL4RenderPassDescriptor()
        descriptor.colorAttachments[0].texture = drawable.texture
        descriptor.colorAttachments[0].loadAction = .clear
        descriptor.colorAttachments[0].storeAction = .store
        descriptor.colorAttachments[0].clearColor = MTLClearColor(red: 0.1, green: 0.6, blue: 0.3, alpha: 1.0)
        command.beginCommandBuffer(allocator: allocator)
        command.makeRenderCommandEncoder(descriptor: descriptor)!.endEncoding()
        command.endCommandBuffer()
        drawable.addPresentedHandler { presented in
            self.presentedCount += 1
            self.lastPresentedTime = presented.presentedTime
            self.drawableID = presented.drawableID
            if presented.presentedTime > 0 { self.nonzeroPresentedTimes += 1 }
            if !self.oneShot {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.drawMetal4() }
            }
        }
        commandQueue.waitForDrawable(drawable)
        commandQueue.commit([command])
        commandQueue.signalDrawable(drawable)
        drawable.present()
        count += 1
    }
    func finish() {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        task.arguments = ["-x", "/tmp/metal-native-reference.png"]
        try? task.run()
        task.waitUntilExit()
        print("native frames=\(count) callbacks=\(presentedCount) nonzeroTimes=\(nonzeroPresentedTimes) presentedTime=\(lastPresentedTime) drawableID=\(drawableID) visible=\(window.isVisible) capture=/tmp/metal-native-reference.png")
        exit(0)
    }
}
let app = NSApplication.shared
let delegate = Reference()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
