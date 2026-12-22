// Camera/mic capture, linked into the Gnomac binary (build.rs) and driven from src/bridge.rs: same process, so
// macOS asks camera/mic permission for Gnomac itself. Camera: AVFoundation -> hardware JPEG (VideoToolbox) -> TCP.
// Mic: 48 kHz mono s16le PCM -> TCP. In the machine, cam-sink.py / mic-sink.py turn the streams into PipeWire nodes.
// On demand: the device runs (green light / mic indicator) only while the machine says an app uses it: it sends
// "1" (in use) / "0" (idle) on the same connection. Connected but idle costs nothing.
import AVFoundation
import VideoToolbox
import Network
import Foundation

@_silgen_name("gnomac_capture_log") func log(_ line: UnsafePointer<CChar>)  // in src/bridge.rs
func say(_ s: String) { s.withCString { log($0) } }

/// What gnomac_capture_state returns (bridge.rs, enum State).
enum State: Int32 { case off, connecting, ready, inUse, denied, noDevice, refused }

/// TCP link to the machine: reconnects every second until stopped; drops data while not connected.
class Link: NSObject {
    let q = DispatchQueue(label: "gnomac.capture"); let host: String, port: NWEndpoint.Port, token: String
    var conn: NWConnection?; var ready = false; var inflight = 0; var stopped = false
    var problem: State?; var hangups = 0  // hangups: in a row, connected but closed before the "ok"
    let session = AVCaptureSession()
    init(host: String, port: UInt16, token: String) { self.host = host; self.port = NWEndpoint.Port(rawValue: port)!; self.token = token }
    func connect() {
        let p = NWProtocolTCP.Options(); p.noDelay = true
        let c = NWConnection(host: NWEndpoint.Host(host), port: port, using: NWParameters(tls: nil, tcp: p))
        c.stateUpdateHandler = { [weak self] st in
            guard let self else { return }
            switch st {
            case .ready:  // token first (guest/sinkauth.py); data flows only after the machine's "ok"
                self.ready = false; self.inflight = 0; self.hangups += 1
                c.send(content: (self.token + "\n").data(using: .utf8), completion: .contentProcessed { _ in })
                self.listen(c)
            case .failed, .waiting, .cancelled:
                self.ready = false; c.cancel(); self.want(false)
                if self.conn === c && !self.stopped { self.conn = nil; self.q.asyncAfter(deadline: .now() + 1) { if !self.stopped { self.connect() } } }
            default: break
            }
        }
        conn = c; c.start(queue: q)
    }
    func listen(_ c: NWConnection) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 64) { [weak self] d, _, done, err in
            guard let self, self.conn === c else { return }
            if !self.ready, let d, d.starts(with: Array("ok\n".utf8)) {
                self.ready = true; self.hangups = 0; say("connected to \(self.host):\(self.port)")
            }
            if self.ready, let last = d?.last, last != UInt8(ascii: "\n") { self.want(last == UInt8(ascii: "1")) }
            if done || err != nil { c.cancel() } else { self.listen(c) }  // closed by the machine: .cancelled reconnects
        }
    }
    var state: State {
        q.sync { problem ?? (session.isRunning ? .inUse : ready ? .ready : hangups > 5 ? .refused : .connecting) }
    }
    func fail(_ p: State, _ why: String) { q.sync { problem = p }; say(why) }
    var configured = false
    func want(_ on: Bool) {  // on q
        guard configured, !stopped, on != session.isRunning else { return }
        if on { session.startRunning() } else { session.stopRunning() }
        say(on ? "in use: capturing" : "idle: device off")
    }
    func send(_ d: Data, max: Int) {
        guard ready, inflight < max, let conn else { return }  // drop, never queue up latency
        inflight += 1
        conn.send(content: d, completion: .contentProcessed { _ in self.q.async { self.inflight -= 1 } })
    }
    func run(_ dev: AVCaptureDevice, _ out: AVCaptureOutput, preset: AVCaptureSession.Preset?) throws {
        session.addInput(try AVCaptureDeviceInput(device: dev))
        if let preset, session.canSetSessionPreset(preset) { session.sessionPreset = preset }  // after addInput, or it's ignored
        session.addOutput(out)
        q.async { self.configured = true; self.connect() }  // the device starts on the machine's "1"
        say("ready: \(dev.localizedName)")
    }
    func stop() {
        // stopped first: a demand ("1") arriving meanwhile must not start the session again
        q.sync { stopped = true; conn?.cancel(); conn = nil; ready = false }
        session.stopRunning()
    }
}

final class Camera: Link, AVCaptureVideoDataOutputSampleBufferDelegate {
    var vt: VTCompressionSession?
    func start() throws {
        let types: [AVCaptureDevice.DeviceType] = [.builtInWideAngleCamera, .external, .continuityCamera]
        guard let dev = AVCaptureDevice.default(for: .video)
            ?? AVCaptureDevice.DiscoverySession(deviceTypes: types, mediaType: .video, position: .unspecified).devices.first
        else { throw NSError(domain: "no camera", code: 3) }
        let out = AVCaptureVideoDataOutput(); out.alwaysDiscardsLateVideoFrames = true
        out.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
        out.setSampleBufferDelegate(self, queue: q)
        try run(dev, out, preset: .hd1280x720)
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        guard ready, inflight < 2, let px = CMSampleBufferGetImageBuffer(sb) else { return }
        if vt == nil {
            VTCompressionSessionCreate(allocator: nil, width: Int32(CVPixelBufferGetWidth(px)), height: Int32(CVPixelBufferGetHeight(px)),
                codecType: kCMVideoCodecType_JPEG, encoderSpecification: nil, imageBufferAttributes: nil,
                compressedDataAllocator: nil, outputCallback: nil, refcon: nil, compressionSessionOut: &vt)
            VTSessionSetProperty(vt!, key: kVTCompressionPropertyKey_Quality, value: 0.7 as CFNumber)
            VTSessionSetProperty(vt!, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        }
        VTCompressionSessionEncodeFrame(vt!, imageBuffer: px, presentationTimeStamp: CMSampleBufferGetPresentationTimeStamp(sb),
                                        duration: .invalid, frameProperties: nil, infoFlagsOut: nil) { [self] st, _, out in
            guard st == noErr, let out, let d = bytes(out) else { return }
            q.async { self.send(d, max: 2) }
        }
    }
}

final class Mic: Link, AVCaptureAudioDataOutputSampleBufferDelegate {
    func start() throws {
        guard let dev = AVCaptureDevice.default(for: .audio) else { throw NSError(domain: "no microphone", code: 3) }
        let out = AVCaptureAudioDataOutput()
        out.audioSettings = [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1,
                             AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
                             AVLinearPCMIsNonInterleaved: false]
        out.setSampleBufferDelegate(self, queue: q)
        try run(dev, out, preset: nil)
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        if let d = bytes(sb) { send(d, max: 8) }
    }
}

func bytes(_ sb: CMSampleBuffer) -> Data? {
    guard let bb = CMSampleBufferGetDataBuffer(sb) else { return nil }
    // a block buffer can be several segments: copy them all (a data pointer covers only the first)
    var d = Data(count: CMBlockBufferGetDataLength(bb))
    let err = d.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(bb, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
    return err == noErr ? d : nil
}

// C API for Rust. kind: 0 camera, 1 mic. State lives on one serial queue.
let ctl = DispatchQueue(label: "gnomac.capture.ctl")
nonisolated(unsafe) var active: [Int32: Link] = [:]

@_cdecl("gnomac_capture_start")
public func captureStart(_ kind: Int32, _ host: UnsafePointer<CChar>, _ port: UInt16, _ token: UnsafePointer<CChar>) {
    let h = String(cString: host), t = String(cString: token)
    ctl.sync {
        if active[kind] != nil { return }
        let l: Link = kind == 0 ? Camera(host: h, port: port, token: t) : Mic(host: h, port: port, token: t)
        active[kind] = l  // stays there when macOS denies access: the app shows why, the switch still turns it off
        AVCaptureDevice.requestAccess(for: kind == 0 ? .video : .audio) { ok in
            ctl.async {
                guard active[kind] === l else { return }  // turned off meanwhile
                guard ok else { return l.fail(.denied, "\(kind == 0 ? "camera" : "microphone") access denied: allow Gnomac in System Settings > Privacy & Security") }
                do { if let c = l as? Camera { try c.start() } else { try (l as! Mic).start() } } catch { l.fail(.noDevice, "\((error as NSError).domain)") }
            }
        }
    }
}

@_cdecl("gnomac_capture_stop")
public func captureStop(_ kind: Int32) {
    ctl.sync { active.removeValue(forKey: kind)?.stop() }
}

@_cdecl("gnomac_capture_state")
public func captureState(_ kind: Int32) -> Int32 {
    ctl.sync { active[kind]?.state ?? .off }.rawValue
}
