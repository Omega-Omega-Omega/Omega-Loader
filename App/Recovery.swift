import Foundation

struct Recovery {
    let title: String
    let detail: String
    let button: String

    init(_ reason: String) {
        (title, detail, button) =
            switch reason {
            case "payload":
                (
                    "Check Omega Loader",
                    "The bundled Omega Store app is missing, has changed or couldn’t be verified. Open a fresh copy of Omega Loader.",
                    "Check Again"
                )
            case "unsupported":
                (
                    "Update your device",
                    "Omega Store needs iOS or iPadOS 15 or later. Update your device or connect a compatible one.",
                    "Find Again"
                )
            case "trust":
                (
                    "Trust this Mac",
                    "Unlock your device. Select it in Finder, choose Trust, then confirm on the device. Return here to check again.",
                    "Check Connection"
                )
            case "missing":
                (
                    "No device found",
                    "Connect your iPhone or iPad by USB and unlock it. Open it in Finder and choose Trust on both devices if asked.",
                    "Find Again"
                )
            case "pairing":
                (
                    "Pairing stopped",
                    "Keep your device unlocked. Accept any pairing request on the device, then reconnect the cable and try again.",
                    "Try Again"
                )
            case "apple":
                (
                    "Sign-in failed",
                    "Check your Apple Account, password and verification code. Use the same account you plan to use in Omega Store.",
                    "Sign In Again"
                )
            case "locked":
                ("Account locked", "Unlock your account with Apple before you try again.", "Back to Sign In")
            case "anisette":
                (
                    "Apple couldn’t verify this Mac",
                    "Check your connection. You can reset Omega Loader’s local verification data on the next screen and sign in again.",
                    "Back to Sign In"
                )
            case "keychain":
                (
                    "Keychain unavailable",
                    "Unlock your login keychain and allow Omega Loader to use its signing key.", "Try Again"
                )
            case "profileGroup":
                (
                    "App group unavailable",
                    "The signing profile doesn’t include the shared group Omega Store needs. Wait a moment for Apple to update it or choose another team.",
                    "Try Again"
                )
            case "developer":
                (
                    "Signing unavailable",
                    "Check that you’ve accepted the current agreements for your Apple developer account. Then try signing in again.",
                    "Back to Sign In"
                )
            case "certificateLimit":
                (
                    "Certificate limit reached",
                    "This team has no free signing certificates. Choose another team or manage your certificates with Apple. Omega Loader hasn’t revoked any.",
                    "Back to Sign In"
                )
            case "idLimit":
                (
                    "App ID limit reached",
                    "Your team needs a free App ID for Omega Store. Wait for one to become available or choose another team. Removing an app won’t free an App ID.", "Try Again"
                )
            case "appLimit":
                (
                    "No free app slots",
                    "Omega Store needs a native app slot. Free a slot on the device before trying again. Loader keeps your other apps installed.",
                    "Try Again"
                )
            case "inspect":
                (
                    "Can’t check Omega Store",
                    "Unlock your device and reconnect it. Loader needs to verify which version is already installed before it can continue.",
                    "Find Again"
                )
            case "downgrade":
                (
                    "A newer version is installed",
                    "Your copy of Omega Store is newer than the one in this installer. Use a newer Omega Loader if you need to reinstall.",
                    "Find Another Device"
                )
            case "install":
                (
                    "Installation stopped",
                    "Keep the device unlocked and connected by USB. Check the available storage, Developer Mode and your account’s signing limits.",
                    "Try Again"
                )
            case "transfer":
                (
                    "Pairing incomplete",
                    "Omega Store was installed, but its pairing record couldn’t be verified. Reconnect your device to repeat setup.",
                    "Try Again"
                )
            default:
                (
                    "Setup interrupted",
                    "The installer stopped responding. Check the USB connection, then reopen Omega Loader if the problem continues.",
                    "Try Again"
                )
            }
    }
}
