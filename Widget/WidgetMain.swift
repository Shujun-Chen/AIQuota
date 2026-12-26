import AppKit

@main
enum WidgetMain {
    static func main() {
        let args = CommandLine.arguments
        if args.contains("--selftest") {
            _ = NSApplication.shared
            let res = BadgeStripCanvas.runSelfTests()
            exit(res.failed == 0 ? 0 : 1)
        }
        if let idx = args.firstIndex(of: "--render-preview"), idx + 1 < args.count {
            let dir = args[idx + 1]
            let sem = DispatchSemaphore(value: 0)
            Task { @MainActor in
                do {
                    try await WidgetPreview.render(directory: dir)
                    sem.signal()
                } catch {
                    fputs("preview failed: \(error)\n", stderr)
                    exit(1)
                }
            }
            while sem.wait(timeout: .now() + 0.1) == .timedOut {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            exit(0)
        }

        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        final class Delegate: NSObject, NSApplicationDelegate {
            private var controller: WidgetWindowController?
            func applicationDidFinishLaunching(_ notification: Notification) {
                let c = MainActor.assumeIsolated { WidgetWindowController() }
                controller = c
                MainActor.assumeIsolated { c.run() }
            }
        }
        let delegate = Delegate()
        app.delegate = delegate
        app.run()
        _ = delegate
    }
}
