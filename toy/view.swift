import AppKit; import IOSurface
let ids = CommandLine.arguments[1].split(separator: ",").map { UInt32($0)! }, s = ids.map { IOSurfaceLookup($0)! }
let app = NSApplication.shared; app.setActivationPolicy(.accessory)
let w = NSWindow(contentRect: NSRect(x: 80, y: 80, width: 960, height: 540), styleMask: [.titled], backing: .buffered, defer: false)
w.title = "Drawn in krunkit"; w.contentView!.wantsLayer = true; w.orderFrontRegardless()
let l = w.contentView!.layer!; var n = 0, seen = Set<UInt32>(); let t0 = Date()
Thread { while let x = readLine() { guard let i = Int(x) else { print("linux:", x); continue }
  DispatchQueue.main.async { CATransaction.begin(); CATransaction.setDisableActions(true); l.contents = s[i]; CATransaction.commit(); n += 1
    seen.insert(IOSurfaceGetBaseAddress(s[i]).load(as: UInt32.self)) } }
  DispatchQueue.main.async { print("shown \(n) in \(Date().timeIntervalSince(t0)) s, different colours read on the Mac: \(seen.count), last \(seen.prefix(2).map { String($0, radix: 16) })"); exit(0) } }.start()
app.run()
