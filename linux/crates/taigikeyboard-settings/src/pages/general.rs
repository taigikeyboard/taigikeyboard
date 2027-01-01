//! The General pane, organized into titled `adw::PreferencesGroup` sections in
//! the cross-platform #1647 row order: untitled Input Method / Romanization
//! pickers, Romanization, Phonetic Symbols, Output, Auto-Space, Candidate
//! Window, Display Language, version/download row, and reset row. Port of
//! `GeneralSettingsView.swift`. No update check (roadmap L10): the version
//! row links to the download page.

use super::PageContext;
use adw::prelude::*;
use taigi_desktop_core::keys::ToneInputScheme;
use taigi_desktop_core::settings::presentation::{
    display_language_label, nasal_marker_style_label, output_script_label, NASAL_MARKER_STYLES,
    OUTPUT_SCRIPTS, WEBSITE_URL,
};
use taigi_desktop_core::settings::{
    keys, InputMethod, Romanization, SettingChoice, SettingsDocument, SyllableSeparator,
};
use taigi_desktop_core::strings::{DisplayLanguage, StringKey};

pub fn build<'a>(mut context: PageContext<'a>, page: &adw::PreferencesPage) -> PageContext<'a> {
    // Organized into boxed-list sections in the cross-platform #1647 order.
    // GNOME HIG, Boxed Lists
    // (https://developer.gnome.org/hig/patterns/containers/boxed-lists.html):
    // "Multiple lists can be included in the same view, to act as different
    // sections. If necessary, each list can be given a heading."

    // 1. Untitled top group to avoid repeating the "Input Method" header over
    //    the first row (#1647).
    let mode_group = adw::PreferencesGroup::new();
    let input_method_labels = InputMethod::ALL
        .iter()
        .map(|method| context.strings.resolve(method.label_key()).to_owned())
        .collect();
    context.picker_row(
        &mode_group,
        StringKey::SettingsInputMethod,
        input_method_labels,
        InputMethod::ALL,
        context.document.input_method(),
        |_| None,
        |method, document| {
            document.set_input_method(method);
        },
        SettingsDocument::input_method,
    );
    let romanization_labels = Romanization::ALL
        .iter()
        .map(|script| context.strings.resolve(script.label_key()).to_owned())
        .collect();
    let romanization_row = context.picker_row(
        &mode_group,
        StringKey::SettingsOutputScriptRoman,
        romanization_labels,
        Romanization::ALL,
        context.document.displayed_romanization(),
        |_| None,
        |script, document| {
            document.set_romanization(script);
        },
        SettingsDocument::displayed_romanization,
    );
    romanization_row.set_sensitive(context.document.allows_romanization());
    context.on_refresh(move |document| {
        romanization_row.set_sensitive(document.allows_romanization());
    });
    page.add(&mode_group);

    // 2. Romanization section (greyed out under TPS).
    let romanization_group = adw::PreferencesGroup::builder()
        .title(
            context
                .strings
                .resolve(StringKey::SettingsOutputScriptRoman),
        )
        .build();
    let tone_row = context.choice_row(
        &romanization_group,
        StringKey::SettingsToneInputScheme,
        ToneInputScheme::ALL,
        keys::TONE_INPUT_SCHEME,
        ToneInputScheme::label_key,
    );
    tone_row.set_sensitive(context.document.allows_tone_input_scheme());
    context.on_refresh(move |document| {
        tone_row.set_sensitive(document.allows_tone_input_scheme());
    });
    // TPS maps `c` and `f` to phonetic glyphs (`allows_c_affricate`,
    // `allows_f_hyphen`), so both rows grey out there while keeping their values.
    let c_affricate_row = context.switch_row_in(
        |row| romanization_group.add(row),
        StringKey::SettingsCAffricate,
        keys::IS_C_AFFRICATE_ENABLED,
    );
    c_affricate_row.set_sensitive(context.document.allows_c_affricate());
    context.on_refresh(move |document| {
        c_affricate_row.set_sensitive(document.allows_c_affricate());
    });
    let f_hyphen_row = context.switch_row_in(
        |row| romanization_group.add(row),
        StringKey::SettingsFHyphen,
        keys::IS_F_HYPHEN_ENABLED,
    );
    f_hyphen_row.set_sensitive(context.document.allows_f_hyphen());
    context.on_refresh(move |document| {
        f_hyphen_row.set_sensitive(document.allows_f_hyphen());
    });
    page.add(&romanization_group);

    // 3. Phonetic Symbols section (greyed out outside TPS).
    let tps_group = adw::PreferencesGroup::builder()
        .title(context.strings.resolve(StringKey::SettingsTpsMode))
        .build();
    // TPS keystroke auto-correct (`allows_tps_auto_correct`): greys outside TPS
    // while keeping its stored value. GNOME HIG, Switches
    // (https://developer.gnome.org/hig/patterns/controls/switches.html):
    // "Switches can be used for controlling features, settings or hardware that
    // have a clear on/off logic."
    let tps_auto_correct_row = context.switch_row_in(
        |row| tps_group.add(row),
        StringKey::SettingsTpsAutoCorrect,
        keys::IS_TPS_AUTO_CORRECT_ENABLED,
    );
    tps_auto_correct_row.set_sensitive(context.document.allows_tps_auto_correct());
    context.on_refresh(move |document| {
        tps_auto_correct_row.set_sensitive(document.allows_tps_auto_correct());
    });
    page.add(&tps_group);

    // 4. Output section.
    let output_group = adw::PreferencesGroup::builder()
        .title(
            context
                .strings
                .resolve(StringKey::DesktopShortcutSectionOutput),
        )
        .build();
    // Which script a commit writes: the same stored swap the backtick
    // shortcut toggles. Disabled exactly where the shortcut is inert
    // (`allows_swap_toggle`).
    let output_labels = OUTPUT_SCRIPTS
        .iter()
        .map(|is_hanji| {
            context
                .strings
                .resolve(output_script_label(*is_hanji))
                .to_owned()
        })
        .collect();
    let output_row = context.picker_row(
        &output_group,
        StringKey::SettingsOutputScript,
        output_labels,
        OUTPUT_SCRIPTS,
        context.document.bool(&keys::IS_HANJI_FIRST),
        |is_hanji| Some(output_script_label(is_hanji)),
        |is_hanji, document| document.set_bool(&keys::IS_HANJI_FIRST, is_hanji),
        |document| document.bool(&keys::IS_HANJI_FIRST),
    );
    output_row.set_sensitive(allows_swap(context.document));
    context.on_refresh(move |document| output_row.set_sensitive(allows_swap(document)));
    // Hàn-Lô lām: greys where the engine ignores it (Romanization Only, side
    // by side led by the romanization, TPS).
    let han_lo_row = context.switch_row_in(
        |row| output_group.add(row),
        StringKey::SettingsHanLoMixed,
        keys::IS_HAN_LO_MIXED_ENABLED,
    );
    han_lo_row.set_sensitive(context.document.allows_han_lo_mixed());
    context.on_refresh(move |document| {
        han_lo_row.set_sensitive(document.allows_han_lo_mixed());
    });
    let khinsiann_row = context.switch_row_in(
        |row| output_group.add(row),
        StringKey::SettingsKhinsiannInHanji,
        keys::IS_KHINSIANN_IN_HANJI_ENABLED,
    );
    khinsiann_row.set_sensitive(allows_khinsiann_in_hanji(context.document));
    context.on_refresh(move |document| {
        khinsiann_row.set_sensitive(allows_khinsiann_in_hanji(document));
    });
    context.choice_row(
        &output_group,
        StringKey::SettingsSyllableSeparator,
        SyllableSeparator::ALL,
        keys::SYLLABLE_SEPARATOR,
        SyllableSeparator::label_key,
    );
    // Nasal mark in POJ capitals (§53): a 2-state pop-up over the stored switch, ᴺ or ⁿ.
    let nasal_marker_labels = NASAL_MARKER_STYLES
        .iter()
        .map(|is_uppercase| {
            context
                .strings
                .resolve(nasal_marker_style_label(*is_uppercase))
                .to_owned()
        })
        .collect();
    context.picker_row(
        &output_group,
        StringKey::SettingsNasalMarkerUppercase,
        nasal_marker_labels,
        NASAL_MARKER_STYLES,
        context
            .document
            .bool(&keys::IS_NASAL_MARKER_UPPERCASE_ENABLED),
        |is_uppercase| Some(nasal_marker_style_label(is_uppercase)),
        |is_uppercase, document| {
            document.set_bool(&keys::IS_NASAL_MARKER_UPPERCASE_ENABLED, is_uppercase)
        },
        |document| document.bool(&keys::IS_NASAL_MARKER_UPPERCASE_ENABLED),
    );
    // Annotate in Brackets: greys where it has no effect (Romanization Only, TPS).
    let brackets_row = context.switch_row_in(
        |row| output_group.add(row),
        StringKey::SettingsOutputBothScripts,
        keys::OUTPUT_BOTH_SCRIPTS,
    );
    brackets_row.set_sensitive(context.document.allows_output_both_scripts());
    context.on_refresh(move |document| {
        brackets_row.set_sensitive(document.allows_output_both_scripts());
    });
    page.add(&output_group);

    // 5. Auto-Space section (greyed out under TPS).
    let auto_space_group = adw::PreferencesGroup::builder()
        .title(
            context
                .strings
                .resolve(StringKey::SettingsAutoSpaceSectionTitle),
        )
        .build();
    let auto_space_row = context.switch_row_in(
        |row| auto_space_group.add(row),
        StringKey::SettingsAutoSpace,
        keys::IS_AUTO_SPACE_ENABLED,
    );
    auto_space_row.set_sensitive(context.document.allows_auto_space());
    context.on_refresh(move |document| {
        auto_space_row.set_sensitive(document.allows_auto_space());
    });
    let han_lo_auto_space_row = context.switch_row_in(
        |row| auto_space_group.add(row),
        StringKey::SettingsHanLoAutoSpace,
        keys::IS_HAN_LO_AUTO_SPACE_ENABLED,
    );
    han_lo_auto_space_row.set_sensitive(context.document.allows_han_lo_auto_space());
    context.on_refresh(move |document| {
        han_lo_auto_space_row.set_sensitive(document.allows_han_lo_auto_space());
    });
    let han_lo_in_word_hyphen_row = context.switch_row_in(
        |row| auto_space_group.add(row),
        StringKey::SettingsHanLoInWordHyphen,
        keys::IS_HAN_LO_IN_WORD_HYPHEN_ENABLED,
    );
    han_lo_in_word_hyphen_row.set_sensitive(context.document.allows_han_lo_in_word_hyphen());
    context.on_refresh(move |document| {
        han_lo_in_word_hyphen_row.set_sensitive(document.allows_han_lo_in_word_hyphen());
    });
    page.add(&auto_space_group);

    // 6. Candidate Window section.
    let candidate_window_group = adw::PreferencesGroup::builder()
        .title(
            context
                .strings
                .resolve(StringKey::SettingsCandidateWindowSectionTitle),
        )
        .build();
    context.switch_row(
        &candidate_window_group,
        StringKey::SettingsCandidateWindow,
        keys::IS_CANDIDATE_WINDOW_ENABLED,
    );
    context.switch_row(
        &candidate_window_group,
        StringKey::SettingsLiteralRomanCandidate,
        keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED,
    );
    page.add(&candidate_window_group);

    // 7. Untitled Display Language group (excluded from Reset to Defaults).
    let language_group = adw::PreferencesGroup::new();
    let language_labels = DisplayLanguage::PICKER
        .iter()
        .map(|language| display_language_label(*language, context.strings))
        .collect();
    context.picker_row(
        &language_group,
        StringKey::SettingsDisplayLanguage,
        language_labels,
        &DisplayLanguage::PICKER,
        context.document.display_language(),
        |language| {
            (language == DisplayLanguage::System)
                .then_some(StringKey::SettingsDisplayLanguageAutomatic)
        },
        |language, document| document.set_string(&keys::DISPLAY_LANGUAGE, language.tag()),
        SettingsDocument::display_language,
    );
    page.add(&language_group);

    // 8. The running version and the download page (roadmap L10): the
    //    package manager updates the input method, so this row only says
    //    which build this is and where the others are.
    let version_group = adw::PreferencesGroup::new();
    let version_row = adw::ActionRow::builder()
        .title(context.strings.format(
            StringKey::DesktopUpdateCurrentVersionLabel,
            &[&env!("CARGO_PKG_VERSION")],
        ))
        .build();
    let download = gtk::Button::builder()
        .label(
            context
                .strings
                .resolve(StringKey::DesktopUpdateDownloadAction),
        )
        .valign(gtk::Align::Center)
        .build();
    let shell = context.shell.clone();
    download.connect_clicked(move |_| shell.open_url(WEBSITE_URL));
    version_row.add_suffix(&download);
    version_row.set_activatable_widget(Some(&download));
    version_group.add(&version_row);
    page.add(&version_group);

    // 9. Keeps the display language (#118: a reset must not switch the UI
    //    language) — `reset_general`'s own rule.
    context.reset_row(page, SettingsDocument::reset_general);
    context
}

fn allows_swap(document: &SettingsDocument) -> bool {
    document
        .choice(&keys::CANDIDATE_DISPLAY_MODE)
        .allows_swap_toggle()
}

fn allows_khinsiann_in_hanji(document: &SettingsDocument) -> bool {
    document.choice(&keys::CANDIDATE_DISPLAY_MODE).shows_hanji()
}
