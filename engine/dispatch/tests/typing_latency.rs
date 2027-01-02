//! One timed pass over the desktop benchmark's keystrokes, sent the way the
//! iOS and Android keyboards send them: each key is a request that changes the
//! composition (`Append` for the first key too, where iOS sends `Start`) and a
//! `FetchAtPos` for the candidate strip, both encoded bytes through `dispatch::process_request`, the function behind the Swift and JNI
//! bridges. `tools/typing_latency.py` runs it inside an iOS simulator and an
//! Android emulator and holds the budget.

use std::path::{Path, PathBuf};
use std::time::Instant;

use protos::engine::{
    composing_request, AppConfig, Append, AppendHyphen, CandidateMessage, CommitContinuous,
    CommitScript, ComposingResponse, FetchAtPos, NextWordContext, Reset, TpsKey,
};

mod common;
use common::{composing, open_user_data};
use test_support::process_usage;

const KEYSTROKES: &str =
    include_str!("../../../desktop/crates/taigi-desktop-soak/tests/typing_latency_keys.json");

/// The glyph on a phone's TPS board for the key a physical keyboard types it
/// with (`taigi-desktop-core` `keys/tps_layout.rs`); Space is itself.
const TPS_KEYS: &str = "1!qa2wsxeEdDcrRfvyYhn8*ikoOm.>,uUjJ9(lL0);-_pP/?tgbz4365#7^= ";
const TPS_GLYPHS: &str =
    "ㄅㆠㄆㄇㄉㄊㄋㄌㄍㆣㄎㄫㄏㄐㆢㄑㄒㄗㆡㄘㄙㄚㆩㄛㄜㆤㆥㆨㆦㆧㄝㄧㆪㄨㆫㄞㆮㄠㆯㄢㆰㄤㆲㆱㄣㆬㆭㄥㆴㆵㆻㆷˋ˪ˊ˫ˇ˙ˆ- ";

/// A fixed clock: what is learned, and so what every key does, repeats exactly.
const START_MS: i64 = 1_800_000_000_000;

struct Keyboard {
    config: AppConfig,
    now_ms: i64,
    candidates: Vec<CandidateMessage>,
    is_composing: bool,
}

impl Keyboard {
    /// One tap: change the composition, then fetch the strip while composing.
    fn tap(&mut self, method: composing_request::Method) {
        self.now_ms += 200;
        let reply = self.send(method);
        self.is_composing = reply.is_composing;
        self.candidates.clear();
        if self.is_composing {
            let fetched = self.send(composing_request::Method::FetchAtPos(FetchAtPos {
                now_ms: self.now_ms,
                ..FetchAtPos::default()
            }));
            self.candidates = fetched.continuous.unwrap_or_default().candidates;
        }
    }

    fn send(&self, method: composing_request::Method) -> ComposingResponse {
        let next_word = NextWordContext {
            generation: 1,
            now_ms: self.now_ms,
        };
        composing(self.config.clone(), 1, method, Some(next_word))
    }

    fn key(&self, character: char) -> composing_request::Method {
        if self.config.input_mode == "tps" {
            let index = TPS_KEYS.chars().position(|key| key == character);
            let glyph = index.and_then(|index| TPS_GLYPHS.chars().nth(index));
            return composing_request::Method::TpsKey(TpsKey {
                key: glyph.expect("a TPS key").to_string(),
            });
        }
        if character == '-' {
            return composing_request::Method::AppendHyphen(AppendHyphen {});
        }
        composing_request::Method::Append(Append {
            char: character.to_string(),
        })
    }

    /// A tap on the first candidate.
    fn pick(&self) -> composing_request::Method {
        let first = self.candidates.first().expect("a candidate to pick");
        composing_request::Method::CommitContinuous(CommitContinuous {
            consumed_bytes: first.consumed_span_end,
            syllable_count: first.syllable_count,
            canonical_text: first.display_text.clone(),
            association_tl: first.canonical_tl.clone(),
            hanji: first.hanji.clone(),
            script: CommitScript::Lead as i32,
            roman: first.roman.clone(),
            listing_token: None,
        })
    }
}

fn install_dictionaries(directory: &Path) {
    let file = |name: &str| directory.join(name).display().to_string();
    let paths = lexicon::LexiconPaths::validated(
        &file("dictionary.fst"),
        &file("dictionary.bin"),
        &file("association.bin"),
        &file("syllables.fst"),
        0,
    )
    .expect("the shipped dictionaries");
    lexicon::EngineHandle::install(paths).expect("the dictionaries install");
}

#[test]
#[ignore = "timed; run through tools/typing_latency.py"]
fn typing_latency() {
    let path = |name: &str| PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name}")));
    let out = path("TAIGI_LATENCY_OUT");
    let groups: serde_json::Value = serde_json::from_str(KEYSTROKES).expect("keystrokes parse");
    // Beside the result: an emulator's shell has no usable default temp folder.
    let data = tempfile::tempdir_in(out.parent().expect("a folder")).expect("tempdir");

    let started_with = process_usage();
    let started = Instant::now();
    install_dictionaries(&path("TAIGI_LATENCY_DICTIONARIES"));
    open_user_data(data.path());
    let setup_us = started.elapsed().as_secs_f64() * 1e6;

    let loaded = process_usage();

    let mut now_ms = START_MS;
    let mut groups_us = serde_json::Map::new();
    let mut first_key_us = None;
    for group in groups.as_array().expect("groups") {
        let name = group["name"].as_str().expect("name");
        let mut keyboard = Keyboard {
            config: AppConfig {
                input_mode: name.trim_end_matches("-digits").to_owned(),
                is_hanji_first: true,
                ..AppConfig::default()
            },
            now_ms,
            candidates: Vec::new(),
            is_composing: false,
        };
        keyboard.tap(composing_request::Method::Reset(Reset {}));
        let mut keys_us = Vec::new();
        let mut timed = |keyboard: &mut Keyboard, method| {
            let started = Instant::now();
            keyboard.tap(method);
            keys_us.push(started.elapsed().as_secs_f64() * 1e6);
        };
        for sentence in group["sentences"].as_array().expect("sentences") {
            for character in sentence.as_str().expect("text").chars() {
                if character != '\n' {
                    let method = keyboard.key(character);
                    timed(&mut keyboard, method);
                    // A key that composes nothing would time no lookup.
                    assert!(keyboard.is_composing, "{name}: {character:?} not composed");
                    continue;
                }
                while keyboard.is_composing {
                    let method = keyboard.pick();
                    timed(&mut keyboard, method);
                }
            }
        }
        now_ms = keyboard.now_ms;
        first_key_us.get_or_insert(keys_us[0]);
        groups_us.insert(name.to_owned(), keys_us.into());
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
