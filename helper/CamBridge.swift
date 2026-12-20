// CamBridge: Mac camera -> hardware JPEG (VideoToolbox) -> TCP into the OrbStack machine (cam-sink.py turns it
// into a PipeWire camera). Args: [host] [port] [camera name]; or [host] [port] mic [mic name] for the microphone. CAM_LOG=<file> logs "seq send_wall sensor_to_send_ms sensor_to_delivery_ms".
import AVFoundation
import VideoToolbox
import Network
import Foundation
let a = CommandLine.arguments
let host = a.count > 1 ? a[1] : "gnome.orb.local", port = NWEndpoint.Port(a.count > 2 ? a[2] : "5600")!
let want = a.count > 3 ? a[3] : "FaceTime HD Camera"
let log = ProcessInfo.processInfo.environment["CAM_LOG"].flatMap { FileManager.default.createFile(atPath: $0, contents: nil); return FileHandle(forWritingAtPath: $0) }
func say(_ s: String) { FileHandle.standardError.write((s + "\n").data(using: .utf8)!) }

final class Bridge: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let q = DispatchQueue(label: "cam"); var conn: NWConnection?; var ready = false; var inflight = 0
    var vt: VTCompressionSession?; var seq = 0; let session = AVCaptureSession()
    func connect() {
        let p = NWProtocolTCP.Options(); p.noDelay = true
        let c = NWConnection(host: NWEndpoint.Host(host), port: port, using: NWParameters(tls: nil, tcp: p))
        c.stateUpdateHandler = { [weak self] st in
            guard let self else { return }
            if case .ready = st {} else { say("tcp \(st)") }
            switch st {
            case .ready: self.ready = true; self.inflight = 0; say("connected to \(host):\(port)")
            case .failed, .waiting, .cancelled:
                self.ready = false; c.cancel()
                if self.conn === c { self.conn = nil; self.q.asyncAfter(deadline: .now() + 1) { self.connect() } }
            default: break
            }
        }
        conn = c; c.start(queue: q)
    }
    func start(_ dev: AVCaptureDevice) throws {
        session.addInput(try AVCaptureDeviceInput(device: dev))
        if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }  // after addInput, or it's ignored
        let out = AVCaptureVideoDataOutput(); out.alwaysDiscardsLateVideoFrames = true
        out.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
        out.setSampleBufferDelegate(self, queue: q); session.addOutput(out)
        connect(); session.startRunning(); say("capturing \(dev.localizedName)")
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        guard ready, inflight < 2, let px = CMSampleBufferGetImageBuffer(sb) else { return }  // drop, never queue up latency
        if vt == nil {
            VTCompressionSessionCreate(allocator: nil, width: Int32(CVPixelBufferGetWidth(px)), height: Int32(CVPixelBufferGetHeight(px)),
                codecType: kCMVideoCodecType_JPEG, encoderSpecification: nil, imageBufferAttributes: nil,
                compressedDataAllocator: nil, outputCallback: nil, refcon: nil, compressionSessionOut: &vt)
            VTSessionSetProperty(vt!, key: kVTCompressionPropertyKey_Quality, value: 0.7 as CFNumber)
            VTSessionSetProperty(vt!, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        }
        let pts = CMSampleBufferGetPresentationTimeStamp(sb)
        let inAge = (CMClockGetTime(CMClockGetHostTimeClock()) - pts).seconds * 1000  // sensor -> delivered to us
        VTCompressionSessionEncodeFrame(vt!, imageBuffer: px, presentationTimeStamp: pts, duration: .invalid,
                                        frameProperties: nil, infoFlagsOut: nil) { [self] st, _, out in
            guard st == noErr, let out, let bb = CMSampleBufferGetDataBuffer(out) else { return }
            var len = 0; var ptr: UnsafeMutablePointer<CChar>?
            CMBlockBufferGetDataPointer(bb, atOffset: 0, lengthAtOffsetOut: nil, totalLengthOut: &len, dataPointerOut: &ptr)
            let data = Data(bytes: ptr!, count: len)
            q.async { [self] in
                guard ready, let conn else { return }
                inflight += 1; seq += 1
                let age = (CMClockGetTime(CMClockGetHostTimeClock()) - pts).seconds * 1000
                log?.write(String(format: "%d %.6f %.1f %.1f\n", seq, Date().timeIntervalSince1970, age, inAge).data(using: .utf8)!)
                conn.send(content: data, completion: .contentProcessed { _ in self.q.async { self.inflight -= 1 } })
            }
        }
    }
}

// Mic mode (args: host port mic [device]): 48 kHz mono s16le PCM over the same kind of TCP link
final class Mic: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate {
    let b = Bridge(); let session = AVCaptureSession()
    func start(_ dev: AVCaptureDevice) throws {
        session.addInput(try AVCaptureDeviceInput(device: dev))
        let out = AVCaptureAudioDataOutput()
        out.audioSettings = [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1,
                             AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
                             AVLinearPCMIsNonInterleaved: false]
        out.setSampleBufferDelegate(self, queue: b.q); session.addOutput(out)
        b.connect(); session.startRunning(); say("capturing mic \(dev.localizedName)")
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        guard b.ready, b.inflight < 8, let conn = b.conn, let bb = CMSampleBufferGetDataBuffer(sb) else { return }
        var len = 0; var ptr: UnsafeMutablePointer<CChar>?
        CMBlockBufferGetDataPointer(bb, atOffset: 0, lengthAtOffsetOut: nil, totalLengthOut: &len, dataPointerOut: &ptr)
        b.inflight += 1
        conn.send(content: Data(bytes: ptr!, count: len), completion: .contentProcessed { _ in self.b.q.async { self.b.inflight -= 1 } })
    }
}
if want == "mic" {
    let ads = AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone, .external], mediaType: .audio, position: .unspecified).devices
    let name = a.count > 4 ? a[4] : nil
    if name == "list" { ads.forEach { print($0.localizedName) }; exit(0) }
    guard let dev = ads.first(where: { $0.localizedName == name }) ?? AVCaptureDevice.default(for: .audio) else { say("no microphone"); exit(3) }
    let m = Mic()
    AVCaptureDevice.requestAccess(for: .audio) { ok in
        guard ok else { say("microphone access denied: allow CamBridge in System Settings > Privacy & Security > Microphone"); exit(2) }
        DispatchQueue.main.async { do { try m.start(dev) } catch { say("\(error)"); exit(4) } }
    }
    dispatchMain()
}

let types: [AVCaptureDevice.DeviceType] = [.builtInWideAngleCamera, .external, .continuityCamera]
let devs = AVCaptureDevice.DiscoverySession(deviceTypes: types, mediaType: .video, position: .unspecified).devices
if want == "list" { devs.forEach { print($0.localizedName) }; exit(0) }
guard let dev = devs.first(where: { $0.localizedName == want }) ?? devs.first else { say("no camera"); exit(3) }
let b = Bridge()
AVCaptureDevice.requestAccess(for: .video) { ok in
    guard ok else { say("camera access denied: allow CamBridge in System Settings > Privacy & Security > Camera"); exit(2) }
    DispatchQueue.main.async { do { try b.start(dev) } catch { say("\(error)"); exit(4) } }
}
dispatchMain()
