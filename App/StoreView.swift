import SwiftUI

struct StoreView: View {
    @ObservedObject var model: Installer
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var activeState
    @Environment(\.colorScheme) private var appearance
    @State private var showDetails = false
    @State private var confirmReplacement = false
    @FocusState private var focus: Field?
    enum Field: Hashable { case email, password, code }
    private var isStart: Bool { model.screen == .intro || model.screen == .checking }
    private var stateTransition: AnyTransition { reduceMotion ? .identity : .opacity }
    private var screenAnimation: Animation? { reduceMotion ? nil : .smooth(duration: 0.38) }
    private var icon: NSImage? {
        Bundle.main.url(forResource: appearance == .dark ? "OmegaStore-Dark" : "OmegaStore", withExtension: "png")
            .flatMap { NSImage(contentsOf: $0) }
    }

    var body: some View {
        VStack(spacing: 0) {
            if isStart {
                Spacer(minLength: 12)
                artwork(118)
                    .padding(.bottom, 16)
                Text("Omega Store").font(.system(size: 30, weight: .bold))
                Text("\(model.storeVersion)  ·  iPhone and iPad")
                    .font(.body).foregroundStyle(.secondary).padding(.top, 3)
                Spacer(minLength: 24)
                Divider()
                Text("Connect your iPhone or iPad to this Mac with a USB cable, then unlock it.")
                    .multilineTextAlignment(.center)
                    .font(.system(size: 15)).lineSpacing(2)
                    .frame(maxWidth: 350).fixedSize(horizontal: false, vertical: true).padding(.vertical, 20)
                primary("Find Device", action: model.findDevices)
                    .disabled(model.screen == .checking)
                Spacer().frame(height: 8)
            } else {
                HStack(spacing: 14) {
                    artwork(68)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Omega Store").font(.system(size: 23, weight: .bold))
                        Text(
                            model.version.isEmpty ? "iPhone and iPad" : "\(model.storeVersion)  ·  iPhone and iPad"
                        ).foregroundStyle(.secondary)
                    }
                    Spacer()
                }
                .padding(.bottom, 19)
                Divider()
                VStack(spacing: 18) { content }
                    .id(model.screen)
                    .transition(stateTransition.animation(reduceMotion ? nil : .easeOut(duration: 0.18)))
                    .padding(.top, 20)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(.horizontal, 34)
        .padding(.top, 20)
        .padding(.bottom, 25)
        .frame(minWidth: 460, idealWidth: 484, maxWidth: 640, minHeight: 406)
        .background(Color(nsColor: .windowBackgroundColor))
        .animation(screenAnimation, value: model.screen)
        .onChange(of: model.screen) { _, screen in
            showDetails = false
            confirmReplacement = false
            switch screen {
            case .account: focus = model.email.isEmpty ? .email : .password
            case .verify: focus = .code
            default: focus = nil
            }
        }
    }

    @ViewBuilder private func artwork(_ size: CGFloat) -> some View {
        if let icon {
            Image(nsImage: icon).resizable().interpolation(.high)
                .frame(width: size, height: size)
                .clipShape(RoundedRectangle(cornerRadius: size * 0.225, style: .continuous))
                .shadow(color: .black.opacity(0.10), radius: 5, y: 3)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "app.dashed").font(.system(size: size * 0.8)).accessibilityHidden(true)
        }
    }

    @ViewBuilder private var content: some View {
        switch model.screen {
        case .checking, .intro: EmptyView()
        case .searching: waiting("Looking for devices…", detail: "Keep your iPhone or iPad unlocked.", canStop: true)
        case .chooseDevice:
            heading("Choose a device", "Select the unlocked device where you want to install Omega Store.")
            Picker("Install on", selection: $model.deviceID) {
                Text("Select a device").tag("")
                ForEach(model.devices) { item in
                    Text("\(item.label)  ·  \(item.software)").tag(item.id)
                }
            }
            footer("Continue", disabled: model.target == nil, action: model.preflight)
        case .checkingDevice:
            waiting("Checking connection…", detail: "Keep your device unlocked. Choose Trust in Finder if prompted.", canStop: true)
        case .account: account
        case .authorizing:
            waiting("Signing in…", detail: "Look for a verification request on your trusted devices.", canStop: true)
        case .verify: verification
        case .team:
            heading("Choose a team", "Use the same team when signing in to Omega Store.")
            Picker("Team", selection: $model.teamID) {
                Text("Select a team").tag("")
                ForEach(model.request?.choices ?? []) { team in
                    Text("\(team.label) (\(team.id))").tag(team.id)
                }
            }
            footer("Continue", disabled: model.teamID.isEmpty) { model.respond("team", value: model.teamID) }
        case .certificate:
            heading(
                "Certificate limit reached",
                "You’ve reached Apple’s limit for this team. You can cancel or choose one certificate to revoke. Apps using it may stop opening."
            )
            Picker("Certificate", selection: $model.certificateID) {
                Text("Choose a certificate").tag("")
                ForEach(model.request?.choices ?? []) { item in Text(item.label).tag(item.id) }
            }
            HStack {
                cancel
                Spacer()
                Button("Review Replacement…") { confirmReplacement = true }
                    .disabled(model.certificateID.isEmpty)
                    .controlSize(.large)
            }
            .alert("Revoke this certificate?", isPresented: $confirmReplacement) {
                Button("Cancel", role: .cancel) {}
                Button("Revoke and Install", role: .destructive) {
                    model.respond("confirmReplacement", value: model.certificateID)
                }
            } message: {
                let name =
                    model.request?.choices?.first { $0.id == model.certificateID }?.label
                    ?? "the selected certificate"
                Text(
                    "Revoking \(name) can’t be undone. Apps signed with it may need to be reinstalled, even if this installation fails."
                )
            }
        case .preparing:
            waiting("Checking availability…", detail: "Checking your team’s App IDs and the installed version of Omega Store.", canStop: true)
        case .pairing:
            waiting(
                "Pairing with \(model.targetName)…",
                detail: "Keep your device unlocked and approve the pairing request if prompted.", canStop: true)
        case .installing:
            waiting(
                "Installing Omega Store…",
                detail: "Keep the USB cable connected while the app is signed and installed.", canStop: false)
        case .transfer:
            waiting(
                "Finishing setup…", detail: "Saving and checking the pairing record on \(model.targetName).",
                canStop: false)
        case .retryTransfer:
            heading(
                "Finish pairing",
                "Reconnect and unlock \(model.targetName). Loader will check the installed build and retry pairing without signing or installing again."
            )
            footer("Retry Pairing") { model.retryTransfer() }
        case .done:
            Label("Installed and paired", systemImage: "checkmark.circle.fill")
                .font(.title2.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            VStack(alignment: .leading, spacing: 12) {
                instruction(1, "Disconnect your \(model.target?.kind ?? "device"). Approve Developer Mode or developer trust in Settings if prompted.")
                instruction(2, "Connect to Wi-Fi and turn on LocalDevVPN.")
                instruction(3, "Open Omega Store, sign in with the same Apple Account if asked, then refresh the Store.")
            }
            primary("Done") { NSApp.terminate(nil) }
        case .failed(let reason):
            let error = Recovery(reason)
            heading(error.title, error.detail)
            footer(error.button) { model.retry(reason) }
        }
    }

    private func instruction(_ step: Int, _ detail: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 9) {
            Image(systemName: "\(step).circle").foregroundStyle(.secondary)
            Text(detail).lineSpacing(1).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Step \(step). \(detail)")
    }

    private var account: some View {
        VStack(spacing: 15) {
            HStack {
                Label(model.targetName, systemImage: model.target?.tablet == true ? "ipad" : "iphone")
                    .font(.headline).lineLimit(1).help(model.targetName)
                Spacer()
                if let target = model.target {
                    Text("USB  ·  \(target.software)").foregroundStyle(.secondary)
                        .fixedSize(horizontal: true, vertical: false)
                }
                Button("Change", action: model.findDevices)
                    .buttonStyle(.link)
                    .accessibilityLabel("Find a different device")
            }
            VStack(spacing: 9) {
                TextField("Apple Account email", text: $model.email)
                    .textContentType(.username).focused($focus, equals: .email)
                    .onSubmit { focus = .password }
                SecureField("Password", text: $model.password)
                    .textContentType(.password).focused($focus, equals: .password)
            }
            .textFieldStyle(.roundedBorder)
            .controlSize(.large)
            HStack(alignment: .top, spacing: 9) {
                Text(
                    "Loader signs the app, enables Wi-Fi debugging and pairs your device. Apple may ask for a code."
                )
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Button {
                    showDetails = true
                } label: {
                    Image(systemName: "info.circle").font(.title3).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("How sign-in and pairing work")
                .help("How sign-in and pairing work")
                .popover(isPresented: $showDetails) {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Sign-in and pairing").font(.headline)
                        Text(
                            "Omega Loader uses iLoader’s signing engine to sign in with Apple. It requests verification data from mac-ani.jkcoxson.com. The installer doesn’t save your password or verification code."
                        )
                        Text(
                            "Your Mac keeps the development signing key and verification data in Keychain. The signed app receives the signing certificate and a pairing record for this device."
                        )
                        Text("Only install on a device you trust. Keep the pairing file private.")
                    }.frame(width: 305).padding(18)
                }
            }
            if model.offerReset {
                Toggle("Reset local verification data for this attempt", isOn: $model.resetAnisette)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            footer(
                "Install Omega Store",
                disabled: !model.canInstall,
                action: model.install)
        }
    }

    @ViewBuilder private var verification: some View {
        let event = model.request
        let unknown = event?.unknown == true
        let detail =
            unknown
            ? "Choose where Apple should send the verification code."
            : (event?.retry == true
                ? "That code didn’t work. Enter a new six-digit code."
                : (event?.sms == true
                    ? "Enter the six-digit code sent by text."
                    : "Enter the six-digit code shown on your trusted device."))
        heading("Verify your account", detail)
        if !unknown {
            SecureField("Verification code", text: $model.code)
                .textContentType(.oneTimeCode)
                .focused($focus, equals: .code)
                .textFieldStyle(.roundedBorder)
                .controlSize(.large)
                .frame(maxWidth: 220)
                .onChange(of: model.code) { _, value in
                    model.code = String(value.filter { $0.isASCII && $0.isNumber }.prefix(6))
                }
        }
        Menu(unknown ? "Send Code" : "Didn’t get a code?") {
            if !unknown { Button("Resend Code") { model.respond("resend") } }
            Button("Send to Trusted Devices") { model.respond("trusted") }
            ForEach(event?.choices ?? []) { number in
                Button(number.label) { model.respond("sms", value: number.id) }
            }
        }.fixedSize()
        if unknown {
            cancel
        } else {
            footer("Verify", disabled: model.code.count != 6) { model.respond("code", value: model.code) }
        }
    }

    private func heading(_ title: String, _ detail: String) -> some View {
        VStack(spacing: 7) {
            Text(title).font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Text(detail).foregroundStyle(.secondary).lineSpacing(2)
        }
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func waiting(_ title: String, detail: String, canStop: Bool) -> some View {
        VStack(spacing: 18) {
            ProgressView().controlSize(.regular).accessibilityLabel(title)
            heading(title, detail)
            if canStop { cancel }
        }
    }

    private var cancel: some View {
        Button("Cancel", action: model.startOver).keyboardShortcut(.cancelAction).controlSize(.large)
    }

    private func footer(_ title: String, disabled: Bool = false, action: @escaping () -> Void) -> some View {
        HStack {
            cancel
            Spacer()
            primary(title, action: action).disabled(disabled)
        }.padding(.top, 4)
    }

    @ViewBuilder private func primary(_ title: String, action: @escaping () -> Void) -> some View {
        let button = Button(action: action) {
            Text(title).fontWeight(.semibold).frame(minWidth: 128, minHeight: 24)
        }.keyboardShortcut(.defaultAction).controlSize(.large).buttonBorderShape(.capsule)
        if #available(macOS 26, *), !reduceTransparency, activeState == .key {
            button.buttonStyle(.glassProminent)
        } else {
            button.buttonStyle(.borderedProminent)
        }
    }
}
