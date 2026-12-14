import Foundation

/// Exercises actual process launch and JSON decoding through the bundled
/// helper's local-only "check" command. No real devices or accounts.
@main struct Smoke {
    @MainActor static func main() async throws {
        let model = Installer()
        model.check()
        for _ in 0..<300 {
            if model.screen != .checking { break }
            try await Task.sleep(for: .milliseconds(50))
        }
        guard model.screen == .intro && !model.version.isEmpty else {
            print("Local IPA validation failed")
            exit(1)
        }
        print("SwiftUI controller verified packaged Omega Store \(model.version).")
        model.stop()
    }
}
