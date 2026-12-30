//! One timed pass over the fixed keystrokes of `typing_latency_keys.json`,
//! through `session::process_key` over the shipped dictionaries and real
//! user-data stores. `tools/typing_latency.py` runs it and holds the budget.
//! The groups share the stores, so a later one sees what an earlier one taught.

use std::sync::Arc;
use std::time::{Duration, Instant};

use taigi_desktop_core::composing::{ContextToken, SystemClock};
use taigi_desktop_core::keys::{KeyEventSnapshot, KeyModifiers};
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::runtime::{DesktopRuntime, RuntimeParts};
use taigi_desktop_core::session::{begin_session, process_key, EngineState};
use taigi_desktop_core::settings::{keys, InputMode};
use taigi_desktop_storage::{LiveSettings, SettingsFileStore};
use test_support::process_usage;

/// Keystroke groups; `\n` is Enter. Drawn from `corpus/taigi-typing`.
const KEYSTROKES: &str = include_str!("typing_latency_keys.json");

const PLATFORM: DesktopPlatform = if cfg!(target_os = "windows") {
    DesktopPlatform::Windows
} else if cfg!(target_os = "macos") {
    DesktopPlatform::MacOS
} else {
    DesktopPlatform::Linux
};

#[derive(serde::Deserialize)]
struct Group {
    name: String,
    sentences: Vec<String>,
}

fn input_mode(group: &str) -> InputMode {
    match group {
        "tl" | "tl-digits" => InputMode::Tl,
        "poj" => InputMode::Poj,
        "tps" => InputMode::Tps,
        other => panic!("no input mode for keystroke group {other}"),
    }
}

/// The key as a US keyboard sends it.
fn key(character: char) -> KeyEventSnapshot {
    if character == '\n' {
        return KeyEventSnapshot::text("\r", KeyModifiers::NONE);
    }
    let shifted = character.is_ascii_uppercase() || "!@#$%^&*()_+{}|:\"<>?~".contains(character);
    let modifiers = if shifted {
        KeyModifiers::SHIFT
    } else {
        KeyModifiers::NONE
    };
    KeyEventSnapshot::text(&character.to_string(), modifiers)
}

#[test]
#[ignore = "timed; run through tools/typing_latency.py"]
fn typing_latency() {
    let out = std::env::var("TAIGI_LATENCY_OUT").expect("TAIGI_LATENCY_OUT names the result file");
    let groups: Vec<Group> = serde_json::from_str(KEYSTROKES).expect("keystrokes parse");
    let directory = tempfile::tempdir().expect("tempdir");
    let data = directory.path().join("data");
    std::fs::create_dir_all(&data).expect("data directory");
    let store = SettingsFileStore::new(directory.path());
    let dictionaries =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/dictionaries");
    let runtime = DesktopRuntime::new(RuntimeParts {
        settings: Arc::new(LiveSettings::new(store.clone())),
        settings_store: Some(Box::new(store)),
        data_directory: Some(data),
        dictionaries: Box::new(move || Some(dictionaries.clone())),
        dictionary_version: 1,
        system_locale: Box::new(|| "en-US".to_owned()),
        platform: PLATFORM,
        clock: Arc::new(SystemClock),
        sh_preedit_syllable_spaces: false,
    });

    let started_with = process_usage();
    let started = Instant::now();
    let setup = runtime.prepare_for_first_key();
    let setup_us = started.elapsed().as_secs_f64() * 1e6;
    assert!(setup.lexicon.is_some(), "the shipped dictionaries load");
    // The stores finish opening on the engine's own thread.
    std::thread::sleep(Duration::from_millis(500));

    let loaded = process_usage();

    let mut state = EngineState::default();
    let mut groups_us = serde_json::Map::new();
    let mut first_key_us = None;
    for group in &groups {
        runtime.update_settings("typing_latency", |document| {
            document.set_choice(&keys::INPUT_MODE, input_mode(&group.name));
        });
        begin_session(&runtime, &mut state);
        let mut keys_us = Vec::new();
        for character in group.sentences.iter().flat_map(|s| s.chars()) {
            let snapshot = key(character);
            let started = Instant::now();
            let reply = process_key(&runtime, ContextToken(1), &mut state, &snapshot);
            keys_us.push(started.elapsed().as_secs_f64() * 1e6);
            std::hint::black_box(&reply);
            // A group that stops composing would time keys nothing handles.
            assert!(reply.handled, "{}: {character:?} not handled", group.name);
        }
        first_key_us.get_or_insert(keys_us[0]);
        groups_us.insert(group.name.clone(), keys_us.into());
    }
    let used = process_usage();
    let result = serde_json::json!({
        "startup_us": setup_us + first_key_us.unwrap_or_default(),
        "groups_us": groups_us,
        "cpu_ms": used.cpu_ms - loaded.cpu_ms,
        "memory_bytes": used.memory_bytes - started_with.memory_bytes,
    });
    std::fs::write(out, result.to_string()).expect("write the result");
}
