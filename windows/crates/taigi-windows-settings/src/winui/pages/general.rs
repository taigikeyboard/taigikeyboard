//! The General pane, organized into titled sections in the cross-platform
//! #1647 row order: untitled Input Method / Romanization pickers,
//! Romanization, Phonetic Symbols, Output, Auto-Space, Candidate Window,
//! Display Language, update row, and reset card. Port of
//! `GeneralSettingsView.swift`.

use super::{choice_row, reset_row, switch_row, RowLabel};
use crate::updates::INSTALLED_VERSION;
use crate::winui::cards;
use crate::winui::window::{Message, ResetScope, SettingsWindow, SettingsWrite};
use taigi_desktop_core::keys::ToneInputScheme;
use taigi_desktop_core::settings::presentation::{
    display_language_label, nasal_marker_style_label, output_script_label, NASAL_MARKER_STYLES,
    OUTPUT_SCRIPTS,
};
use taigi_desktop_core::settings::{
    keys, InputMethod, KeyboardLayout, Romanization, SettingChoice, SettingsDocument,
    SyllableSeparator,
};
use taigi_desktop_core::strings::{DisplayLanguage, StringKey, StringResolver};
use taigi_desktop_update::checker;
use windows_reactor::*;

/// The spinner beside the Check for Updates button.
const SPINNER_SIZE: f64 = 20.0;
/// The update note's weight, as opacity — `PrimaryText` at less than full
/// is WinUI's secondary text, and it follows the theme.
const NOTE_OPACITY: f64 = 0.65;

pub fn view(
    window: &SettingsWindow,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let document = window.document();
    // Grouped under section headers (`BodyStrongTextBlockStyle` via
    // `cards::section_title`). Microsoft Learn, Guidelines for app settings
    // (https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings):
    // "Group related settings under section headers using the BodyStrong text
    // style." Decomposed into per-section helpers so each tuple stays well
    // below `windows_reactor`'s 16-element `IntoViews` limit.
    View::fragment((
        input_method_section(document, strings, context),
        romanization_section(document, strings, context),
        phonetic_symbols_section(document, strings, context),
        output_section(document, strings, context),
        auto_space_section(document, strings, context),
        candidate_window_section(document, strings, context),
        display_language_section(document, strings, context),
        cards::section_gap(),
        update_row(window, strings, context),
        // Not on the update row: it holds no setting of the user's to
        // restore.
        reset_row(strings, ResetScope::General, context),
    ))
}

/// Untitled top group to avoid repeating the "Input Method" header over the
/// first row (#1647).
fn input_method_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let input_method = document.input_method();
    let romanization = document.displayed_romanization();
    View::fragment((
        choice_row(
            RowLabel::of(strings, StringKey::SettingsInputMethod),
            InputMethod::ALL,
            input_method,
            true,
            |method: InputMethod| strings.resolve(method.label_key()).to_owned(),
            Message::SetInputMethod,
            context,
        ),
        // Shows remembered `LAST_ROMANIZATION_MODE` while greyed under TPS.
        choice_row(
            RowLabel::of(strings, StringKey::SettingsOutputScriptRoman),
            Romanization::ALL,
            romanization,
            document.allows_romanization(),
            |script: Romanization| strings.resolve(script.label_key()).to_owned(),
            Message::SetRomanization,
            context,
        ),
    ))
}

fn romanization_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let tone_scheme = document.choice(&keys::TONE_INPUT_SCHEME);
    View::fragment((
        cards::section_title(strings.resolve(StringKey::SettingsOutputScriptRoman)),
        // Disabled under TPS, which uses fixed QWERTY positions.
        choice_row(
            RowLabel::of(strings, StringKey::SettingsKeyboardLayout),
            KeyboardLayout::ALL,
            document.key_reading_layout(),
            document.allows_keyboard_layout(),
            |layout: KeyboardLayout| layout.display_name().to_owned(),
            |layout| Message::set_choice(layout, &keys::KEYBOARD_LAYOUT),
            context,
        ),
        // Greyed under TPS, which ignores `toneInputScheme`.
        choice_row(
            RowLabel::with_option(
                strings,
                StringKey::SettingsToneInputScheme,
                Some(tone_scheme.label_key()),
            ),
            ToneInputScheme::ALL,
            tone_scheme,
            document.allows_tone_input_scheme(),
            |scheme: ToneInputScheme| strings.resolve(scheme.label_key()).to_owned(),
            |scheme| Message::set_choice(scheme, &keys::TONE_INPUT_SCHEME),
            context,
        ),
        // TPS has no `c` initial, so the row greys there (`allows_c_affricate`).
        switch_row(
            strings,
            StringKey::SettingsCAffricate,
            document.bool(&keys::IS_C_AFFRICATE_ENABLED),
            document.allows_c_affricate(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_C_AFFRICATE_ENABLED, is_on)),
        ),
        // TPS has no romanization hyphen on `f`, so the row greys there too
        // (`allows_f_hyphen`).
        switch_row(
            strings,
            StringKey::SettingsFHyphen,
            document.bool(&keys::IS_F_HYPHEN_ENABLED),
            document.allows_f_hyphen(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_F_HYPHEN_ENABLED, is_on)),
        ),
    ))
}

fn phonetic_symbols_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    View::fragment((
        cards::section_title(strings.resolve(StringKey::SettingsTpsMode)),
        // TPS keystroke auto-correct (`allows_tps_auto_correct`): greys
        // outside TPS while keeping its stored value. Windows Design,
        // Toggle switches
        // (https://learn.microsoft.com/en-us/windows/apps/design/controls/toggles):
        // "Use toggle switch controls to present users with two mutually
        // exclusive options (such as on/off), where choosing an option
        // provides immediate results."
        switch_row(
            strings,
            StringKey::SettingsTpsAutoCorrect,
            document.bool(&keys::IS_TPS_AUTO_CORRECT_ENABLED),
            document.allows_tps_auto_correct(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_TPS_AUTO_CORRECT_ENABLED, is_on)),
        ),
    ))
}

fn output_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let is_hanji_first = document.bool(&keys::IS_HANJI_FIRST);
    let syllable_separator = document.choice(&keys::SYLLABLE_SEPARATOR);
    let is_nasal_upper = document.bool(&keys::IS_NASAL_MARKER_UPPERCASE_ENABLED);
    View::fragment((
        cards::section_title(strings.resolve(StringKey::DesktopShortcutSectionOutput)),
        // Which script a commit writes: the same stored swap the backtick
        // shortcut toggles, disabled exactly where the shortcut is inert
        // (`allows_swap_toggle`).
        choice_row(
            RowLabel::with_option(
                strings,
                StringKey::SettingsOutputScript,
                Some(output_script_label(is_hanji_first)),
            ),
            OUTPUT_SCRIPTS,
            is_hanji_first,
            document
                .choice(&keys::CANDIDATE_DISPLAY_MODE)
                .allows_swap_toggle(),
            |is_hanji: bool| strings.resolve(output_script_label(is_hanji)).to_owned(),
            |is_hanji| match is_hanji {
                Some(is_hanji) => Message::SetSwitch(keys::IS_HANJI_FIRST, is_hanji),
                None => Message::SetChoice(None),
            },
            context,
        ),
        switch_row(
            strings,
            StringKey::SettingsHanLoMixed,
            document.bool(&keys::IS_HAN_LO_MIXED_ENABLED),
            document.allows_han_lo_mixed(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_HAN_LO_MIXED_ENABLED, is_on)),
        ),
        switch_row(
            strings,
            StringKey::SettingsKhinsiannInHanji,
            document.bool(&keys::IS_KHINSIANN_IN_HANJI_ENABLED),
            document.choice(&keys::CANDIDATE_DISPLAY_MODE).shows_hanji(),
            context
                .callback(|is_on| Message::SetSwitch(keys::IS_KHINSIANN_IN_HANJI_ENABLED, is_on)),
        ),
        // Syllable Separator (§49) shapes rendered romanization.
        choice_row(
            RowLabel::with_option(
                strings,
                StringKey::SettingsSyllableSeparator,
                Some(syllable_separator.label_key()),
            ),
            SyllableSeparator::ALL,
            syllable_separator,
            true,
            |choice: SyllableSeparator| strings.resolve(choice.label_key()).to_owned(),
            |choice| Message::set_choice(choice, &keys::SYLLABLE_SEPARATOR),
            context,
        ),
        // Nasal mark in POJ capitals (§53): a 2-state pop-up over the stored
        // switch, ᴺ or ⁿ.
        choice_row(
            RowLabel::with_option(
                strings,
                StringKey::SettingsNasalMarkerUppercase,
                Some(nasal_marker_style_label(is_nasal_upper)),
            ),
            NASAL_MARKER_STYLES,
            is_nasal_upper,
            true,
            |is_uppercase: bool| {
                strings
                    .resolve(nasal_marker_style_label(is_uppercase))
                    .to_owned()
            },
            |is_uppercase| match is_uppercase {
                Some(is_uppercase) => {
                    Message::SetSwitch(keys::IS_NASAL_MARKER_UPPERCASE_ENABLED, is_uppercase)
                }
                None => Message::SetChoice(None),
            },
            context,
        ),
        // Annotate in Brackets: greys where it has no effect (Romanization Only, TPS).
        switch_row(
            strings,
            StringKey::SettingsOutputBothScripts,
            document.bool(&keys::OUTPUT_BOTH_SCRIPTS),
            document.allows_output_both_scripts(),
            context.callback(|is_on| Message::SetSwitch(keys::OUTPUT_BOTH_SCRIPTS, is_on)),
        ),
    ))
}

fn auto_space_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    View::fragment((
        cards::section_title(strings.resolve(StringKey::SettingsAutoSpaceSectionTitle)),
        switch_row(
            strings,
            StringKey::SettingsAutoSpace,
            document.bool(&keys::IS_AUTO_SPACE_ENABLED),
            document.allows_auto_space(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_AUTO_SPACE_ENABLED, is_on)),
        ),
        switch_row(
            strings,
            StringKey::SettingsHanLoAutoSpace,
            document.bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED),
            document.allows_han_lo_auto_space(),
            context.callback(|is_on| Message::SetSwitch(keys::IS_HAN_LO_AUTO_SPACE_ENABLED, is_on)),
        ),
        switch_row(
            strings,
            StringKey::SettingsHanLoInWordHyphen,
            document.bool(&keys::IS_HAN_LO_IN_WORD_HYPHEN_ENABLED),
            document.allows_han_lo_in_word_hyphen(),
            context.callback(|is_on| {
                Message::SetSwitch(keys::IS_HAN_LO_IN_WORD_HYPHEN_ENABLED, is_on)
            }),
        ),
    ))
}

fn candidate_window_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    View::fragment((
        cards::section_title(strings.resolve(StringKey::SettingsCandidateWindowSectionTitle)),
        // S33 (USER 2026-09-08): off means no window at all — the user types
        // romanization and Space / Enter write it as typed. Directly above
        // Show Typed Text First, which stays enabled with the window off.
        switch_row(
            strings,
            StringKey::SettingsCandidateWindow,
            document.bool(&keys::IS_CANDIDATE_WINDOW_ENABLED),
            true,
            context.callback(|is_on| Message::SetSwitch(keys::IS_CANDIDATE_WINDOW_ENABLED, is_on)),
        ),
        // §34/S22. On means candidate slot 0 is the preedit literal, so
        // Enter writes the typed romanization.
        switch_row(
            strings,
            StringKey::SettingsLiteralRomanCandidate,
            document.bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED),
            true,
            context.callback(|is_on| {
                Message::SetSwitch(keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, is_on)
            }),
        ),
    ))
}

/// Untitled group excluded from Reset to Defaults so resetting keeps the UI
/// language.
fn display_language_section(
    document: &SettingsDocument,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let display_language = document.display_language();
    View::fragment((
        cards::section_gap(),
        choice_row(
            RowLabel::with_option(
                strings,
                StringKey::SettingsDisplayLanguage,
                (display_language == DisplayLanguage::System)
                    .then_some(StringKey::SettingsDisplayLanguageAutomatic),
            ),
            &DisplayLanguage::PICKER,
            display_language,
            true,
            |language: DisplayLanguage| display_language_label(language, strings),
            |language| Message::SetChoice(language.map(SettingsWrite::display_language)),
            context,
        ),
    ))
}

/// One row, never two (`GeneralSettingsView.swift`'s update rows): a known update
/// replaces the version-and-check row rather than sitting under it, and its
/// trailing control is whatever the user's next move is; the note appears
/// only when something went wrong.
fn update_row(
    window: &SettingsWindow,
    strings: &StringResolver,
    context: &mut ViewContext<SettingsWindow>,
) -> View {
    let updates = window.updates();
    let Some(manifest) = checker::pending_update(window.document(), INSTALLED_VERSION) else {
        let label = strings.format(
            StringKey::DesktopUpdateCurrentVersionLabel,
            &[&INSTALLED_VERSION],
        );
        let is_checking = updates.is_checking();
        return cards::row(
            &label,
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(cards::CARD_SPACING)
                .children((
                    Button::new()
                        .is_enabled(!is_checking)
                        .on_click(context.callback(|()| Message::CheckForUpdates))
                        .content(strings.resolve(StringKey::DesktopUpdateCheckNow)),
                    if is_checking {
                        spinner()
                    } else {
                        View::empty()
                    },
                )),
        );
    };
    let offer = updates.installation.offer(&manifest);
    let label = strings.format(
        StringKey::DesktopUpdatePendingVersionLabel,
        &[&manifest.version],
    );
    let control = match offer.action_key() {
        Some(key) => Button::new()
            .on_click(context.callback(|()| Message::ActOnOffer))
            .content(strings.resolve(key)),
        None => spinner(),
    };
    let note = match offer.note_key() {
        Some(key) => TextBlock::new()
            .text(strings.resolve(key))
            .text_wrapping(TextWrapping::Wrap)
            .opacity(NOTE_OPACITY)
            .into(),
        None => View::empty(),
    };
    View::fragment((cards::row(&label, control), note))
}

fn spinner() -> View {
    ProgressRing::new()
        .is_active(true)
        .width(SPINNER_SIZE)
        .height(SPINNER_SIZE)
        .into()
}
