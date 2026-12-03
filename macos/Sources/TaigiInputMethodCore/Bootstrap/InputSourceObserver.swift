// Watches system keyboard input-source changes so a switch away still tears
// down active UI and hotkeys even when macOS omits `deactivateServer`.

import Carbon.HIToolbox
import Foundation

/// Observes `kTISNotifySelectedKeyboardInputSourceChanged` process-wide and
/// reports whether this input method's own source is currently selected.
///
/// On macOS 26+, rapid Caps Lock switches or programmatic
/// `TISSelectInputSource()` transitions can switch away from TaigiKeyboard
/// without delivering `commitComposition`, `deactivateServer`, or
/// `hidePalettes` to the active controller. The distributed notification is
/// still posted, and registering with `.deliverImmediately` ensures this
/// background `LSUIElement` process receives it immediately while inactive.
@MainActor
final class InputSourceObserver: NSObject {
    private static let logger = DebugLogger(category: "InputSourceObserver")

    static let notificationName = Notification.Name(kTISNotifySelectedKeyboardInputSourceChanged as String)

    /// `TISInputSourceID` from `Info.plist`, falling back to `bundleIdentifier`
    /// for test bundles that do not declare Info.plist TSM keys.
    static var bundleInputSourceID: String? {
        Bundle.main.infoDictionary?["TISInputSourceID"] as? String ?? Bundle.main.bundleIdentifier
    }

    /// Reads the currently selected keyboard input source ID from HIToolbox.
    ///
    /// Must run on the main thread per `TextInputSources.h`. Reflects the active
    /// keyboard input source (`com.siansiansu.inputmethod.TaigiKeyboard`), not
    /// any layout override applied via `overrideKeyboard(withKeyboardNamed:)` or
    /// palette sources such as the Emoji & Symbols viewer.
    static func systemCurrentInputSourceID() -> String? {
        guard let source = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue(),
              let rawID = TISGetInputSourceProperty(source, kTISPropertyInputSourceID)
        else { return nil }
        return Unmanaged<CFString>.fromOpaque(rawID).takeUnretainedValue() as String
    }

    private let ownInputSourceID: String?
    private let currentInputSourceID: @MainActor () -> String?
    private let notificationCenter: DistributedNotificationCenter
    private let notificationName: Notification.Name
    private let onSelectionChange: @MainActor (Bool) -> Void
    private var isObserving = false

    init(
        ownInputSourceID: String? = InputSourceObserver.bundleInputSourceID,
        currentInputSourceID: @escaping @MainActor () -> String? = InputSourceObserver.systemCurrentInputSourceID,
        notificationCenter: DistributedNotificationCenter = .default(),
        notificationName: Notification.Name = InputSourceObserver.notificationName,
        onSelectionChange: @escaping @MainActor (Bool) -> Void,
    ) {
        self.ownInputSourceID = ownInputSourceID
        self.currentInputSourceID = currentInputSourceID
        self.notificationCenter = notificationCenter
        self.notificationName = notificationName
        self.onSelectionChange = onSelectionChange
        super.init()
    }

    /// Starts observing distributed input-source notifications immediately.
    func start() {
        guard !isObserving else { return }
        isObserving = true
        // Selector-based API with `.deliverImmediately`: block-based
        // `addObserver(forName:object:queue:using:)` uses `.coalesce`, which
        // holds notifications while this background input method is inactive —
        // the exact state it enters when the user switches to ABC.
        notificationCenter.addObserver(
            self,
            selector: #selector(handleInputSourceChanged(_:)),
            name: notificationName,
            object: nil,
            suspensionBehavior: .deliverImmediately,
        )
    }

    /// Stops observing distributed input-source notifications.
    func stop() {
        guard isObserving else { return }
        isObserving = false
        notificationCenter.removeObserver(self, name: notificationName, object: nil)
    }

    @objc private nonisolated func handleInputSourceChanged(_: Notification) {
        // Hop asynchronously to the main actor so we never re-enter IMK or
        // client callbacks inside the distributed-notification callout, and so
        // a rapid bounce reads the live source ID at delivery time.
        Task { @MainActor [weak self] in
            self?.reconcileCurrentInputSource()
        }
    }

    /// Re-reads the current keyboard input source and notifies `onSelectionChange`.
    func reconcileCurrentInputSource() {
        guard let ownInputSourceID, !ownInputSourceID.isEmpty else { return }
        guard let selectedID = currentInputSourceID() else {
            // Do not falsely tear down an active session when HIToolbox does not answer.
            Self.logger.notice("input source change ignored: current source unreadable")
            return
        }
        let isOwnSource = selectedID == ownInputSourceID
        Self.logger.notice("input source changed own=\(isOwnSource)")
        onSelectionChange(isOwnSource)
    }
}
