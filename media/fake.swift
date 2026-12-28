// Gnomac's own camera and microphone bridge (src/capture.swift) with made-up pictures and a tone, so that a test never
// records anybody. fake TOKEN PORT: serves the machine "krun" until killed.
import AVFoundation
import Foundation

@_cdecl("gnomac_capture_log") func captureLog(_ s: UnsafePointer<CChar>) { print(String(cString: s)); fflush(stdout) }
@_cdecl("gnomac_passkey_frame") func noPasskey(_ u: UnsafePointer<CChar>, _ d: UnsafePointer<UInt8>?, _ n: Int, _ o: UnsafeMutablePointer<UInt8>) -> Bool { false }

final class FakeCamera: Camera {
    var timer: DispatchSourceTimer?; var n = 0
    override var running: Bool { timer != nil }
    override func set(_ on: Bool) {
        timer?.cancel(); timer = nil
        guard on else { return }
        let t = DispatchSource.makeTimerSource(queue: q); t.schedule(deadline: .now(), repeating: 1.0 / 30)
        t.setEventHandler { [unowned self] in
            var p: CVPixelBuffer?; CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, nil, &p)
            guard let p else { return }
            CVPixelBufferLockBaseAddress(p, [])
            memset(CVPixelBufferGetBaseAddressOfPlane(p, 0)!, 81, CVPixelBufferGetBytesPerRowOfPlane(p, 0) * height)  // red
            let c = CVPixelBufferGetBaseAddressOfPlane(p, 1)!.assumingMemoryBound(to: UInt8.self)
            for i in stride(from: 0, to: CVPixelBufferGetBytesPerRowOfPlane(p, 1) * height / 2, by: 2) { c[i] = 90; c[i + 1] = 240 }
            CVPixelBufferUnlockBaseAddress(p, [])
            show(p, at: CMClockGetTime(CMClockGetHostTimeClock())); n += 1
        }
        timer = t; t.resume()
    }
}
final class FakeMic: Mic {
    var timer: DispatchSourceTimer?; var n = 0
    override var running: Bool { timer != nil }
    override func set(_ on: Bool) {
        timer?.cancel(); timer = nil
        guard on else { return }
        let t = DispatchSource.makeTimerSource(flags: .strict, queue: q); t.schedule(deadline: .now(), repeating: .microseconds(10000), leeway: .microseconds(100))
        t.setEventHandler { [unowned self] in
            send(960, at: CMClockGetTime(CMClockGetHostTimeClock()), max: 8) { b in
                for i in 0..<480 { b.storeBytes(of: Int16(8000 * sin(2 * Double.pi * 440 * Double(n + i) / 48000)), toByteOffset: 2 * i, as: Int16.self) }
            }
            n += 480
        }
        timer = t; t.resume()
    }
}
@main struct Main {
    static func main() {
        let token = CommandLine.arguments[1]; mediaPort = UInt16(CommandLine.arguments[2])!
        let all: [Link] = [FakeCamera(host: "krun", port: mediaPort, token: token), FakeMic(host: "krun", port: mediaPort, token: token)]
        for l in all { l.q.sync { l.configured = true }; l.connect() }
        withExtendedLifetime(all) { dispatchMain() }
    }
}
