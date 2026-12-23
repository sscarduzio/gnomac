// Camera/mic capture, linked into the Gnomac binary (build.rs) and driven from src/bridge.rs: same process, so
// macOS asks camera/mic permission for Gnomac itself. Camera: NV12 as AVFoundation hands it over; mic: 48 kHz mono s16le
// PCM. guest/mac-media.c dials in (Hub) and gives both to PipeWire as they are.
// Passkeys: the Bluetooth advertisements with which a phone answers a passkey QR code -> TCP -> passkey-sink.py.
// On demand: the device runs (green light / mic indicator) only while the machine says an app uses it: it sends
// "1" (in use) / "0" (idle) on the same connection. Connected but idle costs nothing.
import AVFoundation
import CoreBluetooth
import CryptoKit
import Network
import Foundation

@_silgen_name("gnomac_capture_log") func log(_ line: UnsafePointer<CChar>)  // in src/bridge.rs
/// What crosses to the machine for a Bluetooth service's data: 22 bytes, or false for all but passkey advertisements.
@_silgen_name("gnomac_passkey_frame") func passkeyFrame(_ uuid: UnsafePointer<CChar>, _ data: UnsafePointer<UInt8>?, _ len: Int, _ out: UnsafeMutablePointer<UInt8>) -> Bool
func say(_ s: String) { s.withCString { log($0) } }

/// What gnomac_capture_state returns (bridge.rs, enum State).
enum State: Int32 { case off, connecting, ready, inUse, denied, noDevice, refused }

/// Where the machine's camera and microphone helpers dial in. Only on 127.0.0.1: OrbStack brings them there as host.orb.internal, nothing on
/// the network can, and it needs no Local Network permission. Every OrbStack machine and container can, though, so both ends prove that they
/// know the machine's token, without sending it (guest/mac-media.c has the lines).
final class Hub {
    nonisolated(unsafe) static let shared = Hub()
    let q = DispatchQueue(label: "gnomac.hub"); var listener: NWListener?; var links: [String: Link] = [:]
    func add(_ what: String, _ l: Link) { q.async { self.links[what] = l; if self.listener == nil { self.open() } } }
    func remove(_ what: String, _ l: Link) {
        q.async { if self.links[what] === l { self.links[what] = nil }; if self.links.isEmpty { self.listener?.cancel(); self.listener = nil } }
    }
    func open() {
        let t = NWProtocolTCP.Options(); t.noDelay = true
        let p = NWParameters(tls: nil, tcp: t); p.allowLocalEndpointReuse = true
        p.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: mediaPort)!)
        guard let l = try? NWListener(using: p) else { return say("cannot listen on port \(mediaPort)") }
        l.newConnectionHandler = { c in c.start(queue: self.q); self.greet(c) }
        l.stateUpdateHandler = { [weak l] st in
            guard case .failed(let e) = st else { return }
            say("port \(mediaPort): \(e)"); l?.cancel()
            self.q.asyncAfter(deadline: .now() + 2) { if self.listener === l { self.listener = nil; if !self.links.isEmpty { self.open() } } }
        }
        listener = l; l.start(queue: q)
    }
    /// One byte at a time: what follows the line isn't ours.
    func line(_ c: NWConnection, _ so: Data = Data(), _ then: @escaping (String?) -> Void) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 1) { d, _, _, _ in
            guard let b = d?.first, so.count < 200 else { return then(nil) }
            if b == 10 { then(String(data: so, encoding: .utf8)) } else { self.line(c, so + [b], then) }
        }
    }
    func greet(_ c: NWConnection) {
        var done = false
        q.asyncAfter(deadline: .now() + 5) { if !done { c.cancel() } }
        line(c) { hello in
            let f = (hello ?? "").split(separator: " ").map(String.init)
            guard f.count == 3, f[2].count == 32, let l = self.links[f[0]], l.machine == f[1] else { done = true; return c.cancel() }
            let key = SymmetricKey(data: Data(l.token.utf8)), nonce = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined()
            let text = { (who: String) in Data("\(who) \(f[0]) \(f[1]) \(f[2]) \(nonce)".utf8) }
            let mac = HMAC<SHA256>.authenticationCode(for: text("mac"), using: key).map { String(format: "%02x", $0) }.joined()
            c.send(content: Data("\(nonce) \(mac)\n".utf8), completion: .contentProcessed { _ in })
            self.line(c) { answer in
                done = true
                var bytes = [UInt8](), rest = Substring(answer ?? "")
                while rest.count >= 2, let b = UInt8(rest.prefix(2), radix: 16) { bytes.append(b); rest = rest.dropFirst(2) }
                guard HMAC<SHA256>.isValidAuthenticationCode(bytes, authenticating: text("linux"), using: key) else {
                    c.cancel(); return l.q.async { l.hangups += 1 }  // an old token, after a few of these
                }
                l.adopt(c)
            }
        }
    }
}
nonisolated(unsafe) var mediaPort: UInt16 = 0  // from src/bridge.rs

/// TCP link to the machine: for passkeys it dials every second until stopped, the others wait for the Hub; drops data while not connected.
class Link: NSObject {
    let q = DispatchQueue(label: "gnomac.capture"); let host: String, port: NWEndpoint.Port, token: String
    var conn: NWConnection?; var ready = false; var inflight = 0; var stopped = false
    var problem: State?; var hangups = 0  // hangups: in a row, connected but closed before the "ok"
    var machine: String { host.hasSuffix(".orb.local") ? String(host.dropLast(10)) : host }
    lazy var session = AVCaptureSession()
    var running: Bool { session.isRunning }
    func set(_ on: Bool) { if on { session.startRunning() } else { session.stopRunning() } }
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
    /// The machine's helper, proven to be it. A new one replaces the old: a stale connection must not hold the device.
    func adopt(_ c: NWConnection) {
        q.async { [self] in
            guard !self.stopped else { return c.cancel() }
            self.conn?.cancel(); self.conn = c; self.ready = true; self.hangups = 0; self.inflight = 0
            say("connected to \(self.machine)")
            c.stateUpdateHandler = { [weak self] st in
                switch st {
                case .failed, .cancelled: self?.q.async { if let self, self.conn === c { self.conn = nil; self.ready = false; self.want(false) } }
                default: break
                }
            }
            self.listen(c)
        }
    }
    func listen(_ c: NWConnection) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 64) { [weak self] d, _, done, err in self?.q.async {
            guard let self, self.conn === c else { return }
            if !self.ready, let d, d.starts(with: Array("ok\n".utf8)) {
                self.ready = true; self.hangups = 0; say("connected to \(self.host):\(self.port)")
            }
            if self.ready, let last = d?.last, last != UInt8(ascii: "\n") { self.want(last == UInt8(ascii: "1")) }
            if done || err != nil { c.cancel() } else { self.listen(c) }  // closed by the machine: .cancelled reconnects
        } }
    }
    var state: State {
        q.sync { problem ?? (running ? .inUse : ready ? .ready : hangups > 5 ? .refused : .connecting) }
    }
    func fail(_ p: State, _ why: String) { q.sync { problem = p }; say(why) }
    var configured = false
    func want(_ on: Bool) {  // on q
        guard configured, !stopped, on != running else { return }
        set(on)
        say(on ? "in use: capturing" : "idle: device off")
    }
    func send(_ d: Data, max: Int) {
        guard ready, inflight < max, let conn else { return }  // drop, never queue up latency
        inflight += 1
        conn.send(content: d, completion: .contentProcessed { _ in self.q.async { self.inflight -= 1 } })
    }
    /// One picture or piece of sound: struct head in guest/mac-media.c, then the bytes. `at`: when it was captured.
    func send(_ len: Int, at: CMTime, max: Int, _ fill: (UnsafeMutableRawPointer) -> Void) {
        guard ready, inflight < max else { return }
        let age = CMTimeSubtract(CMClockGetTime(CMClockGetHostTimeClock()), at)
        var d = Data(count: 16 + len)
        d.withUnsafeMutableBytes { b in
            b.storeBytes(of: UInt32(len).littleEndian, as: UInt32.self)
            b.storeBytes(of: UInt64(Swift.max(0, Swift.min(1, age.isNumeric ? age.seconds : 0)) * 1e9).littleEndian, toByteOffset: 8, as: UInt64.self)
            fill(b.baseAddress! + 16)
        }
        send(d, max: max)
    }
    func run(_ dev: AVCaptureDevice, _ out: AVCaptureOutput, preset: AVCaptureSession.Preset?) throws {
        session.addInput(try AVCaptureDeviceInput(device: dev))
        if let preset, session.canSetSessionPreset(preset) { session.sessionPreset = preset }  // after addInput, or it's ignored
        session.addOutput(out)
        q.async { self.configured = true; self.connect() }
        say("ready: \(dev.localizedName)")
    }
    func stop() {
        // stopped first: a demand ("1") arriving meanwhile must not start the session again
        q.sync { stopped = true; conn?.cancel(); conn = nil; ready = false }
        set(false)
    }
}

/// Camera and microphone: the machine's helper dials in, and says when an app uses the device.
class Media: Link {
    var what: String { "" }
    override func connect() { Hub.shared.add(what, self) }
    override func stop() { Hub.shared.remove(what, self); super.stop() }
}

/// Always this size (guest/mac-media.c offers no other): AVFoundation scales what a camera makes.
let width = 1280, height = 720

final class Camera: Media, AVCaptureVideoDataOutputSampleBufferDelegate {
    override var what: String { "camera" }
    func start() throws {
        let types: [AVCaptureDevice.DeviceType] = [.builtInWideAngleCamera, .external, .continuityCamera]
        guard let dev = AVCaptureDevice.default(for: .video)
            ?? AVCaptureDevice.DiscoverySession(deviceTypes: types, mediaType: .video, position: .unspecified).devices.first
        else { throw NSError(domain: "no camera", code: 3) }
        let out = AVCaptureVideoDataOutput(); out.alwaysDiscardsLateVideoFrames = true
        out.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                             kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height,
                             AVVideoScalingModeKey: AVVideoScalingModeResizeAspect]
        out.setSampleBufferDelegate(self, queue: q)
        try run(dev, out, preset: .hd1280x720)
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        if let px = CMSampleBufferGetImageBuffer(sb) { show(px, at: CMSampleBufferGetPresentationTimeStamp(sb)) }
    }
    func show(_ px: CVPixelBuffer, at: CMTime) {  // on q
        guard CVPixelBufferGetWidth(px) == width, CVPixelBufferGetHeight(px) == height, CVPixelBufferGetPlaneCount(px) == 2 else { return }
        CVPixelBufferLockBaseAddress(px, .readOnly); defer { CVPixelBufferUnlockBaseAddress(px, .readOnly) }
        send(width * height * 3 / 2, at: at, max: 2) { start in
            var to = start
            for (plane, rows) in [(0, height), (1, height / 2)] {  // the Mac may pad its rows
                let from = CVPixelBufferGetBaseAddressOfPlane(px, plane)!, step = CVPixelBufferGetBytesPerRowOfPlane(px, plane)
                if step == width { memcpy(to, from, width * rows) } else { for y in 0..<rows { memcpy(to + y * width, from + y * step, width) } }
                to += width * rows
            }
        }
    }
}

final class Mic: Media, AVCaptureAudioDataOutputSampleBufferDelegate {
    override var what: String { "mic" }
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
        guard let bb = CMSampleBufferGetDataBuffer(sb) else { return }  // can be several segments: all are copied
        let n = CMBlockBufferGetDataLength(bb)
        guard n > 0, n <= 65536 else { return }
        send(n, at: CMSampleBufferGetPresentationTimeStamp(sb), max: 8) { CMBlockBufferCopyDataBytes(bb, atOffset: 0, dataLength: n, destination: $0) }
    }
}

/// Listens only while Chrome in Linux searches for a phone, and passes on only what passkeyFrame lets through, as it is
/// heard: the machine must not see a phone the Mac doesn't. Connected only while Bluetooth is on and allowed.
final class Passkey: Link, CBCentralManagerDelegate {
    var central: CBCentralManager?; var limit: DispatchWorkItem?
    func start() {  // macOS asks for Bluetooth here, the first time
        q.async { self.configured = true; self.central = CBCentralManager(delegate: self, queue: self.q, options: [CBCentralManagerOptionShowPowerAlertKey: false]) }
    }
    override func connect() { if central?.state == .poweredOn, conn == nil { super.connect() } }
    func centralManagerDidUpdateState(_ c: CBCentralManager) {
        guard !stopped else { return }
        switch c.state {
        case .poweredOn: problem = nil; connect(); return
        case .unauthorized: problem = .denied
        case .poweredOff, .unsupported: problem = .noDevice
        default: break
        }
        let old = conn; conn = nil; ready = false; old?.cancel()
        say("Bluetooth is off or not allowed")
    }
    override var running: Bool { central?.state == .poweredOn && central?.isScanning == true }
    override func set(_ on: Bool) {
        limit?.cancel()
        guard on else { if central?.state == .poweredOn { central?.stopScan() }; return }
        central?.scanForPeripherals(withServices: nil, options: [CBCentralManagerScanOptionAllowDuplicatesKey: true])
        limit = DispatchWorkItem { [weak self] in self?.want(false) }  // the machine says "0" long before, unless it hangs
        q.asyncAfter(deadline: .now() + 660, execute: limit!)
    }
    func centralManager(_ c: CBCentralManager, didDiscover p: CBPeripheral, advertisementData ad: [String: Any], rssi: NSNumber) {
        for (uuid, d) in ad[CBAdvertisementDataServiceDataKey] as? [CBUUID: Data] ?? [:] {
            var frame = [UInt8](repeating: 0, count: 22)
            if d.withUnsafeBytes({ passkeyFrame(uuid.uuidString, $0.bindMemory(to: UInt8.self).baseAddress, d.count, &frame) }) { send(Data(frame), max: 8) }
        }
    }
}

// C API for Rust. kind: 0 camera, 1 mic, 2 passkeys. State lives on one serial queue.
/// Does macOS keep this app off the local network (Privacy & Security > Local Network)? There is no call that says so (Apple's TN3179), but a
/// connection to an address there is refused for that reason. UDP: nothing is sent. By address: a connection by name doesn't give the reason.
@_cdecl("gnomac_lan_denied")
public func lanDenied(_ address: UnsafePointer<CChar>, _ port: UInt16) -> Bool {
    let c = NWConnection(host: NWEndpoint.Host(String(cString: address)), port: NWEndpoint.Port(rawValue: port)!, using: .udp)
    let done = DispatchSemaphore(value: 0); nonisolated(unsafe) var denied = false
    c.stateUpdateHandler = { st in
        switch st {
        case .waiting, .failed: denied = c.currentPath?.unsatisfiedReason == .localNetworkDenied; done.signal()
        case .ready: done.signal()
        default: break
        }
    }
    c.start(queue: DispatchQueue(label: "gnomac.lan"))
    let answered = done.wait(timeout: .now() + 2) == .success
    c.cancel()
    return answered && denied
}

let ctl = DispatchQueue(label: "gnomac.capture.ctl")
nonisolated(unsafe) var active: [Int32: Link] = [:]

@_cdecl("gnomac_capture_start")
public func captureStart(_ kind: Int32, _ host: UnsafePointer<CChar>, _ port: UInt16, _ token: UnsafePointer<CChar>) {
    let h = String(cString: host), t = String(cString: token)
    ctl.sync {
        if active[kind] != nil { return }
        if kind != 2 { mediaPort = port }
        if kind == 2 {
            let l = Passkey(host: h, port: port, token: t)
            active[kind] = l; l.start()
            return
        }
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
