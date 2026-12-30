// Which keys type a tone — and, by the same choice, which keys pick a candidate.

/// Which keys type a tone — the half of the key contract that decides, in
/// turn, which keys pick a candidate.
///
/// Standard and Telex swap eight letters and the nine digits (USER
/// 2026-09-08). Under `standard` a digit is the TL/POJ tone marker (`tai5`),
/// so the letters no syllable spells are free to pick candidates; under
/// `telex` those letters carry the tones, so the digits are free to pick.
/// Neither half is chosen on its own: the slot key set is derived here
/// (`slotKeySet`) rather than stored, so the two can never disagree about who
/// owns `v` or `3`.
///
/// The letter table is the kahiok scheme (madmaxieee/taigi-telex) without its
/// `c` → `tsh`, which leaves `z` to write tone 6 (USER 2026-11-05). `c`, `f`
/// and `h` are plain letters under both schemes; `c` → `ts` / `ch` and
/// `f` → `-` are their own opt-in settings
/// (`SettingsStore.Keys.isCAffricateEnabled`, `isFHyphenEnabled`). The semantics —
/// which tone each key writes, what a repeated key does — live in the engine
/// (`engine/composing/src/telex.rs`); this side only decides which keys reach
/// it.
enum ToneInputScheme: String, CaseIterable, Sendable {
    /// Digits type tones; `q w d f z x v y ;` pick candidates. The shipped
    /// default, and today's behaviour before the scheme existed.
    case standard
    /// Letters type tones; `1`…`9` pick candidates.
    case telex

    /// The keys that pick a candidate under this scheme.
    var slotKeySet: CandidateSlotKeySet {
        self == .telex ? .digits : .bareKeys
    }

    /// The Tone Keys picker's label for this scheme.
    var labelKey: StringKey {
        switch self {
        case .standard: .settingsToneSchemeStandard
        case .telex: .settingsToneSchemeTelex
        }
    }
}

/// Which keys the candidate window draws beside its nine slots.
///
/// The window's LABELS only: which key picks which slot is desktop-core's
/// (`keys/slot_key_set.rs`), and the core reads it from the same tone scheme
/// (`ToneInputScheme.slotKeySet`), so a key drawn beside a candidate is the
/// key that picks it — held equal by `CandidateSlotKeyTests`, against the
/// Shortcuts pane's slot row the core draws. The letters and the digits are
/// the same keys under both schemes, with the two jobs swapped: whichever
/// keys type the tones leaves the others free to pick.
enum CandidateSlotKeySet: CaseIterable, Sendable {
    /// Nine bare keys, one per slot — `q w d f z x v y ;`: the eight letters
    /// no TL or POJ syllable spells, and `;`. The set under `standard`
    /// (USER 2026-08-28).
    case bareKeys
    /// `bareKeys` without `f` — `q w d z x v y ;` on slots 0…7, a page of
    /// eight — under `standard` while Type - with f is on (USER 2026-11-10,
    /// 2026-11-12).
    case bareKeysWithoutF
    /// Bare `1`…`9`, the set under `telex`, where the letters above type the
    /// tones.
    case digits
    /// `1`…`9` of the number row and the keypad, the set under TPS
    /// (`SettingsStore.candidateSlotKeySet`). The number row picks only once
    /// the window is up, which under TPS opens on demand (desktop TPS
    /// roadmap D7). Drawn as the digits, as desktop-core labels it.
    case tpsDigits
    /// `⇧A ⇧S ⇧Z ⇧X ⇧C ⇧Q ⇧W ⇧F ⇧V` (plus bare keypad `1`…`9`), the set under
    /// TPS direct candidate window mode. Drawn as the shifted letters only,
    /// matching desktop-core `CandidateSlotKeySet::TpsShiftedLetters`.
    case tpsShiftedLetters
    /// Passive Sok-phah (D11 Option 1) 1-key quick-pick labels on slots 1–3:
    /// `;`, `'`, `/`, leaving every other slot blank until `↓` / `Tab` focuses
    /// the list and switches labels to `.digits`.
    case sokphahPassive

    /// The keys `bareKeys` puts on slots 0…8, in slot order. Lowercase, as a
    /// bare key types its lowercase form.
    static let bareKeyRow = ["q", "w", "d", "f", "z", "x", "v", "y", ";"]

    /// The keys `bareKeysWithoutF` puts on slots 0…7, in slot order.
    static let bareKeyRowWithoutF = ["q", "w", "d", "z", "x", "v", "y", ";"]

    /// The shifted-letter labels `tpsShiftedLetters` puts on slots 0…8, in slot
    /// order. Mirrors desktop-core `TPS_SHIFTED_LETTER_ROW`.
    static let tpsShiftedLetterRow = ["⇧A", "⇧S", "⇧Z", "⇧X", "⇧C", "⇧Q", "⇧W", "⇧F", "⇧V"]

    /// Whether the labels carry `⇧`, which sets them more than twice as wide as
    /// a bare key: the window reserves that width only while they are drawn
    /// (`CandidateMetrics.drawsShiftedSlotKeys`).
    var hasShiftedLabels: Bool {
        self == .tpsShiftedLetters
    }

    /// How many candidates a page shows under this set: one per key, so no
    /// cell is drawn that no key picks (USER 2026-11-12). Twin of
    /// desktop-core `CandidateSlotKeySet::page_size`.
    var pageSize: Int {
        self == .bareKeysWithoutF ? Self.bareKeyRowWithoutF.count : HorizontalPageLayout.pageSize
    }

    /// The key this set gives the candidate in `slot`, for the nine slots a
    /// page holds (`CandidateIndexLabel`, which owns which key is drawn);
    /// `""` for a slot the set leaves unkeyed.
    func label(forSlot slot: Int) -> String {
        switch self {
        case .bareKeys: Self.bareKeyRow[slot]
        case .bareKeysWithoutF: slot < Self.bareKeyRowWithoutF.count ? Self.bareKeyRowWithoutF[slot] : ""
        case .digits, .tpsDigits: String(slot + 1)
        case .tpsShiftedLetters: Self.tpsShiftedLetterRow[slot]
        case .sokphahPassive:
            switch slot {
            case 1: ";"
            case 2: "'"
            case 3: "/"
            default: ""
            }
        }
    }
}
