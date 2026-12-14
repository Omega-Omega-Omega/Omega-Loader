# Omega Loader

Omega Loader installs the included Omega Store on an iPhone or iPad over USB. It’s a macOS-only fork of [iLoader 2.4.5](https://github.com/nab138/iloader/tree/v2.4.5), with a native SwiftUI window and a dedicated Rust helper. The build runs on macOS 14 or later. The universal package contains Apple silicon and Intel executables.

## Install Omega Store

1. Open **Omega Loader** on the Mac. Connect your unlocked iPhone or iPad running iOS or iPadOS 15 or later. If prompted, trust the connection in Finder and on your device.
2. Click **Find Device**. If several compatible devices are connected, choose the destination explicitly. Loader checks the USB trust session before asking for your Apple Account. If it fails, unlock your device, select it in Finder and confirm Trust on both ends.
3. Check the device name and system version. Choose **Change** if needed. Enter the Apple Account you’ll use in Omega Store and click **Install Omega Store**. Approve verification or pairing requests privately. If asked, select the same team you use for Omega Store. Keep USB connected until **Installed and paired** appears.
4. Disconnect the device. Enable Developer Mode and trust your developer profile in Settings if prompted. Connect to Wi-Fi, turn on LocalDevVPN, then open Omega Store. Sign in with the same account if asked and refresh the Store. Check the new expiry date in My Apps.

### Checks the Mac performs for you

Loader verifies the bundled app and shows its version and build number. After sign-in, it checks whether the team already has the Store App ID and stops before provisioning if a new one is required and Apple reports none available. This check concerns registration capacity. The device confirms native app slot availability during installation. Loader never deactivates another app.

Before modifying pairing, Loader rechecks the same physical device and looks up the Store identifier for your team. It refuses to replace a newer Store with an older copy. After installation it checks the exact identifier, version and build again before copying the pairing record and reading it back. If the device is slow to report the new build, Loader retries the lookup automatically. **Retry Pairing** repeats the handoff on that same device without another sign-in or app installation.

Loader never sends the Apple Account password or verification code to the installed app. Apple authorization, trusted-device approvals, local VPN activation and first refresh can still require your participation.

Use Omega Store on the device for additional sources or your own IPAs. Omega Loader offers no IPA picker, download URL, repository browser, account manager, pairing export or updater.

**Keep the personal build private.** A Loader that bundles the personal edition of Omega Store also contains its personal Omega LocSim package. This applies to both the Mac app and its ZIP archive.

**This is a locally built, ad-hoc signed Mac app.** It hasn’t been notarized by Apple. Use a build and source you trust. The app’s first screen checks its bundled IPA locally. USB discovery starts when you select Find Device.

## Which installation path should I use?

| Situation | Action |
|---|---|
| Setting up a device for the first time | Use **Find Device** in Loader. The Mac checks trust, installs Store and verifies pairing. |
| Store installed, but pairing failed | Keep the same device connected and choose **Retry Pairing** in the current session. |
| Store opens and just needs more time | Use **Renewal & Updates** on the device. Renewing the signature keeps the installed version. |
| Updating a working Store | Use the trusted IPA and its SHA-256 with **Update from Files** in the Store. Review the version, app identity and edition before confirming. |
| Adding other apps | Use the on-device Store. A native installation uses a device slot. LiveContainer needs its own slot and can host compatible guests without a slot per guest. |

Build 2 was checked with [Omega Store](https://github.com/Omega-Omega-Omega/Omega-Store) 1.0.0 build 13. Source checkouts use the public LocSim edition by default. The version alone cannot establish that two packages contain the same edition. Rebuild Loader with the exact IPA you intend to distribute.

## What installation changes

The helper uses the selected Apple development team to register the device and app, obtain a development profile, sign Omega Store and install the result. It does not request the increased memory capability. The final identifier is `com.omega.store.TEAMID`. Signing reuses the main profile for the widget as in iLoader. The app and widget receive only the matching `group.com.omega.store.TEAMID` app group and use the default per-app keychain.

- The password and verification code pass through local process pipes. Omega Loader does not save them or write diagnostic logs. It uses Apple sign-in and iLoader’s default verification service at `mac-ani.jkcoxson.com`. The development signing key, verification state and a pairing host label use the separate `com.omega.loader` Keychain service.
- If Apple reports a certificate limit, you can cancel or explicitly choose a single certificate to replace. Revocation is permanent. Apps using that certificate may stop opening, even if this installation later fails. Choose carefully. If the list cannot be retrieved or a submission is interrupted, the helper stops. After issuance it waits for the certificate to appear and checks the public key before signing.
- The helper enables Wi-Fi debugging, prepares a trusted pairing record and copies it to Omega Store’s Documents directory. It reads the copy back and verifies it against the original. Keep all pairing records private. A failed transfer can be retried with the same device without repeating signing.
- The signed Store receives its encrypted signing identity and certificate serial using iLoader’s original handoff. An empty machine identifier stops the handoff. No personal signing identity or pairing material belongs in the distributable IPA.

If authorization, provisioning or pairing fails, follow the recovery message. When Apple can’t verify this Mac, the sign-in screen offers a local verification-data reset. If the Store expires or the pairing record is no longer valid, another Mac installation may be needed.

## Build

Use Xcode with the macOS 26 or newer SDK and Icon Composer, plus stable Rust with Cargo. The tested toolchain was Xcode 27.2 and Rust 1.100.1. Put the unsigned Omega Store build at `../Omega-Store.ipa`. From this folder run the following commands for a universal Mac app.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
UNIVERSAL=1 ./Scripts/build.sh
./Scripts/test-flow.sh
./Scripts/smoke.sh
```

Omit `UNIVERSAL=1` to build only for the current Mac. The script writes `../Omega Loader.app` and `../Omega-Loader-macOS.zip`. Optional first and second arguments override the input IPA and output app paths. Paths are relative to the checkout. The executable uses the exact IPA digest supplied at compile time. Rebuild the Loader when the Store changes.

The build runs Rust tests, compiles the editable Mac icon, signs both executables locally, verifies the package before and after ZIP extraction, and compares the embedded IPA with its input. The offline controller tests exercise device choice, matched trust, account state, recovery and handoff with synthetic fixtures. The smoke test uses the real Swift process controller to verify the bundled IPA and exercises rejection of unsupported commands and changed payloads using a temporary copy. These checks need no phone, signing account or personal certificate. To render light and dark sample states with fixture data run `./Scripts/preview.sh build/previews` from this checkout. Inactive window controls appear gray in offscreen renders.

To rehearse the certificate handoff and code signing on a temporary copy of the actual Store, run the following command with OpenSSL 3 available. The test generates a disposable, self-signed identity. It reads the resulting Store and widget entitlements, checks the certificate password and confirms that the artwork, LocSim and backup helper remain intact. It neither requests a provisioning profile nor produces an installable artifact.

```sh
OMEGA_TEST_IPA="$PWD/../Omega-Store.ipa" cargo test --release --locked --manifest-path Engine/Cargo.toml --test handoff -- --ignored
```

The automated checks do not exercise live Apple sign-in, issuance or revocation of certificates, device trust, USB installation, pairing, or on-device refresh. Those require a physical device and the owner’s consent.

## Installing an Xcode-signed development build

The optional `local-xcode` feature builds a separate temporary copy of the Omega Loader engine for an already signed Omega Store. The packaged Mac app omits this mode. Use a trusted build of `OmegaStore.app` with its embedded development profile. Xcode retains the signing key. There is no signing identity transfer, so configure an Apple Account on the device before refreshing.

```sh
./Scripts/local.sh check /path/to/OmegaStore.app
./Scripts/local.sh install /path/to/OmegaStore.app
```

The script places the signed app in a private temporary archive and compiles its SHA-256 digest into the helper. It removes the staging directory on exit. The helper accepts only those exact bytes through an inherited file descriptor. It checks the Apple code signature, team, signer, matching app identifier, profile expiration, provisioning and app groups. The main identifier must be `com.omega.store.TEAMID` and an optional widget must use `com.omega.store.TEAMID.AltWidget`. Both require `group.com.omega.store.TEAMID` when the widget is present. A standalone build may omit groups.

The check runs without USB access. Installation requires exactly one connected USB device unless you append the opaque device token returned by the Mac app’s `omega-loader-engine devices` command. The device must appear in every profile. After successful installation, Loader prepares the pairing record, writes it to Omega Store and verifies the copy. At `retryTransfer`, reconnect the same unlocked device and enter `"retry"` with both quotation marks. This reuses the record in memory.

- Use `./Scripts/local.sh pair /path/to/OmegaStore.app` to repeat pairing for that installed Store after an interrupted session.
- Use `./Scripts/local.sh update /path/to/OmegaStore.app` to update a previously paired installation in place. It checks for the matching app before and after the update and leaves pairing unchanged.
- For repeated local tests, `./Scripts/local.sh stage /path/to/OmegaStore.app /new/private/directory` retains an explicitly private helper and its signed archive. Run `./omega-loader-xcode local-install 3<Omega-Store-signed.ipa` from there. Keep this directory private and remove it when finished.
- Run `cargo test --release --locked --manifest-path Engine/Cargo.toml --features local-xcode` for the optional path’s identity and provisioning fixtures. The normal tests also exercise five simulated certificate-service failures without an account.

## Source and attribution

The upstream base revision is `78b103f5010f0a1b7a7b7432c962841d197c262d`. iLoader’s device, pairing, account and installation workflows are adapted under the [MIT license](LICENSE). See [the upstream branding notice](LICENSE-BRANDING). This project is independent of the original project and Apple.

[The vendored iSideload source](Engine/vendor/isideload/) is version 0.6.3 from [nab138/isideload](https://github.com/nab138/isideload/tree/72047a9617b06d4ffee584b74519adad62f8a870/isideload), under its [MIT license](Engine/vendor/isideload/LICENSE). Its changes recognize Omega Store for the Store-specific certificate handoff, preserve full hex bytes in serial numbers, require a nonempty certificate password and narrow app-group and keychain entitlements. The crate archive’s SHA-256 was `e9eae62865fd3b418fdc182406b4aa6ea65f423dd66e1a026c6ad56f8503c3fb`.

The [editable artwork and its source](Assets/README.md) carry a separate [LocSim license](Assets/LocSim-LICENSE.txt). The bundled Omega Store is a separate application. Its [source](https://github.com/Omega-Omega-Omega/Omega-Store) and [license](https://github.com/Omega-Omega-Omega/Omega-Store/blob/main/LICENSE) accompany the Loader in this workspace.
