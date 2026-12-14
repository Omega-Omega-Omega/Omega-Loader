import AppKit
import SwiftUI

@main struct OmegaLoader: App {
    @StateObject private var installer = Installer()

    var body: some Scene {
        Window("Omega Loader", id: "omega") {
            StoreView(model: installer)
                .onAppear { installer.check() }
                .onDisappear { installer.stop() }
                .onReceive(NotificationCenter.default.publisher(for: NSApplication.willTerminateNotification)) { _ in
                    installer.stop()
                }
        }
        .windowResizability(.contentSize)
        .defaultPosition(.center)
        .defaultSize(width: 484, height: 406)
        .commands {
            CommandGroup(replacing: .newItem) {}
            CommandGroup(after: .appInfo) {
                Button("Find Connected Devices") { installer.findDevices() }
                    .disabled(![Screen.intro, .chooseDevice, .account].contains(installer.screen))
                    .keyboardShortcut("r", modifiers: .command)
            }
        }
    }
}
