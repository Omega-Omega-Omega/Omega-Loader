import Foundation

// Pure controller tests. No process launch, USB discovery, Keychain or network.
@main struct Flow {
    @MainActor static func main() {
        let model = Installer()
        let phone = Choice(id: "fixture-phone", label: "iPhone", version: "17.5", tablet: false)
        let tablet = Choice(id: "fixture-tablet", label: "iPad Pro", version: "18.1", tablet: true)

        model.accept(Response(event: "ready", version: "1.0.0", build: "12"))
        precondition(model.screen == .intro && model.storeVersion == "Version 1.0.0 (12)")
        model.accept(Response(event: "devices", choices: [phone, tablet]))
        precondition(model.screen == .chooseDevice && model.deviceID.isEmpty && model.target == nil)
        model.deviceID = tablet.id
        precondition(model.target?.software == "iPadOS 18.1" && phone.software == "iOS 17.5")
        model.accept(Response(event: "checkingDevice"))
        model.accept(Response(event: "checkedDevice", choices: [phone]))
        precondition(model.screen == .failed("trust") && model.devices.isEmpty)
        precondition(Recovery("trust").button == "Check Connection")

        model.accept(Response(event: "checkingDevice"))
        model.accept(Response(event: "checkedDevice", choices: [tablet]))
        precondition(model.screen == .account && model.targetName == "iPad Pro")
        model.email = "preview@example.invalid"
        precondition(!model.canInstall)
        model.password = "fixture"
        precondition(model.canInstall)
        model.accept(Response(event: "verify", unknown: false, sms: false))
        precondition(model.screen == .verify && !model.canInstall)
        model.code = "000000"
        model.stop()
        precondition(model.password.isEmpty && model.code.isEmpty)
        model.accept(Response(event: "team", choices: [Choice(id: "team", label: "Test")]))
        precondition(model.screen == .team && model.teamID.isEmpty)
        model.accept(Response(event: "certificate", choices: [Choice(id: "ticket", label: "Test")]))
        precondition(model.screen == .certificate && model.certificateID.isEmpty)
        model.accept(Response(event: "preparing"))
        precondition(model.screen == .preparing)
        model.accept(Response(event: "retryTransfer"))
        precondition(model.screen == .retryTransfer)
        model.accept(Response(event: "transfer"))
        precondition(model.screen == .transfer)
        model.accept(Response(event: "done"))
        precondition(model.screen == .done && model.email.isEmpty)
        model.startOver()
        precondition(model.screen == .intro && model.devices.isEmpty && model.target == nil)
        model.accept(Response(event: "checkedDevice", choices: [tablet]))
        precondition(model.screen == .failed("trust"))
        precondition(Recovery("idLimit").title != Recovery("appLimit").title)
        precondition(Recovery("downgrade").button == "Find Another Device")
        precondition(Recovery("inspect").button == "Find Again")
        print("Passed 21 offline Loader checks for targeting, trust, authentication, handoff and recovery.")
    }
}
