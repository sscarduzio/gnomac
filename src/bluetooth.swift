// The Mac's Bluetooth for passkeys on a phone (src/bridge.rs), linked into the Gnomac binary (build.rs): so macOS asks permission for Gnomac.
// It listens only while Chrome in Linux searches for a phone, and hands on what it hears as it is heard: Linux must not see a phone the Mac doesn't.
import CoreBluetooth

@_silgen_name("gnomac_bluetooth_is") func tell(_ state: Int32)
@_silgen_name("gnomac_bluetooth_heard") func heard(_ uuid: UnsafePointer<CChar>, _ data: UnsafePointer<UInt8>?, _ len: Int)

final class Bluetooth: NSObject, CBCentralManagerDelegate {
    nonisolated(unsafe) static let shared = Bluetooth()
    let q = DispatchQueue(label: "gnomac.bluetooth"); var central: CBCentralManager?
    func centralManagerDidUpdateState(_ c: CBCentralManager) {
        switch c.state {
        case .poweredOn: tell(0)
        case .unauthorized: tell(1)
        case .poweredOff, .unsupported: tell(2)
        default: break
        }
    }
    func centralManager(_ c: CBCentralManager, didDiscover p: CBPeripheral, advertisementData ad: [String: Any], rssi: NSNumber) {
        for (uuid, d) in ad[CBAdvertisementDataServiceDataKey] as? [CBUUID: Data] ?? [:] {
            d.withUnsafeBytes { heard(uuid.uuidString, $0.bindMemory(to: UInt8.self).baseAddress, d.count) }
        }
    }
}

@_cdecl("gnomac_bluetooth")
public func bluetooth(_ on: Bool) {
    let b = Bluetooth.shared
    b.q.async {
        if !on { b.central = nil } else if let c = b.central { b.centralManagerDidUpdateState(c) } else {
            b.central = CBCentralManager(delegate: b, queue: b.q, options: [CBCentralManagerOptionShowPowerAlertKey: false])  // macOS asks here
        }
    }
}

@_cdecl("gnomac_bluetooth_listen")
public func listen(_ on: Bool) {
    let b = Bluetooth.shared
    b.q.async {
        guard let c = b.central, c.state == .poweredOn, on != c.isScanning else { return }
        if on { c.scanForPeripherals(withServices: nil, options: [CBCentralManagerScanOptionAllowDuplicatesKey: true]) } else { c.stopScan() }
    }
}
