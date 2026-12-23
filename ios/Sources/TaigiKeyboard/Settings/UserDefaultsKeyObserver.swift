import Combine
import Foundation

/// Reports a change of any of `keys`, written by this process or another one sharing the suite.
/// `UserDefaults.didChangeNotification` is posted for this process's writes only; key-value observing
/// also sees the others'. Observes until cancelled.
final class UserDefaultsKeyObserver: NSObject, Cancellable {
    /// One value per changed key, on whichever thread the change arrives.
    let changes = PassthroughSubject<Void, Never>()

    private let defaults: UserDefaults
    private var observedKeys: [String]

    init(defaults: UserDefaults, keys: [String]) {
        self.defaults = defaults
        observedKeys = keys
        super.init()
        for key in keys {
            defaults.addObserver(self, forKeyPath: key, options: [], context: nil)
        }
    }

    deinit {
        cancel()
    }

    func cancel() {
        for key in observedKeys {
            defaults.removeObserver(self, forKeyPath: key)
        }
        observedKeys = []
    }

    override func observeValue(
        forKeyPath _: String?,
        of _: Any?,
        change _: [NSKeyValueChangeKey: Any]?,
        context _: UnsafeMutableRawPointer?,
    ) {
        changes.send()
    }
}
