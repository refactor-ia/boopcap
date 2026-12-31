// WKWebView de prueba: ventana de 4x4 que no toma el foco. Mide memoria y CPU de sus procesos.
import Cocoa
import WebKit
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
config.preferences.inactiveSchedulingPolicy = .none
let corner = NSScreen.main!.frame.origin
let panel = NSPanel(contentRect: NSRect(x: corner.x, y: corner.y, width: 4, height: 4), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
panel.level = .floating
panel.ignoresMouseEvents = true
let web = WKWebView(frame: NSRect(x: 0, y: 0, width: 4, height: 4), configuration: config)
panel.contentView = web
panel.orderFrontRegardless()
let awake = ProcessInfo.processInfo.beginActivity(options: .userInitiated, reason: "medición")
web.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))

func usage(_ pid: pid_t) -> (Double, Double) {
  var info = rusage_info_v4()
  let ok = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) } }
  var base = mach_timebase_info_data_t(); mach_timebase_info(&base)
  let cpu = Double(info.ri_user_time + info.ri_system_time) * Double(base.numer) / Double(base.denom) / 1e9
  return ok == 0 ? (Double(info.ri_phys_footprint) / 1048576, cpu) : (-1, -1)
}
func pid(_ key: String) -> pid_t { web.responds(to: Selector(key)) ? (web.value(forKey: key) as? NSNumber)?.int32Value ?? 0 : 0 }
let start = Date()
Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { _ in
  let (m1, c1) = usage(pid("_webProcessIdentifier")), (m2, c2) = usage(pid("_gpuProcessIdentifier"))
  print(String(format: "{\"t\":%.1f,\"webMB\":%.0f,\"webCPU\":%.1f,\"gpuMB\":%.0f,\"gpuCPU\":%.1f}", Date().timeIntervalSince(start), m1, c1, m2, c2))
  fflush(stdout)
}
app.run()
