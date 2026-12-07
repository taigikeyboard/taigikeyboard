import KeyboardKit
import SwiftUI

extension View {
    /// Mount the keyboard-extension overlays (expanded candidates + layout / symbol /
    /// settings panels + one-handed callout) on top of the host view.
    ///
    /// The parent view retains ownership of `CandidateExpandState` and
    /// `OverlayPanelState`, plus any `onChange` handlers that bridge to state
    /// the overlays themselves don't need to see (e.g. `composingManager`).
    ///
    /// `candidateDockMode` is the side the candidate bar is docked to (`.off` = full width): the
    /// expanded candidates and the one-handed callout follow the bar. The panels below it stay
    /// full width.
    func withKeyboardOverlays(
        panels: Binding<OverlayPanelState>,
        expandState: CandidateExpandState,
        suggestions: [AutocompleteSuggestion],
        selectedCandidateIndex: Int,
        onSuggestionTap: @escaping (AutocompleteSuggestion) -> Void,
        isHanjiFirst: Bool,
        candidateDisplayMode: CandidateDisplayMode,
        onTranslateToggle: @escaping () -> Void,
        onCandidateDisplayModeChange: @escaping (CandidateDisplayMode) -> Void,
        candidateStyle: CandidateView.Style,
        candidateTheme: CandidateTheme,
        isTPSLayout: Bool,
        onSymbolInsert: @escaping (String) -> Void,
        onOpenSettingsApp: @escaping () -> Void,
        oneHandedMode: OneHandedMode,
        isSplitEligible: Bool,
        canSplitCurrentPage: Bool,
        isSplitActive: Bool,
        candidateDockMode: OneHandedMode,
        oneHandedCalloutStyle: KeyboardCalloutStyle,
        onSelectOneHandedMode: @escaping (OneHandedMode) -> Void,
        onToggleSplitKeyboard: @escaping () -> Void,
        onSelectDismissKeyboard: @escaping () -> Void,
    ) -> some View {
        overlay(
            Group {
                if expandState.isExpanded {
                    OneHandedDockLayout(mode: candidateDockMode) {
                        ExpandedCandidateOverlay(
                            suggestions: suggestions,
                            selectedCandidateIndex: selectedCandidateIndex,
                            onSuggestionTap: onSuggestionTap,
                            isHanjiFirst: isHanjiFirst,
                            candidateDisplayMode: candidateDisplayMode,
                            onTranslateToggle: onTranslateToggle,
                            onCollapse: { expandState.collapse() },
                            isTPSLayout: isTPSLayout,
                        )
                        .candidateViewStyle(candidateStyle)
                        .offset(y: 2)
                    }
                }
            },
            alignment: .topLeading,
        )
        .overlay(
            Group {
                if panels.wrappedValue.isLayoutExpanded {
                    LayoutSelectionOverlay(
                        isExpanded: true,
                        onDismiss: { panels.wrappedValue.isLayoutExpanded = false },
                    )
                    .offset(y: candidateTheme.height)
                }
            },
            alignment: .topLeading,
        )
        .overlay(
            Group {
                if panels.wrappedValue.isSymbolExpanded {
                    SymbolSelectionOverlay(
                        isExpanded: true,
                        onSymbolInsert: onSymbolInsert,
                        onDismiss: {
                            withAnimation(.easeInOut(duration: 0.2)) {
                                panels.wrappedValue.isSymbolExpanded = false
                            }
                        },
                    )
                    .offset(y: candidateTheme.height)
                }
            },
            alignment: .topLeading,
        )
        .overlay(
            Group {
                if panels.wrappedValue.isSettingsExpanded {
                    SettingsSelectionOverlay(
                        isExpanded: true,
                        onDismiss: { panels.wrappedValue.isSettingsExpanded = false },
                        onOpenApp: onOpenSettingsApp,
                        onCandidateDisplayModeChange: onCandidateDisplayModeChange,
                        showsSplitKeyboard: isSplitEligible,
                    )
                    .offset(y: candidateTheme.height)
                }
            },
            alignment: .topLeading,
        )
        .overlay(alignment: .topTrailing) {
            if panels.wrappedValue.isOneHandedMenuExpanded {
                // Transparent full-cover backdrop: a tap anywhere outside the callout closes it.
                // The callout drops down over the keys — the extension cannot draw above its top edge.
                ZStack(alignment: .topTrailing) {
                    Color.black.opacity(0.001)
                        .onTapGesture { panels.wrappedValue.isOneHandedMenuExpanded = false }
                    // Under the toolbar keyboard button, which sits near the bar's trailing end.
                    OneHandedDockLayout(mode: candidateDockMode) {
                        OneHandedModeCallout(
                            currentMode: oneHandedMode,
                            showsSplit: canSplitCurrentPage,
                            isSplitActive: isSplitActive,
                            style: oneHandedCalloutStyle,
                            onSelectMode: onSelectOneHandedMode,
                            onToggleSplit: onToggleSplitKeyboard,
                            onSelectDismiss: onSelectDismissKeyboard,
                        )
                        .padding(.top, candidateTheme.height)
                        .padding(.trailing, 8)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
            }
        }
    }
}
