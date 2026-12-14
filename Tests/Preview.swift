import AppKit
import SwiftUI

// This is a separate executable. It never invokes the installer or enumerates devices.
@main struct Preview {
    @MainActor static func main() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let directory = URL(fileURLWithPath: CommandLine.arguments[1])
        let model = Installer()
        let workflows = [
            Response(event: "ready", version: "1.0.0", build: "12"),
            Response(event: "devices", choices: [
                Choice(id: "preview", label: "iPhone", version: "27.0"),
                Choice(id: "tablet", label: "iPad Pro", version: "27.1", tablet: true),
            ]),
            Response(event: "checkingDevice"),
            Response(event: "checkedDevice", choices: [
                Choice(id: "tablet", label: "iPad Pro", version: "27.1", tablet: true)
            ]),
            Response(event: "verify", unknown: false, sms: false),
            Response(event: "team", choices: [Choice(id: "team", label: "Personal Team")]),
            Response(event: "certificate", choices: [Choice(id: "fixture", label: "MacBook Pro · …000000")]),
            Response(event: "preparing"), Response(event: "pair"), Response(event: "installing"),
            Response(event: "transfer"), Response(event: "retryTransfer"),
            Response(event: "done"), Response(event: "error", reason: "trust"),
            Response(event: "error", reason: "downgrade"),
            Response(event: "error", reason: "inspect"),
            Response(event: "error", reason: "idLimit"),
            Response(event: "error", reason: "appLimit"),
            Response(event: "error", reason: "missing"),
        ]
        for step in workflows {
            model.accept(step)
            for scheme: ColorScheme in [.light, .dark] {
                let view = NSHostingView(rootView: StoreView(model: model).environment(\.colorScheme, scheme))
                let window = NSWindow(
                    contentRect: NSRect(x: 0, y: 0, width: 484, height: 406),
                    styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
                window.title = "Omega Loader"
                window.appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
                window.contentView = view
                window.setContentSize(NSSize(width: 484, height: max(view.fittingSize.height, 406)))
                window.contentView?.layoutSubtreeIfNeeded()
                window.displayIfNeeded()
                let frame = view.superview ?? view
                guard let bitmap = frame.bitmapImageRepForCachingDisplay(in: frame.bounds) else {
                    fatalError("no bitmap")
                }
                frame.cacheDisplay(in: frame.bounds, to: bitmap)
                let png = bitmap.representation(using: .png, properties: [:])!
                try png.write(
                    to: directory.appendingPathComponent("\(step.reason ?? step.event)-\(scheme == .dark ? "dark" : "light").png"))
            }
        }
        precondition(model.screen == .failed("missing"))
        model.accept(Response(event: "devices", choices: []))
        precondition(model.screen == .failed("missing"))
        model.accept(Response(event: "unknown"))
        precondition(model.screen == .failed("launch"))
        print("Rendered \(workflows.count * 2) interface states with local fixtures.")
    }
}
