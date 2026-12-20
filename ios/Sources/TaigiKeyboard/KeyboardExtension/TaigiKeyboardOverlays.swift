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
    /// `effectiveOneHandedMode` is the side the candidate bar is docked to right now (`.off` =
    /// full width, also while a settings / layout / symbol panel is open): the expanded
    /// candidates and the one-handed callout follow the bar. `oneHandedMode` is the stored mode
    /// the callout highlights. The panels stay full width.
    func withKeyboardOverlays(
        gridInput: String,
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
        effectiveOneHandedMode: OneHandedMode,
        oneHandedCalloutStyle: KeyboardCalloutStyle,
        onSelectOneHandedMode: @escaping (OneHandedMode) -> Void,
        onToggleSplitKeyboard: @escaping () -> Void,
        onSelectDismissKeyboard: @escaping () -> Void,
    ) -> some View {
        overlay(
            Group {
                if expandState.isExpanded {
                    OneHandedDockLayout(mode: effectiveOneHandedMode) {
                        ExpandedCandidateOverlay(
                            suggestions: suggestions,
                            selectedCandidateIndex: selectedCandidateIndex,
                            onSuggestionTap: onSuggestionTap,
                            isHanjiFirst: isHanjiFirst,
                            candidateDisplayMode: candidateDisplayMode,
                            onTranslateToggle: onTranslateToggle,
                            onCollapse: { expandState.collapse() },
                            isTPSLayout: isTPSLayout,
                            dockMode: effectiveOneHandedMode,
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
                        gridInput: gridInput,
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
                    // Inset on both sides inside the docked key area: in Left-hand mode the area
                    // starts at the screen edge, and a callout wider than it (four cells on a
                    // 424–440 pt iPhone) shrinks its labels rather than run past that edge.
                    OneHandedDockLayout(mode: effectiveOneHandedMode) {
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
                        .padding(.horizontal, OneHandedModeCallout.Metrics.edgeInset)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
            }
        }
    }
}
