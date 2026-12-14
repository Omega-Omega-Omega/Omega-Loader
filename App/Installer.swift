import AppKit
import SwiftUI

struct Choice: Identifiable, Decodable, Equatable {
    let id: String
    let label: String
    var version: String?
    var tablet: Bool?

    var kind: String { tablet == true ? "iPad" : "iPhone" }
    var platform: String { tablet == true ? "iPadOS" : "iOS" }
    var software: String { version.map { "\(platform) \($0)" } ?? platform }
}

struct Response: Decodable {
    let event: String
    var reason: String?
    var choices: [Choice]?
    var version: String?
    var build: String?
    var unknown: Bool?
    var sms: Bool?
    var retry: Bool?
}

enum Screen: Hashable {
    case checking, intro, searching, chooseDevice, checkingDevice, account, authorizing, verify, team, certificate,
        preparing, pairing, installing, transfer,
        retryTransfer, done
    case failed(String)
}

@MainActor final class Installer: ObservableObject {
    @Published private(set) var screen: Screen = .checking
    @Published private(set) var version = ""
    @Published private(set) var build = ""
    @Published private(set) var devices = [Choice]()
    @Published private(set) var request: Response?
    @Published var deviceID = ""
    @Published var teamID = ""
    @Published var certificateID = ""
    @Published var email = ""
    @Published var password = ""
    @Published var code = ""
    @Published var resetAnisette = false
    @Published var offerReset = false

    private var task: Process?
    private var input: FileHandle?
    private var runID = UUID()

    var target: Choice? { devices.first { $0.id == deviceID } }
    var targetName: String { target?.label ?? "your device" }
    var storeVersion: String { version.isEmpty ? "Checking app…" : "Version \(version)" + (build.isEmpty ? "" : " (\(build))") }
    var canInstall: Bool {
        screen == .account && devices.count == 1 && target != nil
            && !email.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !password.isEmpty
    }

    func check() { launch("check", waiting: .checking) }

    func findDevices() {
        devices = []
        deviceID = ""
        launch("devices", waiting: .searching)
    }

    func preflight() {
        guard screen == .chooseDevice, let target else { return }
        launch("preflight", waiting: .checkingDevice)
        if input != nil { write(target.id) }
    }

    func install() {
        guard canInstall else { return }
        struct Account: Encodable {
            let email, password, device: String
            let reset: Bool
        }
        let account = Account(email: email, password: password, device: deviceID, reset: resetAnisette)
        password.removeAll()
        resetAnisette = false
        launch("install", waiting: .authorizing)
        if input != nil { write(account) }
    }

    func respond(_ action: String, value: String = "") {
        code.removeAll()
        screen = action == "confirmReplacement" ? .installing : .authorizing
        write(["action": action, "value": value])
    }

    func retryTransfer() {
        screen = .transfer
        write("retry")
    }

    func startOver() {
        stop()
        email.removeAll()
        devices.removeAll()
        deviceID = ""
        if version.isEmpty { NSApp.terminate(nil) } else { screen = .intro }
    }

    func retry(_ reason: String) {
        guard !version.isEmpty else {
            check()
            return
        }
        if ["apple", "anisette", "developer", "locked", "keychain", "certificateLimit"].contains(reason),
            devices.count == 1, target != nil
        {
            offerReset = reason == "anisette"
            resetAnisette = false
            screen = .account
        } else if reason == "payload" {
            check()
        } else {
            findDevices()
        }
    }

    func stop() {
        runID = UUID()
        try? input?.close()
        input = nil
        if let task, task.isRunning { task.terminate() }
        task = nil
        request = nil
        password.removeAll()
        code.removeAll()
        resetAnisette = false
        offerReset = false
        certificateID = ""
        teamID = ""
    }

    // Only the private helper bundled in this copy of Omega Loader can be run.
    // The initial local check never scans USB, opens Keychain or signs in.
    private func launch(_ mode: String, waiting: Screen) {
        stop()
        screen = waiting
        guard let url = Bundle.main.url(forAuxiliaryExecutable: "omega-loader-engine") else {
            screen = .failed("payload")
            return
        }
        let operation = Process()
        operation.executableURL = url
        operation.arguments = [mode]
        let stdin = Pipe()
        let stdout = Pipe()
        operation.standardInput = stdin
        operation.standardOutput = stdout
        operation.standardError = FileHandle.nullDevice
        // A private temp root also allows cleanup if a user cancels mid-operation.
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        do {
            try FileManager.default.createDirectory(
                at: root, withIntermediateDirectories: false,
                attributes: [.posixPermissions: 0o700])
            operation.environment = [
                "TMPDIR": root.path, "HOME": NSHomeDirectory(),
                "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            ]
            operation.terminationHandler = { _ in try? FileManager.default.removeItem(at: root) }
            try operation.run()
        } catch {
            try? FileManager.default.removeItem(at: root)
            screen = .failed("launch")
            return
        }
        self.task = operation
        input = stdin.fileHandleForWriting
        let ticket = runID
        Task { [weak self] in
            let source = stdout.fileHandleForReading
            do {
                for try await line in source.bytes.lines {
                    guard let self, self.runID == ticket else { return }
                    let response = try JSONDecoder().decode(Response.self, from: Data(line.utf8))
                    self.accept(response)
                }
            } catch { /* Malformed and incomplete replies both fail closed below. */  }
            guard let self, self.runID == ticket else { return }
            switch self.screen {
            case .done, .failed, .intro, .account, .chooseDevice: break
            default: self.screen = .failed("launch")
            }
            self.stop()
        }
    }

    private func write<T: Encodable>(_ value: T) {
        do {
            guard let input else { throw CocoaError(.fileWriteUnknown) }
            var message = try JSONEncoder().encode(value)
            message.append(10)
            try input.write(contentsOf: message)
        } catch {
            stop()
            screen = .failed("launch")
        }
    }

    func accept(_ event: Response) {
        request = event
        switch event.event {
        case "ready":
            version = event.version ?? ""
            build = event.build ?? ""
            screen = version.isEmpty ? .failed("payload") : .intro
        case "devices":
            devices = event.choices ?? []
            deviceID = ""
            screen = devices.isEmpty ? .failed("missing") : .chooseDevice
        case "checkingDevice": screen = .checkingDevice
        case "checkedDevice":
            guard screen == .checkingDevice, let items = event.choices, items.count == 1,
                let checked = items.first, !checked.id.isEmpty,
                deviceID.isEmpty || checked.id == deviceID
            else {
                devices = []
                deviceID = ""
                screen = .failed("trust")
                return
            }
            devices = items
            deviceID = checked.id
            screen = .account
        case "auth": screen = .authorizing
        case "verify":
            code.removeAll()
            screen = .verify
        case "team":
            teamID = ""
            screen = event.choices?.isEmpty == false ? .team : .failed("developer")
        case "certificate":
            certificateID = ""
            screen = .certificate
        case "preparing": screen = .preparing
        case "pair": screen = .pairing
        case "installing": screen = .installing
        case "transfer": screen = .transfer
        case "retryTransfer": screen = .retryTransfer
        case "done":
            email.removeAll()
            screen = .done
        case "error": screen = .failed(event.reason ?? "launch")
        default: screen = .failed("launch")
        }
    }
}
