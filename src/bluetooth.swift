// The Mac's Bluetooth for passkeys on a phone (src/bridge.rs), linked into the Gnomac binary (build.rs): so macOS asks permission for Gnomac.
// It listens only while Chrome in Linux searches for a phone, and hands on what it hears as it is heard: Linux must not see a phone the Mac doesn't.
// Each search gets a central of its own. macOS 27 decides when a central is made whether its app may hear everything, and never looks again: made while
// a second process of Gnomac's runs, as for some seconds when a machine is opened, it says it scans and hears nothing. So one that hears nothing is replaced.
import CoreBluetooth

@_silgen_name("gnomac_bluetooth_is") func tell(_ state: Int32)
@_silgen_name("gnomac_bluetooth_heard") func heard(_ uuid: UnsafePointer<CChar>, _ data: UnsafePointer<UInt8>?, _ len: Int)
@_silgen_name("gnomac_bluetooth_silent") func silent()

final class Bluetooth: NSObject, CBCentralManagerDelegate {
    nonisolated(unsafe) static let shared = Bluetooth()
    let q = DispatchQueue(label: "gnomac.bluetooth"); var central: CBCentralManager?
    var listening = false, hears = false
    func anew() {
        central = CBCentralManager(delegate: self, queue: q, options: [CBCentralManagerOptionShowPowerAlertKey: false])  // macOS asks here
    }
    /// Something is always on the air: other people's phones, headphones, the Mac's own.
    func listen(tries: Int) {
        hears = false
        anew()
        q.asyncAfter(deadline: .now() + 3) { [weak c = central] in
            guard let c, c === self.central, self.listening, !self.hears, c.state == .poweredOn else { return }
            if tries == 1 { silent() }
            self.listen(tries: tries + 1)
        }
    }
    func centralManagerDidUpdateState(_ c: CBCentralManager) {
        switch c.state {
        case .poweredOn:
            tell(0)
            if listening { c.scanForPeripherals(withServices: nil, options: [CBCentralManagerScanOptionAllowDuplicatesKey: true]) }
        case .unauthorized: tell(1)
        case .poweredOff, .unsupported: tell(2)
        default: break
        }
    }
    func centralManager(_ c: CBCentralManager, didDiscover p: CBPeripheral, advertisementData ad: [String: Any], rssi: NSNumber) {
        hears = true
        for (uuid, d) in ad[CBAdvertisementDataServiceDataKey] as? [CBUUID: Data] ?? [:] {
            d.withUnsafeBytes { heard(uuid.uuidString, $0.bindMemory(to: UInt8.self).baseAddress, d.count) }
        }
    }
}

@_cdecl("gnomac_bluetooth")
public func bluetooth(_ on: Bool) {
    let b = Bluetooth.shared
    b.q.async {
        if !on { (b.central, b.listening) = (nil, false) } else if let c = b.central { b.centralManagerDidUpdateState(c) } else { b.anew() }
    }
}

@_cdecl("gnomac_bluetooth_listen")
public func listen(_ on: Bool) {
    let b = Bluetooth.shared
    b.q.async {
        guard let c = b.central, on != b.listening else { return }
        b.listening = on
        if on { b.listen(tries: 0) } else { c.stopScan() }
    }
}
