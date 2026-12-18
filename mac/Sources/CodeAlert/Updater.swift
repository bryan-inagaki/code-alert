// The updater (Shell MA19): one Sparkle updater with a user driver of the app's own that draws
// nothing. It is made only in a live copy a person started. It decides nothing: it does what the
// engine's snapshot says (`fetch_update`, `download_update`, `relaunch_update`, `cancel_update`)
// and reports what Sparkle says (`update_found`, `update_progress`). Every question Sparkle asks
// is either held until the engine's word or answered so that nothing is installed.

import AppKit
import Security
import Sparkle

final class Updater: NSObject, SPUUserDriver, SPUUpdaterDelegate {
    private weak var model: AppModel?
    /// Sparkle's updater, once it started; `nil` when this copy cannot install (Settings ST8.9).
    private var sparkle: SPUUpdater?

    /// The install under way, as the engine numbered it; reports carry it. `nil` when none is.
    private var id: UInt64?
    /// The feed to read, from the latest `fetch_update`, and no other (Settings ST8.10).
    private var feed: String?
    /// The archive's address as reported in `update_found`, the only one that may be downloaded.
    private var reported: String?
    /// A download was asked for at another address: it is stopped as soon as it starts.
    private var refuseDownload = false
    /// A check may start: set by `fetch_update`, used up by the check it starts.
    private var mayCheck = false
    /// The engine said to relaunch and Sparkle was told to install: quitting now is part of it.
    private var relaunching = false
    /// A `fetch_update` waiting for the session before it to end; its id is not taken until then,
    /// so nothing that session still says is reported under the new id.
    private var pending: FetchUpdate?
    /// Sparkle's installer may be set to install at quit and no held question can stop it yet:
    /// from the start of unpacking (or the go-ahead for an update already downloaded) until the
    /// ready question arrives or the session ends. SPUUserDriver.h: after extraction starts the
    /// download can no longer be cancelled, and "if the application terminates on its own, Sparkle
    /// will attempt to automatically install the update".
    private var armed = false
    /// A quit waiting for the installer to be disarmed (MA19.5).
    private var quitWaiter: (() -> Void)?

    // What Sparkle handed over and is waiting on.
    private var heldFound: ((SPUUserUpdateChoice) -> Void)?
    private var heldStage: SPUUserUpdateStage = .notDownloaded
    private var heldReady: ((SPUUserUpdateChoice) -> Void)?
    private var cancelCheck: (() -> Void)?
    private var cancelDownload: (() -> Void)?

    // How far the download is.
    private var expected: UInt64 = 0
    private var received: UInt64 = 0
    private var lastPart: Int?
    private var lastSaid = Date.distantPast

    init(model: AppModel) {
        self.model = model
        super.init()
    }

    // ------------------------------------------------------------------
    // Starting (MA19.2, Settings ST8.9)
    // ------------------------------------------------------------------

    /// Works out whether this copy can install by itself, starts Sparkle when it can, and tells the
    /// engine, once.
    func start() {
        let bundle = Bundle.main
        Updater.forgetSkipped()
        var able = false
        if let why = Updater.cannotInstall(bundle) {
            debug("updater not started: \(why)")
        } else {
            Updater.keepNoCookies()
            let updater = SPUUpdater(hostBundle: bundle, applicationBundle: bundle, userDriver: self, delegate: self)
            // Its requests name the asker as Code-Alert and nothing more; it never looks by itself.
            updater.userAgentString = "Code-Alert"
            updater.httpHeaders = nil
            if updater.sendsSystemProfile { updater.sendsSystemProfile = false }
            if updater.automaticallyChecksForUpdates { updater.automaticallyChecksForUpdates = false }
            if updater.automaticallyDownloadsUpdates { updater.automaticallyDownloadsUpdates = false }
            do {
                try updater.start()
                sparkle = updater
                able = true
                debug("updater started")
            } catch {
                debug("updater did not start: \(error.localizedDescription)")
            }
        }
        report(["t": "updater", "able": able])
    }

    /// Sparkle's requests use the app's shared cookie store (its sessions are made from the default
    /// configuration). It is set to take no cookie, and any it holds for GitHub, where the feed and
    /// the archives come from, is removed, so the updater's requests neither keep nor send one
    /// (MA19.4). The look's own request (AppModel) uses an ephemeral session of its own and does not
    /// handle cookies at all, so this does not touch it.
    static func keepNoCookies() {
        let store = HTTPCookieStorage.shared
        store.cookieAcceptPolicy = .never
        let hosts = ["github.com", "githubusercontent.com"]
        for cookie in store.cookies ?? [] {
            let domain = cookie.domain.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "."))
            if hosts.contains(where: { domain == $0 || domain.hasSuffix("." + $0) }) {
                store.deleteCookie(cookie)
            }
        }
    }

    /// Why this copy cannot install a newer version itself, or `nil` when it can: conditions (1) to
    /// (4) of Settings ST8.9. Condition (5), that Sparkle starts, is checked by `start`.
    static func cannotInstall(_ bundle: Bundle) -> String? {
        let url = bundle.bundleURL
        // (1) An app bundle whose Info.plist carries the update key and the feed's address.
        guard url.pathExtension == "app", bundle.executableURL?.path.hasPrefix(url.path + "/") == true else {
            return "not inside an app bundle"
        }
        for key in ["SUFeedURL", "SUPublicEDKey"] {
            guard let value = bundle.object(forInfoDictionaryKey: key) as? String, !value.isEmpty else {
                return "Info.plist has no \(key)"
            }
        }
        // The settings that keep the update key the only lock (build.sh): a signed feed naming this
        // app, the archive checked before unpacking, no archive taken on its Developer ID alone,
        // and never a fallback to an unsigned feed (an expiry of exactly 0).
        let required: [(String, Bool)] = [
            ("SURequireSignedFeed", true), ("SURequireFeedBundleIdentifier", true),
            ("SUVerifyUpdateBeforeExtraction", true), ("SUAllowsKeyRotationBeforeExtraction", false),
        ]
        for (key, wanted) in required {
            guard let value = bundle.object(forInfoDictionaryKey: key) as? NSNumber, value.boolValue == wanted else {
                return "Info.plist does not set \(key) to \(wanted)"
            }
        }
        guard let expiry = bundle.object(forInfoDictionaryKey: "SUSignedFeedFailureExpirationInterval") as? NSNumber,
            expiry.doubleValue == 0
        else {
            return "Info.plist does not set SUSignedFeedFailureExpirationInterval to 0"
        }
        // (2) Signed with a Developer ID: not ad hoc, not unsigned.
        guard developerIDSigned() else { return "not signed with a Developer ID" }
        // (3) Not on a read-only volume, not moved by macOS to a randomised place.
        if url.path.contains("/AppTranslocation/") { return "translocated" }
        if (try? url.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly != false {
            return "on a read-only volume"
        }
        // (4) This account can replace it without asking for a password.
        guard writable(bundle) else { return "this account cannot write to the app or its folder" }
        return nil
    }

    /// Whether the running program carries a valid Developer ID signature with a team identifier.
    /// It reads the program's own signature; it looks in no Keychain.
    static func developerIDSigned() -> Bool {
        var code: SecCode?
        guard SecCodeCopySelf([], &code) == errSecSuccess, let code else { return false }
        // Apple's anchor, a Developer ID intermediate and a Developer ID application leaf.
        let developerID = "anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists"
        var requirement: SecRequirement?
        guard SecRequirementCreateWithString(developerID as CFString, [], &requirement) == errSecSuccess, let requirement,
            SecCodeCheckValidity(code, [], requirement) == errSecSuccess
        else { return false }
        var staticCode: SecStaticCode?
        guard SecCodeCopyStaticCode(code, [], &staticCode) == errSecSuccess, let staticCode else { return false }
        var info: CFDictionary?
        guard SecCodeCopySigningInformation(staticCode, SecCSFlags(rawValue: kSecCSSigningInformation), &info) == errSecSuccess,
            let info = info as? [String: Any]
        else { return false }
        // An ad hoc signature has no team.
        return (info[kSecCodeInfoTeamIdentifier as String] as? String)?.isEmpty == false
    }

    /// Whether this account can write to the app and to the folder that holds it (ST8.9 (4)).
    static func writable(_ bundle: Bundle) -> Bool {
        let app = bundle.bundleURL
        return access(app.path, W_OK) == 0 && access(app.deletingLastPathComponent().path, W_OK) == 0
    }

    // ------------------------------------------------------------------
    // The engine's words (MA19.3)
    // ------------------------------------------------------------------

    /// Does what a snapshot says. Nothing when the updater was not started.
    func follow(_ snap: Snapshot) {
        guard sparkle != nil else { return }
        if snap.cancel_update {
            debug("updater: cancel")
            // The engine gives this after the word to relaunch only when the new copy did not start
            // in time (Settings ST8.13): the relaunch is over, and a later quit ends the session.
            relaunching = false
            end()
        }
        if let fetch = snap.fetch_update {
            self.fetch(fetch)
        }
        if snap.download_update, let reply = heldFound {
            debug("updater: download")
            heldFound = nil
            // Already downloaded: the go-ahead goes straight on to unpacking and the ready question.
            // (An update already installing is refused when found, never answered with install.)
            if heldStage == .downloaded { armed = true }
            reply(.install)
        }
        if snap.relaunch_update, let reply = heldReady {
            debug("updater: relaunch")
            heldReady = nil
            relaunching = true
            reply(.install)
        }
    }

    private func fetch(_ word: FetchUpdate, tries: Int = 0) {
        guard let sparkle else { return }
        if pending?.id != word.id {
            // Whatever an earlier install left is ended first; its id is no longer reported.
            end()
            pending = word
        }
        guard let url = URL(string: word.url), url.scheme == "https" else {
            pending = nil
            id = word.id
            failed("the feed's address is not https")
            return
        }
        // The session before (after a cancel, it may still be unpacking) is waited for, up to 20
        // seconds; the new id is taken only once it has ended.
        if sparkle.sessionInProgress || !sparkle.canCheckForUpdates || armed {
            guard tries < 40 else {
                pending = nil
                id = word.id
                failed("the updater is still busy with the install before")
                return
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
                guard let self, self.pending?.id == word.id else { return }
                self.fetch(word, tries: tries + 1)
            }
            return
        }
        debug("updater: fetch \(word.url) for install \(word.id)")
        pending = nil
        id = word.id
        feed = word.url
        reported = nil
        refuseDownload = false
        mayCheck = true
        expected = 0
        received = 0
        lastPart = nil
        sparkle.checkForUpdates()
    }

    /// Ends the install: stops what runs, answers every held question so that nothing is installed
    /// now or at quit, and reports nothing more for it (MA19.3 `cancel_update`).
    ///
    /// A found version is dismissed, not skipped: it is not downloaded yet, or downloaded and not
    /// installing (an update already installing is refused when found), and SPUUserDriver.h says
    /// a dismissed update in those stages is only kept, not installed. A version ready to install is
    /// skipped: that cancels the install and, the header says, does not skip the version, where
    /// dismissing it would leave it to be installed at quit. While unpacking nothing can be
    /// answered yet; the ready question that follows is answered with skip because no id is held.
    @discardableResult
    private func end() -> Bool {
        let had = id != nil || pending != nil || heldFound != nil || heldReady != nil || cancelCheck != nil || cancelDownload != nil || armed
        id = nil
        pending = nil
        mayCheck = false
        let check = cancelCheck, download = cancelDownload, found = heldFound, ready = heldReady
        cancelCheck = nil
        cancelDownload = nil
        heldFound = nil
        heldReady = nil
        check?()
        download?()
        found?(.dismiss)
        ready?(.skip)
        return had
    }

    /// The app is quitting by a route other than the engine's word to relaunch (MA19.5): the
    /// session ends as for `cancel_update`, so the copy that starts next is this one. Returns false
    /// when the app may quit at once; otherwise `done` is called when it may. Sparkle is given half
    /// a second to tell its installer; while it is unpacking, the quit waits for the ready question
    /// (answered with skip) or the end of the session, for at most 15 seconds.
    func endForQuit(done: @escaping () -> Void) -> Bool {
        // After the word to relaunch the quit is part of the swap; a cancel after it (the engine's,
        // when the new copy did not start in time) clears the mark first.
        guard sparkle != nil, !relaunching else { return false }
        let wait = armed
        guard end() else { return false }
        if wait {
            debug("updater: quit waits for the unpacking to end")
            quitWaiter = done
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
                if self?.quitWaiter != nil { debug("updater: quit stopped waiting") }
                self?.disarmed()
            }
        } else {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: done)
        }
        return true
    }

    /// The installer can no longer install by itself at quit: a quit waiting for that goes on.
    private func disarmed() {
        armed = false
        guard let done = quitWaiter else { return }
        quitWaiter = nil
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: done)
    }

    /// Takes away any version Sparkle noted as skipped, so none is kept (Settings ST8.9). Sparkle
    /// notes one only when an update that had begun installing is answered with skip; the keys are
    /// Sparkle's own, in this app's defaults. Done again a moment later, after Sparkle has written.
    static func forgetSkipped() {
        let keys = ["SUSkippedVersion", "SUSkippedMajorVersion", "SUSkippedMajorSubreleaseVersion"]
        for key in keys { UserDefaults.standard.removeObject(forKey: key) }
    }

    // ------------------------------------------------------------------
    // Reports (Settings ST8.11, ST8.12)
    // ------------------------------------------------------------------

    /// Sent on the next turn, never in the middle of handling a snapshot.
    private func report(_ action: [String: Any]) {
        DispatchQueue.main.async { [weak self] in self?.model?.send(action) }
    }

    private func failed(_ why: String) {
        guard let id else { return }
        debug("updater: failed: \(why)")
        report(["t": "update_progress", "id": id, "state": "failed"])
        end()
    }

    private func downloading(_ part: Int?) {
        guard let id else { return }
        // Each change of the number, and otherwise now and then, so the engine knows it is alive.
        if part == lastPart, Date().timeIntervalSince(lastSaid) < 5 { return }
        lastPart = part
        lastSaid = Date()
        var action: [String: Any] = ["t": "update_progress", "id": id, "state": "downloading"]
        if let part { action["part"] = part }
        report(action)
    }

    private func downloadPart() -> Int? {
        guard expected > 0 else { return nil }
        return Int(min(100, received.multipliedReportingOverflow(by: 100).partialValue / expected))
    }

    // ------------------------------------------------------------------
    // The user driver: shows nothing (MA19.4)
    // ------------------------------------------------------------------

    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) {
        // Never look by itself, never describe the Mac.
        reply(SUUpdatePermissionResponse(automaticUpdateChecks: false, sendSystemProfile: false))
    }

    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {
        cancelCheck = cancellation
    }

    func showUpdateFound(with appcastItem: SUAppcastItem, state: SPUUserUpdateState, reply: @escaping (SPUUserUpdateChoice) -> Void) {
        cancelCheck = nil
        // An update from an earlier session that already began installing: SPUUserDriver.h says
        // install here "may send a quit event to the application and relaunch it immediately",
        // without the ready question, so it is never answered with install. Skip cancels it.
        if state.stage == .installing {
            reply(.skip)
            Updater.forgetSkipped()
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { Updater.forgetSkipped() }
            failed("an earlier install was already under way")
            return
        }
        guard let id else {
            // Not asked for by the engine: nothing is installed.
            reply(.dismiss)
            return
        }
        heldFound = reply
        heldStage = state.stage
        // Only a whole archive, at the address the engine is shown, may be fetched: Sparkle would
        // try a delta first and fall back to the whole archive without asking (Settings ST8.11).
        if let why = Updater.notWholeArchive(appcastItem) {
            failed(why)
            return
        }
        guard let file = appcastItem.fileURL else {
            failed("the feed offers no archive")
            return
        }
        debug("updater: found \(appcastItem.displayVersionString) (\(appcastItem.versionString)) at \(file.absoluteString)")
        // Both versions go to the engine: the one shown and the one Sparkle compares and installs by.
        reported = file.absoluteString
        report([
            "t": "update_found", "id": id, "version": appcastItem.displayVersionString,
            "build": appcastItem.versionString, "url": file.absoluteString,
        ])
    }

    func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}

    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: any Error) {}

    func showUpdateNotFoundWithError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        cancelCheck = nil
        disarmed()
        failed("no update found: \(error.localizedDescription)")
        acknowledgement()
    }

    func showUpdaterError(_ error: any Error, acknowledgement: @escaping () -> Void) {
        cancelCheck = nil
        disarmed()
        failed(error.localizedDescription)
        acknowledgement()
    }

    func showDownloadInitiated(cancellation: @escaping () -> Void) {
        if refuseDownload {
            // The download is at an address the engine did not see: stopped before it goes on.
            refuseDownload = false
            cancellation()
            return
        }
        cancelDownload = cancellation
        expected = 0
        received = 0
        downloading(nil)
    }

    func showDownloadDidReceiveExpectedContentLength(_ expectedContentLength: UInt64) {
        expected = expectedContentLength
        received = 0
        downloading(downloadPart())
    }

    func showDownloadDidReceiveData(ofLength length: UInt64) {
        received += length
        downloading(downloadPart())
    }

    func showDownloadDidStartExtractingUpdate() {
        // The download can no longer be cancelled, and the installer may now install at quit until
        // the ready question is answered; unpacking counts as the end of the download.
        cancelDownload = nil
        armed = true
        downloading(100)
    }

    func showExtractionReceivedProgress(_ progress: Double) {
        downloading(100)
    }

    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
        guard id != nil else {
            // Cancelled or quitting while it unpacked: skip cancels the install without skipping the version.
            reply(.skip)
            disarmed()
            return
        }
        // From here a held question stops the install (end() answers it with skip).
        armed = false
        heldReady = reply
        // No password is ever asked for: the write check is made again before saying ready (ST8.9).
        guard Updater.writable(Bundle.main) else {
            failed("this account can no longer write to the app or its folder")
            return
        }
        debug("updater: ready")
        guard let id else { return }
        report(["t": "update_progress", "id": id, "state": "ready"])
    }

    func showInstallingUpdate(withApplicationTerminated applicationTerminated: Bool, retryTerminatingApplication: @escaping () -> Void) {}

    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) {
        acknowledgement()
    }

    func dismissUpdateInstallation() {
        // Sparkle ended its session. What it held is no longer to be answered.
        cancelCheck = nil
        cancelDownload = nil
        heldFound = nil
        heldReady = nil
        disarmed()
    }

    // ------------------------------------------------------------------
    // The delegate: one feed, no release notes, no profile, no schedule
    // ------------------------------------------------------------------

    func feedURLString(for updater: SPUUpdater) -> String? {
        feed
    }

    /// Why an item is not a whole archive this app may fetch, or `nil` when it is: an item for
    /// information only, a delta, or one that lists deltas (SUAppcastItem.h `deltaUpdates`).
    static func notWholeArchive(_ item: SUAppcastItem) -> String? {
        if item.isInformationOnlyUpdate { return "the feed offers no archive" }
        if item.isDeltaUpdate { return "the feed offers a delta" }
        if let deltas = item.deltaUpdates, !deltas.isEmpty { return "the feed offers deltas besides the archive" }
        return nil
    }

    /// Sparkle's own last word before it shows or fetches an item: one that is not a whole archive
    /// goes no further, and the check ends with an error, reported as failed.
    func updater(_ updater: SPUUpdater, shouldProceedWithUpdate updateItem: SUAppcastItem, updateCheck: SPUUpdateCheck) throws {
        if let why = Updater.notWholeArchive(updateItem) {
            throw NSError(domain: "CodeAlert", code: 2, userInfo: [NSLocalizedDescriptionKey: why])
        }
    }

    func updater(_ updater: SPUUpdater, mayPerform updateCheck: SPUUpdateCheck) throws {
        // Only the check that `fetch_update` asked for.
        guard mayCheck, updateCheck == .updates, id != nil else {
            throw NSError(domain: "CodeAlert", code: 1, userInfo: [NSLocalizedDescriptionKey: "Code Alert looks only when asked"])
        }
        mayCheck = false
    }

    /// The last look at the archive's request. Only the address reported in `update_found` (and
    /// let through by the engine) may be fetched. This hook returns nothing and cannot stop the
    /// download by itself: on another address the install is reported failed, the session ends
    /// (which stops a download already started), and a download that starts after this is stopped
    /// at once in `showDownloadInitiated`. Its address is also emptied so it reaches no host.
    func updater(_ updater: SPUUpdater, willDownloadUpdate item: SUAppcastItem, with request: NSMutableURLRequest) {
        guard let url = request.url?.absoluteString, let reported, url == reported, id != nil else {
            refuseDownload = true
            request.url = URL(string: "about:blank")
            failed("the download is not at the address the engine let through")
            return
        }
    }

    func updater(_ updater: SPUUpdater, shouldDownloadReleaseNotesForUpdate updateItem: SUAppcastItem) -> Bool {
        false
    }

    func allowedSystemProfileKeys(for updater: SPUUpdater) -> [String]? {
        []
    }

    func feedParameters(for updater: SPUUpdater, sendingSystemProfile sendingProfile: Bool) -> [[String: String]] {
        []
    }

    func updaterShouldPromptForPermissionToCheck(forUpdates updater: SPUUpdater) -> Bool {
        false
    }

    func updater(_ updater: SPUUpdater, didAbortWithError error: any Error) {
        failed("aborted: \(error.localizedDescription)")
    }

    func updater(_ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: (any Error)?) {
        if let error {
            failed("cycle ended: \(error.localizedDescription)")
        }
    }

    /// Only reached when an update was downloaded in the background, which this app turns off
    /// (`SUAllowsAutomaticUpdates` false, no scheduled checks). Sparkle says it installs such an
    /// update at quit whatever is returned here, so the install is reported as failed and the
    /// handler that would install now is never called.
    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem, immediateInstallationBlock immediateInstallHandler: @escaping () -> Void) -> Bool {
        failed("an update was set to install at quit")
        return true
    }
}
