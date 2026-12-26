// SwiftUI environment injection point + convenience modifier for CandidateView.Style.

import SwiftUI

extension EnvironmentValues {
    @Entry var candidateViewStyle: CandidateView.Style = .standard
    /// The candidate bar leaves the expand chevron's place empty, without the divider before it, and reports it through
    /// `CandidateExpandSlotKey`, for the theme editor's own button.
    @Entry var leavesExpandSlotEmpty = false
}

extension View {
    func candidateViewStyle(_ style: CandidateView.Style) -> some View {
        environment(\.candidateViewStyle, style)
    }
}

/// Where the empty expand slot is (`leavesExpandSlotEmpty`).
struct CandidateExpandSlotKey: PreferenceKey {
    static let defaultValue: Anchor<CGRect>? = nil

    static func reduce(value: inout Anchor<CGRect>?, nextValue: () -> Anchor<CGRect>?) {
        value = value ?? nextValue()
    }
}
