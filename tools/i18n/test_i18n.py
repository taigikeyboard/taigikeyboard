#!/usr/bin/env python3
# Tests for the i18n codegen core. Run: python3 tools/i18n/test_i18n.py

from __future__ import annotations  # keep `dict | None` annotations importable on system Python 3.9

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import i18n_lib
from i18n_lib import (
    DUPLICATE_KEY_ERROR,
    PRODUCTION_LANGUAGES,
    WINDOWS_INSTALLER_MESSAGES_FILE,
    build_outputs,
    inno_escape,
    kotlin_escape,
    l10n_accessor,
    load_namespace,
    res_name,
    string_key_const,
    swift_escape,
    validate_namespace,
    validate_production_completeness,
    xml_escape,
)


def _write_namespace(repo_root: Path, namespace: str, keys: dict) -> None:
    src_dir = repo_root / "i18n"
    src_dir.mkdir(parents=True, exist_ok=True)
    (src_dir / f"{namespace}.json").write_text(
        json.dumps({"namespace": namespace, "keys": keys}, ensure_ascii=False),
        encoding="utf-8",
    )


APP_NAME_VALUES = {
    "hanji": "台語齒盤",
    "tailo": "Khí-puânn",
    "poj": "Khí-pôaⁿ",
    "en": "TaigiKeyboard",
    "ja": "キーボード",
}


def _app_name_keys(values: dict = APP_NAME_VALUES) -> dict:
    # The key the macOS bundle name is read from, scoped the way production scopes it — the bundle
    # name is read by (namespace, key), NOT by a macOS platform scope, and a fixture claiming
    # otherwise would read as though scoping it were what makes the InfoPlist.strings appear.
    _namespace, key = i18n_lib.MACOS_BUNDLE_NAME_KEY
    return {key: _ios_key(values)}


def _write_app_name_namespace(repo_root: Path) -> None:
    # Every REAL source set carries this key, so a fixture that asserts on a production build has to.
    namespace, _key = i18n_lib.MACOS_BUNDLE_NAME_KEY
    _write_namespace(repo_root, namespace, _app_name_keys())


def _android_key(values: dict, placeholders: dict | None = None) -> dict:
    entry = {"scope": {"platforms": ["android"], "surfaces": ["host"]}, "values": values}
    if placeholders is not None:
        entry["placeholders"] = placeholders
    return entry


class NameTransformTest(unittest.TestCase):
    def test_res_name(self):
        self.assertEqual(res_name("settings", "inputMode"), "i18n_settings_inputMode")

    def test_string_key_const(self):
        self.assertEqual(string_key_const("settings", "inputMode"), "SETTINGS_INPUT_MODE")

    def test_l10n_accessor(self):
        self.assertEqual(l10n_accessor("settings", "inputMode"), "settingsInputMode")


class EscapingTest(unittest.TestCase):
    def test_xml_escape(self):
        self.assertEqual(xml_escape("a & b < c"), "a &amp; b &lt; c")
        self.assertEqual(xml_escape("@home"), "\\@home")

    def test_xml_escape_backslash(self):
        # A literal backslash must reach the Android resource parser as `\\`, and must be escaped
        # before the quote/newline rules so their introduced backslashes are not doubled.
        self.assertEqual(xml_escape("a\\b"), "a\\\\b")
        self.assertEqual(xml_escape('a\\"b'), 'a\\\\\\"b')

    def test_kotlin_escape(self):
        self.assertEqual(kotlin_escape('a"$b'), 'a\\"\\$b')

    def test_swift_escape(self):
        self.assertEqual(swift_escape('a"b'), 'a\\"b')
        self.assertEqual(swift_escape("a\\(b)"), "a\\\\(b)")
        self.assertEqual(swift_escape("a\nb"), "a\\nb")


class LoadNamespaceTest(unittest.TestCase):
    def test_rejects_duplicate_keys(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "dup.json"
            path.write_text('{"a": 1, "a": 2}', encoding="utf-8")
            with self.assertRaises(ValueError) as ctx:
                load_namespace(path)
            self.assertIn(DUPLICATE_KEY_ERROR, str(ctx.exception))


class ValidateTest(unittest.TestCase):
    def _validate(self, keys):
        validate_namespace("ns", {"namespace": "ns", "keys": keys}, Path("ns.json"))

    def test_missing_base_language(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"en": "x"})})

    def test_empty_value_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "字", "en": ""})})

    def test_unknown_language_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "字", "fr": "x"})})

    def test_placeholder_mismatch_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{a}", "en": "{b}"})})

    def test_declared_placeholder_mismatch_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{a}"}, placeholders={"b": "int"})})

    def test_bad_scope_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": {"scope": {"platforms": ["freebsd"], "surfaces": ["host"]}, "values": {"hanji": "字"}}})

    def test_halfwidth_comma_in_hanji_rejected(self):
        with self.assertRaisesRegex(ValueError, "full-width comma"):
            self._validate({"k": _android_key({"hanji": "拍開,才會收著", "en": "x"})})

    def test_halfwidth_comma_in_other_languages_allowed(self):
        # Romanization and the OS locales punctuate half-width; the rule is Hanji's alone.
        self._validate({"k": _android_key({"hanji": "拍開，才會收著", "en": "a, b", "tailo": "phah-khui, tsiah"})})

    def test_comma_between_digits_in_hanji_allowed(self):
        # A numeric separator is how a number is written, not how a sentence is punctuated.
        self._validate({"k": _android_key({"hanji": "上限 30,000 項", "en": "x"})})

    def test_comma_with_a_digit_on_only_one_side_in_hanji_rejected(self):
        # The exemption needs a digit on BOTH sides — a comma that merely touches a number is
        # still sentence punctuation.
        for text in ("上限 30,項", "上限 ,000 項"):
            with self.subTest(text=text):
                with self.assertRaisesRegex(ValueError, "full-width comma"):
                    self._validate({"k": _android_key({"hanji": text, "en": "x"})})

    def test_valid_passes(self):
        self._validate({"k": _android_key({"hanji": "字", "en": "x"})})

    def test_sentence_final_punctuation_missing_rejected(self):
        base = {"hanji": "這是說明。", "ja": "説明です。", "tailo": "Lē.", "poj": "Lē.", "en": "Example."}
        for lang, bad in (
            ("ja", "説明です"),
            ("tailo", "Lē"),
            ("poj", "Lē"),
            ("en", "Example"),
        ):
            with self.subTest(lang=lang):
                values = {**base, lang: bad}
                with self.assertRaisesRegex(ValueError, "sentence-final punctuation"):
                    self._validate({"k": _android_key(values)})

    def test_sentence_final_punctuation_allowed_endings(self):
        for end in ("。", "）", "」"):
            with self.subTest(ja_end=end):
                self._validate({"k": _android_key({"hanji": "這是說明。", "ja": f"説明{end}"})})
        for lang in ("tailo", "poj", "en"):
            for end in (".", "?", "!", ")", "\u201d", '"'):
                with self.subTest(lang=lang, end=end):
                    self._validate({"k": _android_key({"hanji": "這是說明。", lang: f"Example{end}"})})

    def test_sentence_final_punctuation_not_required_without_hanji_period(self):
        self._validate(
            {"k": _android_key({"hanji": "這是標題", "ja": "タイトル", "tailo": "Piau-tê", "poj": "Piau-tê", "en": "Title"})}
        )


class ProductionCompletenessTest(unittest.TestCase):
    # A fully-authored key: every production language present + non-empty. tailo/poj joined the roster
    # at promotion (R5-2 / R6-2), so a complete key now carries all five.
    _FULL = {"hanji": "字", "en": "x", "ja": "字", "tailo": "jī", "poj": "jī"}

    def _entries(self, values):
        return [("ns", "k", {"scope": {"platforms": ["android"], "surfaces": ["host"]}, "values": values})]

    def _without(self, lang):
        values = dict(self._FULL)
        del values[lang]
        return self._entries(values)

    def test_production_languages_roster_matches_platform_order(self):
        # CROSS-PLATFORM INVARIANT (INVARIANT_DISPLAY_LANGUAGE_PRODUCTION_ROSTER) — same set + order as the
        # platform productionLanguages rosters (ios DisplayLanguage.swift / android DisplayLanguage.kt §37).
        self.assertEqual(PRODUCTION_LANGUAGES, ("hanji", "en", "ja", "tailo", "poj"))

    def test_all_production_languages_passes(self):
        validate_production_completeness(self._entries(dict(self._FULL)))

    def test_missing_ja_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            validate_production_completeness(self._without("ja"))
        self.assertIn("ja", str(ctx.exception))

    def test_missing_en_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            validate_production_completeness(self._without("en"))
        self.assertIn("en", str(ctx.exception))

    def test_missing_tailo_rejected(self):
        # tailo joined the production roster (R5-2) — its absence now fails completeness.
        with self.assertRaises(ValueError) as ctx:
            validate_production_completeness(self._without("tailo"))
        self.assertIn("tailo", str(ctx.exception))

    def test_missing_poj_rejected(self):
        # poj joined the production roster (R6-2) — its absence now fails completeness.
        with self.assertRaises(ValueError) as ctx:
            validate_production_completeness(self._without("poj"))
        self.assertIn("poj", str(ctx.exception))

    def test_empty_production_value_rejected(self):
        values = dict(self._FULL)
        values["en"] = ""
        with self.assertRaises(ValueError):
            validate_production_completeness(self._entries(values))

    def test_build_outputs_enforces_when_flagged(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"k": _android_key({"hanji": "字", "en": "x"})})  # partial
            build_outputs(repo)  # default: completeness off -> partial fixture allowed
            with self.assertRaises(ValueError):
                build_outputs(repo, enforce_production_completeness=True)


class BuildOutputsTest(unittest.TestCase):
    def test_scope_filter_excludes_ios_only_and_emits_en(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "probe",
                {
                    "shared": _android_key({"hanji": "共用", "en": "Shared"}),
                    "iosOnly": {"scope": {"platforms": ["ios"], "surfaces": ["host"]}, "values": {"hanji": "iOS"}},
                },
            )
            outputs = build_outputs(repo)
            default_xml = outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"]
            self.assertIn("i18n_probe_shared", default_xml)
            self.assertNotIn("i18n_probe_iosOnly", default_xml)  # ios-only excluded from android
            # en value present -> values-en emitted; no ja -> no values-ja
            self.assertIn(f"{i18n_lib.ANDROID_RES_ROOT}/values-en/strings_i18n.xml", outputs)
            self.assertNotIn(f"{i18n_lib.ANDROID_RES_ROOT}/values-ja/strings_i18n.xml", outputs)
            self.assertIn("Shared", outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values-en/strings_i18n.xml"])

    def test_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"k": _android_key({"hanji": "字"})})
            self.assertEqual(build_outputs(repo), build_outputs(repo))

    def test_generated_map_partial_fixture_emits_tailo_only(self):
        # GeneratedMap path (tailo/poj have no OS locale): a fixture with tailo but no poj lands in both
        # platform maps, while poj stays empty. Neither value may leak into the iOS String Catalog.
        # This partial shape is exercised only by unit fixtures via the default (unenforced) build; the real
        # real source is held to tailo/poj completeness by validate_production_completeness (see below).
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"k": _ios_key({"hanji": "字", "tailo": "jī"})})
            outputs = build_outputs(repo)
            taigi_map = outputs[f"{i18n_lib.GEN_PKG_DIR}/GeneratedTaigiStrings.kt"]
            self.assertIn('StringKey.PROBE_K to "jī"', taigi_map)
            self.assertIn("private val poj: Map<StringKey, String> = emptyMap()", taigi_map)
            ios_map = outputs[f"{i18n_lib.IOS_GEN_DIR}/GeneratedTaigiStrings.swift"]
            self.assertIn('.probeK: "jī"', ios_map)
            self.assertIn("private static let poj: [StringKey: String] = [:]", ios_map)
            xcstrings = outputs[i18n_lib.IOS_XCSTRINGS]
            self.assertNotIn("nan-Latn-TW-x-tailo", xcstrings)
            self.assertNotIn("nan-Latn-TW-x-poj", xcstrings)

    def test_generated_map_emits_both_tailo_and_poj(self):
        # Authored as a lockstep pair (tailo + poj both hand-authored): both land in Kotlin and Swift maps,
        # while the iOS catalog stays native-language-only.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            # Distinct tailo/poj so the map is proven to carry the poj value, not a copy of tailo.
            _write_namespace(repo, "probe", {"k": _ios_key({"hanji": "字", "tailo": "tsuā", "poj": "chōa"})})
            outputs = build_outputs(repo)
            taigi_map = outputs[f"{i18n_lib.GEN_PKG_DIR}/GeneratedTaigiStrings.kt"]
            self.assertIn('StringKey.PROBE_K to "tsuā"', taigi_map)  # under `private val tailo`
            self.assertIn('StringKey.PROBE_K to "chōa"', taigi_map)  # under `private val poj`
            self.assertNotIn("emptyMap()", taigi_map)
            ios_map = outputs[f"{i18n_lib.IOS_GEN_DIR}/GeneratedTaigiStrings.swift"]
            self.assertIn('.probeK: "tsuā"', ios_map)
            self.assertIn('.probeK: "chōa"', ios_map)
            xcstrings = outputs[i18n_lib.IOS_XCSTRINGS]
            self.assertNotIn("nan-Latn-TW-x-tailo", xcstrings)
            self.assertNotIn("nan-Latn-TW-x-poj", xcstrings)


class GeneratedMapCompletenessTest(unittest.TestCase):
    def _build(self, values: dict) -> None:
        # Scoped to every platform because the production flag models the REAL source set, which each
        # platform draws from — a Swift platform scoped to nothing fails its own gate first and would
        # mask the language-completeness error these cases are about. Same reason the app-name key is
        # written: a real source set carries it, and its absence is its own error.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_app_name_namespace(repo)
            _write_namespace(repo, "probe", {"k": _all_platform_key(values)})
            build_outputs(repo, enforce_production_completeness=True)

    def test_tailo_without_poj_rejected(self):
        # tailo + poj are production languages, so a half-authored pair fails the single production gate:
        # poj missing -> "missing production language(s) ['poj']". (No separate lockstep gate.)
        with self.assertRaisesRegex(ValueError, "missing production language"):
            self._build({"hanji": "字", "tailo": "jī", "ja": "字", "en": "char"})

    def test_poj_without_tailo_rejected(self):
        with self.assertRaisesRegex(ValueError, "missing production language"):
            self._build({"hanji": "字", "poj": "jī", "ja": "字", "en": "char"})

    def test_both_present_passes(self):
        self._build({"hanji": "字", "tailo": "jī", "poj": "jī", "ja": "字", "en": "char"})

    def test_neither_present_rejected(self):
        # A key authoring neither tailo nor poj fails production completeness — every picker option must render.
        with self.assertRaisesRegex(ValueError, "missing production language"):
            self._build({"hanji": "字", "ja": "字", "en": "char"})


class InnoMessagesTest(unittest.TestCase):
    def test_inno_escape_newline_percent_and_positional_placeholders(self):
        self.assertEqual(inno_escape("100% done: {step}\nnext {other}", ["step", "other"]), "100%% done: %1%nnext %2")

    def test_installer_keys_emit_one_line_per_inno_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_app_name_namespace(repo)
            _write_namespace(
                repo,
                "desktop",
                {
                    "installerNote": {
                        "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                        "placeholders": {"step": "string"},
                        "values": {"hanji": "步驟：{step}", "tailo": "pōo-tsàu: {step}", "poj": "pō͘-chàu: {step}", "en": "Step: {step}", "ja": "手順: {step}"},
                    },
                    "plainKey": _all_platform_key({"hanji": "字", "tailo": "jī", "poj": "jī", "en": "x", "ja": "字"}),
                },
            )
            outputs = build_outputs(repo)
        messages = outputs[WINDOWS_INSTALLER_MESSAGES_FILE]
        self.assertIn("[CustomMessages]", messages)
        self.assertIn("chinesetraditional.installerNote=步驟：%1", messages)
        self.assertIn("english.installerNote=Step: %1", messages)
        self.assertIn("japanese.installerNote=手順: %1", messages)
        # Tâi-lô / POJ have no Inno base language; non-installer keys stay out of the fragment.
        self.assertNotIn("tailo", messages)
        self.assertNotIn("plainKey", messages)

    def test_no_installer_keys_emits_no_fragment(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_app_name_namespace(repo)
            _write_namespace(repo, "probe", {"k": _all_platform_key({"hanji": "字", "tailo": "jī", "poj": "jī", "en": "x", "ja": "字"})})
            self.assertNotIn(WINDOWS_INSTALLER_MESSAGES_FILE, build_outputs(repo))

    def test_plural_is_refused(self):
        # An unlowered plural arm would reach Messages.iss verbatim, where `{#…}` is an ISPP directive.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_app_name_namespace(repo)
            _write_namespace(
                repo,
                "desktop",
                {
                    "installerCount": {
                        "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                        "placeholders": {"step": "int"},
                        "values": {
                            "hanji": "{step} 步",
                            "tailo": "{step} pōo",
                            "poj": "{step} pō͘",
                            "en": "{step, plural, other {#Exec('calc.exe')}}",
                            "ja": "{step} 手順",
                        },
                    },
                },
            )
            with self.assertRaisesRegex(ValueError, "Windows installer"):
                build_outputs(repo)


class PlaceholderValidationTest(unittest.TestCase):
    def _validate(self, keys):
        validate_namespace("ns", {"namespace": "ns", "keys": keys}, Path("ns.json"))

    def test_format_key_requires_declaration(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{count} 項"})})

    def test_unknown_placeholder_type_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{count}"}, placeholders={"count": "banana"})})

    def test_keyword_placeholder_name_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{fun}"}, placeholders={"fun": "int"})})

    def test_swift_keyword_placeholder_name_rejected(self):
        # `default` is a legal Kotlin identifier but a Swift keyword; the placeholder becomes a Swift
        # function parameter, so it must be rejected for the iOS emitter (Codex post-impl).
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "{default}"}, placeholders={"default": "int"})})

    def test_declared_but_unused_rejected(self):
        with self.assertRaises(ValueError):
            self._validate({"k": _android_key({"hanji": "no placeholder"}, placeholders={"count": "int"})})

    def test_translation_reorder_allowed(self):
        # en reorders the two placeholders vs base; allowed because substitution is by name.
        self._validate({"k": _android_key({"hanji": "{a} {b}", "en": "{b} {a}"}, placeholders={"a": "int", "b": "int"})})

    def test_valid_format_key_passes(self):
        self._validate({"k": _android_key({"hanji": "{imported} ok {skipped}"}, placeholders={"imported": "int", "skipped": "int"})})


class FormatEmitTest(unittest.TestCase):
    def test_named_to_positional_reorder_and_typed_signature(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "probe",
                {
                    "imp": _android_key(
                        {"hanji": "{imported} ok {skipped}", "en": "{skipped} dup {imported}"},
                        placeholders={"imported": "int", "skipped": "int"},
                    ),
                },
            )
            outputs = build_outputs(repo)
            default_xml = outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"]
            self.assertIn("%1$d ok %2$d", default_xml)
            # Reorder maps by name: skipped stays %2$d, imported stays %1$d even though en flips order.
            en_xml = outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values-en/strings_i18n.xml"]
            self.assertIn("%2$d dup %1$d", en_xml)
            formats = outputs[f"{i18n_lib.GEN_PKG_DIR}/StringResolverFormats.kt"]
            self.assertIn("fun StringResolver.probeImp(imported: Int, skipped: Int): String", formats)
            self.assertIn("formatString(StringKey.PROBE_IMP, imported, skipped)", formats)
            # A format key must NOT get a plain L10n getter (would leak the raw template).
            self.assertNotIn("probeImp", outputs[f"{i18n_lib.GEN_PKG_DIR}/L10n.kt"])

    def test_literal_percent_escaped_in_format_key(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"pct": _android_key({"hanji": "{count}% done"}, placeholders={"count": "int"})})
            outputs = build_outputs(repo)
            self.assertIn("%1$d%% done", outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"])

    def test_plain_key_percent_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"k": _android_key({"hanji": "100% sure"})})
            outputs = build_outputs(repo)
            self.assertIn("100% sure", outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"])

    def test_no_format_keys_emits_placeholder_comment(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"k": _android_key({"hanji": "字"})})
            formats = build_outputs(repo)[f"{i18n_lib.GEN_PKG_DIR}/StringResolverFormats.kt"]
            self.assertIn("No format-arg keys", formats)
            self.assertNotIn("import", formats)  # no unused imports when there are no accessors


def _ios_key(values: dict, placeholders: dict | None = None, comment: str | None = None) -> dict:
    entry = {"scope": {"platforms": ["android", "ios"], "surfaces": ["host"]}, "values": values}
    if placeholders is not None:
        entry["placeholders"] = placeholders
    if comment is not None:
        entry["comment"] = comment
    return entry


def _build_probe_outputs(keys, namespace="probe") -> dict:
    """Generate every artifact from one throwaway namespace — the shape every emitter test needs."""
    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp)
        _write_namespace(repo, namespace, keys)
        return build_outputs(repo)


class IOSEmitTest(unittest.TestCase):
    _outputs = staticmethod(_build_probe_outputs)

    def test_xcstrings_source_language_is_native_english(self):
        catalog = json.loads(
            self._outputs({"k": _ios_key({"hanji": "字", "en": "Character"})})[i18n_lib.IOS_XCSTRINGS]
        )
        self.assertEqual(catalog["sourceLanguage"], "en")

    def test_xcstrings_keyed_by_res_name_with_only_native_authored_langs(self):
        catalog = json.loads(self._outputs({"k": _ios_key({"hanji": "字"}, comment="c")})[i18n_lib.IOS_XCSTRINGS])
        unit = catalog["strings"]["i18n_probe_k"]
        self.assertEqual(unit["comment"], "c")
        self.assertEqual(unit["localizations"], {})
        ios_map = self._outputs({"k": _ios_key({"hanji": "字"})})[
            f"{i18n_lib.IOS_GEN_DIR}/GeneratedTaigiStrings.swift"
        ]
        self.assertIn('.probeK: "字"', ios_map)

    def test_xcstrings_authored_language_uses_bcp47_tag(self):
        catalog = json.loads(self._outputs({"k": _ios_key({"hanji": "字", "en": "Word"})})[i18n_lib.IOS_XCSTRINGS])
        self.assertIn("en", catalog["strings"]["i18n_probe_k"]["localizations"])

    def test_xcstrings_never_emits_product_language_bundle_tags(self):
        outputs = self._outputs(
            {"k": _ios_key({"hanji": "字", "tailo": "jī", "poj": "jī", "en": "Word", "ja": "字"})}
        )
        xcstrings = outputs[i18n_lib.IOS_XCSTRINGS]
        self.assertNotIn("nan-Hant-TW", xcstrings)
        self.assertNotIn("nan-Latn-TW-x-tailo", xcstrings)
        self.assertNotIn("nan-Latn-TW-x-poj", xcstrings)
        self.assertEqual(set(json.loads(xcstrings)["strings"]["i18n_probe_k"]["localizations"]), {"en", "ja"})

    def test_ios_scope_filter_excludes_android_only(self):
        outputs = self._outputs(
            {
                "shared": _ios_key({"hanji": "共用"}),
                "androidOnly": {"scope": {"platforms": ["android"], "surfaces": ["host"]}, "values": {"hanji": "A"}},
            },
        )
        string_key_swift = outputs[f"{i18n_lib.IOS_GEN_DIR}/StringKey.swift"]
        self.assertIn('case probeShared = "i18n_probe_shared"', string_key_swift)
        self.assertNotIn("androidOnly", string_key_swift)  # android-only key absent from iOS catalog

    def test_ios_format_uses_lld_and_int64_cast(self):
        # iOS %lld (Swift Int is 64-bit) + Int64() cast — NOT Android's %d.
        outputs = self._outputs(
            {"imp": _ios_key({"hanji": "{imported} ok {skipped}"}, placeholders={"imported": "int", "skipped": "int"})},
        )
        generated_map = outputs[f"{i18n_lib.IOS_GEN_DIR}/GeneratedTaigiStrings.swift"]
        self.assertIn('.probeImp: "%1$lld ok %2$lld"', generated_map)
        formats = outputs[f"{i18n_lib.IOS_GEN_DIR}/StringResolverFormats.swift"]
        self.assertIn("func probeImp(imported: Int, skipped: Int) -> String", formats)
        self.assertIn("format(.probeImp, Int64(imported), Int64(skipped))", formats)
        # Android side stays %d in the same build.
        self.assertIn("%1$d ok %2$d", outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"])

    def test_ios_no_format_keys_emits_comment(self):
        formats = self._outputs({"k": _ios_key({"hanji": "字"})})[f"{i18n_lib.IOS_GEN_DIR}/StringResolverFormats.swift"]
        self.assertIn("No format-arg keys", formats)
        self.assertNotIn("extension StringResolver", formats)


class PlaceholderTypeTest(unittest.TestCase):
    _outputs = staticmethod(_build_probe_outputs)

    def test_placeholder_type_vocabulary(self):
        # Adding a type here changes every platform's accessor signature and format spec, so the
        # roster is pinned rather than left to whatever a caller happens to declare.
        self.assertEqual(set(i18n_lib.PLACEHOLDER_TYPES), {"int", "string"})

    def test_string_placeholder_emits_a_string_arg_with_no_cast(self):
        # `string` exists for text the product does not author — a store's own error description —
        # so the punctuation around it is authored per language instead of concatenated in code.
        # Kotlin takes `%s`; Swift takes `%@` and, unlike `int`, needs no widening cast.
        outputs = self._outputs(
            {
                "why": {
                    "scope": {"platforms": ["android", "ios", "macos"], "surfaces": ["host"]},
                    "placeholders": {"reason": "string"},
                    "values": {
                        "hanji": "失敗({reason})",
                        "tailo": "sit-pāi({reason})",
                        "poj": "sit-pāi({reason})",
                        "en": "failed ({reason})",
                        "ja": "失敗（{reason}）",
                    },
                }
            },
        )
        for gen_dir in (i18n_lib.IOS_GEN_DIR, i18n_lib.MACOS_GEN_DIR):
            formats = outputs[f"{gen_dir}/StringResolverFormats.swift"]
            self.assertIn("func probeWhy(reason: String) -> String", formats)
            self.assertIn("format(.probeWhy, reason)", formats)
        kotlin = outputs[f"{i18n_lib.GEN_PKG_DIR}/StringResolverFormats.kt"]
        self.assertIn("reason: String", kotlin)
        # Each language keeps its own punctuation around the spec — the whole reason the reason is
        # a placeholder rather than something the call site concatenates.
        macos_map = outputs[f"{i18n_lib.MACOS_GEN_DIR}/GeneratedStrings.swift"]
        self.assertIn('.probeWhy: "失敗(%1$@)"', macos_map)
        self.assertIn('.probeWhy: "failed (%1$@)"', macos_map)
        self.assertIn('.probeWhy: "失敗（%1$@）"', macos_map)


def _all_platform_key(values: dict, placeholders: dict | None = None) -> dict:
    entry = {"scope": {"platforms": ["android", "ios", "macos", "windows", "linux", "web"], "surfaces": ["host"]}, "values": values}
    if placeholders is not None:
        entry["placeholders"] = placeholders
    return entry


def _bundle_name_outputs(app_name_values: dict = APP_NAME_VALUES) -> dict:
    namespace, _key = i18n_lib.MACOS_BUNDLE_NAME_KEY
    return _build_probe_outputs(_app_name_keys(app_name_values), namespace=namespace)


class MacOSBundleNameTest(unittest.TestCase):
    # The bundle's own name, which macOS resolves from `.lproj/InfoPlist.strings` by SYSTEM language —
    # a different mechanism from every other string here, which the app's own picker resolves.
    def _strings(self, outputs, lproj: str) -> str:
        return outputs[f"{i18n_lib.MACOS_APP_DIR}/{lproj}.lproj/InfoPlist.strings"]

    def test_every_system_language_gets_both_plist_keys_in_its_own_language(self):
        # The reported bug: a Traditional-Chinese Mac read the untranslated CFBundleName. Apple
        # documents no order of preference between the two keys for a Text Input Source, so both are
        # written rather than depending on an undocumented implementation detail.
        outputs = _bundle_name_outputs()
        for lang, lproj in i18n_lib.MACOS_BUNDLE_LOCALIZATIONS.items():
            for plist_key in i18n_lib.MACOS_BUNDLE_NAME_PLIST_KEYS:
                self.assertIn(f'"{plist_key}" = "{APP_NAME_VALUES[lang]}";', self._strings(outputs, lproj))

    def test_no_lproj_for_a_language_no_mac_can_be_set_to(self):
        # Tâi-lô and Pe̍h-ōe-jī are product display languages with no OS locale, so a system language
        # can never select them — an `.lproj` for either would be a directory nothing ever reads.
        localization_paths = [path for path in _bundle_name_outputs() if path.startswith(f"{i18n_lib.MACOS_APP_DIR}/")]
        self.assertEqual(
            sorted(localization_paths),
            sorted(
                f"{i18n_lib.MACOS_APP_DIR}/{lproj}.lproj/InfoPlist.strings"
                for lproj in i18n_lib.MACOS_BUNDLE_LOCALIZATIONS.values()
            ),
        )

    def test_value_is_escaped_as_a_strings_literal(self):
        strings = self._strings(_bundle_name_outputs({**APP_NAME_VALUES, "hanji": 'a"b\\c'}), "zh-Hant")
        self.assertIn(r'"CFBundleName" = "a\"b\\c";', strings)

    def test_source_without_the_app_name_key_emits_nothing(self):
        # Unit fixtures author their own tiny namespaces and must not all have to declare a Home tab.
        outputs = _build_probe_outputs({"k": _all_platform_key({"hanji": "字"})})
        self.assertFalse([path for path in outputs if path.startswith(f"{i18n_lib.MACOS_APP_DIR}/")])

    def test_windows_gets_the_same_name_per_ui_language_as_a_string_table_source(self):
        # Windows' `.lproj` twin: the DLL's STRINGTABLE, one block per UI language, same values.
        source = _bundle_name_outputs()[i18n_lib.WINDOWS_PRODUCT_NAME_FILE]
        self.assertIn("pub const PRODUCT_NAMES: &[(u16, &str)] = &[", source)
        for lang, langid in i18n_lib.WINDOWS_PRODUCT_NAME_LANGIDS.items():
            self.assertIn(f'(0x{langid:04X}, "{APP_NAME_VALUES[lang]}"),', source)
        self.assertEqual(
            set(i18n_lib.WINDOWS_PRODUCT_NAME_LANGIDS), set(i18n_lib.MACOS_BUNDLE_LOCALIZATIONS),
            "the two desktop platforms name the input method in the same set of system languages",
        )

    def test_windows_product_name_is_escaped_as_a_rust_literal(self):
        source = _bundle_name_outputs({**APP_NAME_VALUES, "hanji": 'a"b\\c'})[i18n_lib.WINDOWS_PRODUCT_NAME_FILE]
        self.assertIn(r'(0x0404, "a\"b\\c"),', source)

    def test_source_without_the_app_name_key_emits_no_windows_product_names(self):
        outputs = _build_probe_outputs({"k": _all_platform_key({"hanji": "字"})})
        self.assertNotIn(i18n_lib.WINDOWS_PRODUCT_NAME_FILE, outputs)

    def test_cli_build_without_the_app_name_key_fails_naming_it(self):
        # The same absence in a REAL build would ship a bundle whose input source silently falls back
        # to the untranslated name in every system language.
        namespace, key = i18n_lib.MACOS_BUNDLE_NAME_KEY
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, namespace, {"somethingElse": _all_platform_key(APP_NAME_VALUES)})
            with self.assertRaises(ValueError) as raised:
                build_outputs(repo, enforce_production_completeness=True)
        self.assertIn(f"{namespace}:{key}", str(raised.exception))


class MacOSEmitTest(unittest.TestCase):
    _outputs = staticmethod(_build_probe_outputs)

    def test_valid_platforms_roster(self):
        # The scope vocabulary is the platform roster; a new platform must be added here first.
        self.assertEqual(i18n_lib.VALID_PLATFORMS, {"ios", "android", "macos", "windows", "linux", "web"})

    def test_map_carries_every_production_language(self):
        # The whole point of the macOS shape: en/ja resolve from the generated map too, because the
        # package ships no string catalog and no .lproj bundles. Every language gets a DISTINCT
        # sentinel so a map wired to the wrong language cannot pass.
        outputs = self._outputs(
            {
                "k": _all_platform_key(
                    {"hanji": "字", "tailo": "jī-tailo", "poj": "jī-poj", "en": "Word", "ja": "文字"},
                )
            },
        )
        macos_map = outputs[f"{i18n_lib.MACOS_GEN_DIR}/GeneratedStrings.swift"]
        for case, value in (
            ("hanji", "字"),
            ("tailo", "jī-tailo"),
            ("poj", "jī-poj"),
            ("japanese", "文字"),
            ("english", "Word"),
        ):
            # Assert the value sits under ITS OWN map, not merely somewhere in the file.
            declaration = f"    private static let {case}: [StringKey: String] = [\n"
            self.assertIn(declaration, macos_map)
            body = macos_map.split(declaration, 1)[1].split("    ]", 1)[0]
            self.assertIn(f'.probeK: "{value}",', body)
            self.assertIn(f"        case .{case}: {case}[key]", macos_map)
        # `.system` is a selection policy with no strings — the lookup must not answer for it.
        self.assertIn("case .system: nil", macos_map)

    def test_map_language_roster_is_derived_from_the_production_roster(self):
        # Promoting a sixth production language must reach the macOS map automatically: a hand-kept
        # second roster would leave that language resolving to the Hanji fallback with every gate green.
        self.assertEqual([lang for lang, _case in i18n_lib.MACOS_MAP_LANGUAGES], list(PRODUCTION_LANGUAGES))

    def test_map_emits_empty_dictionary_for_an_unauthored_language(self):
        macos_map = self._outputs({"k": _all_platform_key({"hanji": "字"})})[
            f"{i18n_lib.MACOS_GEN_DIR}/GeneratedStrings.swift"
        ]
        self.assertIn("private static let english: [StringKey: String] = [:]", macos_map)

    def test_scope_filtering_is_three_way(self):
        outputs = self._outputs(
            {
                "shared": _all_platform_key({"hanji": "共用"}),
                "macosOnly": {"scope": {"platforms": ["macos"], "surfaces": ["host"]}, "values": {"hanji": "M"}},
                "iosOnly": {"scope": {"platforms": ["ios"], "surfaces": ["host"]}, "values": {"hanji": "I"}},
                "androidOnly": {"scope": {"platforms": ["android"], "surfaces": ["host"]}, "values": {"hanji": "A"}},
            },
        )
        macos_keys = outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift"]
        ios_keys = outputs[f"{i18n_lib.IOS_GEN_DIR}/StringKey.swift"]
        android_xml = outputs[f"{i18n_lib.ANDROID_RES_ROOT}/values/strings_i18n.xml"]

        self.assertIn("probeShared", macos_keys)
        self.assertIn("probeMacosOnly", macos_keys)
        self.assertNotIn("probeIosOnly", macos_keys)
        self.assertNotIn("probeAndroidOnly", macos_keys)

        self.assertIn("probeIosOnly", ios_keys)
        self.assertNotIn("probeMacosOnly", ios_keys)

        self.assertIn("i18n_probe_shared", android_xml)
        self.assertNotIn("i18n_probe_macosOnly", android_xml)

    def test_adding_macos_scope_leaves_ios_and_android_artifacts_byte_identical(self):
        # Scoping an existing key to macOS must be additive: the guarantee that lets PR-by-PR macOS
        # adoption never touch a shipped iOS or Android string.
        keys = {"k": _ios_key({"hanji": "字", "en": "Word"})}
        before = self._outputs(keys)
        after = self._outputs({"k": _all_platform_key({"hanji": "字", "en": "Word"})})
        for path, content in before.items():
            if path.startswith(i18n_lib.MACOS_GEN_DIR) or path in (i18n_lib.WINDOWS_GEN_FILE, i18n_lib.WEB_STRINGS_FILE):
                continue  # the desktop and web artifacts are exactly what the added scope is supposed to change
            self.assertEqual(after[path], content, path)

    def test_format_accessor_reuses_the_swift_facet(self):
        # IOSEmitTest already pins the %lld + Int64 lowering itself; the macOS delta is that the SAME
        # facet reaches the macOS artifacts rather than Android's %d.
        outputs = self._outputs(
            {
                "imp": _all_platform_key(
                    {"hanji": "{imported} ok {skipped}"},
                    placeholders={"imported": "int", "skipped": "int"},
                )
            },
        )
        self.assertIn('.probeImp: "%1$lld ok %2$lld"', outputs[f"{i18n_lib.MACOS_GEN_DIR}/GeneratedStrings.swift"])
        self.assertIn(
            "format(.probeImp, Int64(imported), Int64(skipped))",
            outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringResolverFormats.swift"],
        )

    def test_plural_accessor_names_the_generated_map_as_the_fallback_source(self):
        # Same runtime arm-selection as iOS, but the comment must not claim a catalog macOS has not got.
        entry = {
            "scope": {"platforms": ["ios", "macos"], "surfaces": ["host"]},
            "values": _PLURAL_VALUES,
            "placeholders": _PLURAL_PLACEHOLDERS,
        }
        outputs = self._outputs({"imp": entry})
        macos_formats = outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringResolverFormats.swift"]
        self.assertIn("customDict == 1 ?", macos_formats)
        self.assertIn("the generated map holds the 'other' fallback", macos_formats)
        self.assertIn("the catalog holds the 'other' fallback", outputs[f"{i18n_lib.IOS_GEN_DIR}/StringResolverFormats.swift"])

    def test_no_macos_keys_still_emits_the_same_file_set(self):
        # The artifact LIST must not depend on how keys are scoped — check.py compares a fixed set of
        # paths, so a platform dropping out of the map would silently stop being gated. What those
        # files contain when the scope is empty is a separate contract; see the production gate below.
        scoped = set(self._outputs({"k": _all_platform_key({"hanji": "字"})}))
        unscoped = set(self._outputs({"k": _ios_key({"hanji": "字"})}))
        self.assertEqual(scoped, unscoped)
        self.assertIn(f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift", unscoped)

    def test_production_build_rejects_a_swift_platform_with_no_keys(self):
        # `enum StringKey: String {}` is not legal Swift ("an enum with no cases cannot declare a raw
        # type"), so an empty Swift scope would emit a package that cannot compile. Fail at generate
        # time, naming the cause. Unit fixtures scope keys to one platform at a time on purpose, so
        # this fires only under the production flag the real CLI passes.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "probe",
                {"k": _android_key({lang: "x" for lang in PRODUCTION_LANGUAGES})},
            )
            with self.assertRaises(ValueError) as ctx:
                build_outputs(repo, enforce_production_completeness=True)
            self.assertIn("no key is scoped to 'ios'", str(ctx.exception))


class WebEmitTest(unittest.TestCase):
    _outputs = staticmethod(_build_probe_outputs)

    def _export(self, keys, name: str):
        text = self._outputs(keys)[i18n_lib.WEB_STRINGS_FILE]
        marker = f"export const {name} = "
        start = text.index(marker) + len(marker)
        value, _end = json.JSONDecoder().raw_decode(text, start)
        return value

    def _strings(self, keys):
        return self._export(keys, "STRINGS")

    def _captions(self, keys):
        return self._export(keys, "CAPTIONS")

    def _web_key(self, values, **extra):
        return {"scope": {"platforms": ["web"], "surfaces": ["host"]}, "values": values, **extra}

    def test_only_web_keys_are_emitted_per_language(self):
        strings = self._strings(
            {
                "shown": self._web_key({"hanji": "字", "en": "Word"}),
                "macosOnly": {"scope": {"platforms": ["macos"], "surfaces": ["host"]}, "values": {"hanji": "M"}},
            },
        )
        self.assertEqual(set(strings), set(i18n_lib.PRODUCTION_LANGUAGES))
        self.assertEqual(strings["hanji"], {"probe.shown": "字"})
        self.assertEqual(strings["en"], {"probe.shown": "Word"})
        self.assertEqual(strings["ja"], {})

    def test_placeholders_stay_as_authored(self):
        strings = self._strings(
            {"failed": self._web_key({"hanji": "失敗：{text}"}, placeholders={"text": "string"})},
        )
        self.assertEqual(strings["hanji"]["probe.failed"], "失敗：{text}")

    def test_plural_is_refused(self):
        key = self._web_key(
            {"hanji": "{count} 字", "en": "{count, plural, one {# word} other {# words}}"},
            placeholders={"count": "int"},
        )
        with self.assertRaisesRegex(ValueError, "plural"):
            self._strings({"counted": key})


class GlobalValidationTest(unittest.TestCase):
    def test_duplicate_accessor_across_namespaces_rejected(self):
        # l10n_accessor("common","fooBar") == l10n_accessor("commonFoo","bar") == "commonFooBar".
        # Both keys are valid lowerCamelCase per-namespace, so only the cross-namespace global check
        # catches the collision that would emit two identical Swift cases / Kotlin vals.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "common", {"fooBar": _android_key({"hanji": "1"})})
            _write_namespace(repo, "commonFoo", {"bar": _android_key({"hanji": "2"})})
            with self.assertRaises(ValueError) as ctx:
                build_outputs(repo)
            self.assertIn("duplicate accessor", str(ctx.exception))


def _plural_key(values: dict, placeholders: dict) -> dict:
    # A format key scoped to both platforms so the Kotlin AND Swift format emitters both produce it.
    return {"scope": {"platforms": ["android", "ios"], "surfaces": ["host"]}, "values": values, "placeholders": placeholders}


# A two-count plural message: each count selects its own one/other arm independently.
_PLURAL_VALUES = {
    "hanji": "匯入 {customDict} 自訂、{frequency} 詞頻",
    "en": "Imported {customDict, plural, one {# custom entry} other {# custom entries}}, "
    "{frequency, plural, one {# frequency record} other {# frequency records}}",
}
_PLURAL_PLACEHOLDERS = {"customDict": "int", "frequency": "int"}


class PluralParseTest(unittest.TestCase):
    def test_flat_message_parses_to_lit_and_arg(self):
        self.assertEqual(
            i18n_lib.parse_message("a {x} b"),
            [("lit", "a "), ("arg", "x"), ("lit", " b")],
        )

    def test_plural_parses_arms_and_hash_is_the_count(self):
        nodes = i18n_lib.parse_message("{n, plural, one {# item} other {# items}}")
        self.assertEqual(nodes[0][0], "plural")
        self.assertEqual(nodes[0][1], "n")
        # `#` inside an arm lowers to the plural's own count argument.
        self.assertEqual(nodes[0][2]["one"], [("arg", "n"), ("lit", " item")])
        self.assertEqual(nodes[0][2]["other"], [("arg", "n"), ("lit", " items")])

    def test_names_in_order_collects_plural_names(self):
        names = i18n_lib._placeholder_names_in_order(_PLURAL_VALUES["en"])
        self.assertEqual(names, ["customDict", "frequency"])

    def test_missing_other_arm_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            i18n_lib.parse_message("{n, plural, one {# item}}")
        self.assertIn("other", str(ctx.exception))

    def test_unsupported_category_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            i18n_lib.parse_message("{n, plural, many {# items} other {# items}}")
        self.assertIn("category", str(ctx.exception))

    def test_nested_placeholder_in_arm_rejected(self):
        with self.assertRaises(ValueError):
            i18n_lib.parse_message("{n, plural, one {# {x}} other {# items}}")

    def test_non_plural_argument_keyword_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            i18n_lib.parse_message("{n, select, other {x}}")
        self.assertIn("plural", str(ctx.exception))

    def test_icu_quoted_brace_rejected(self):
        # `'{n}'` is ICU quoting (literal braces); unsupported, must raise rather than mis-parse.
        with self.assertRaises(ValueError) as ctx:
            i18n_lib.parse_message("a '{n}' b")
        self.assertIn("quoting", str(ctx.exception))

    def test_icu_quoted_hash_in_arm_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            i18n_lib.parse_message("{n, plural, one {'#' item} other {# items}}")
        self.assertIn("quoting", str(ctx.exception))

    def test_lone_apostrophe_in_prose_is_literal(self):
        # A lone apostrophe (not beginning ICU quoting) stays literal — real copy has `user's`.
        self.assertEqual(i18n_lib.parse_message("user's data"), [("lit", "user's data")])


class PluralValidateTest(unittest.TestCase):
    def _validate(self, keys: dict) -> None:
        validate_namespace("probe", {"namespace": "probe", "keys": keys}, Path("probe.json"))

    def test_translation_plural_with_flat_base_passes(self):
        self._validate({"k": _plural_key(_PLURAL_VALUES, _PLURAL_PLACEHOLDERS)})

    def test_plural_in_base_language_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            self._validate({"k": _plural_key({"hanji": "{n, plural, one {#} other {#}}"}, {"n": "int"})})
        self.assertIn("must not use plural", str(ctx.exception))


class PluralEmitTest(unittest.TestCase):
    def _outputs(self) -> dict:
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "probe", {"imp": _plural_key(_PLURAL_VALUES, _PLURAL_PLACEHOLDERS)})
            return build_outputs(repo)

    def test_android_resource_holds_other_arm(self):
        # Native resources render the `other` arm — the runtime fallback the typed accessor overrides.
        en_xml = self._outputs()[f"{i18n_lib.ANDROID_RES_ROOT}/values-en/strings_i18n.xml"]
        self.assertIn("%1$d custom entries, %2$d frequency records", en_xml)
        self.assertNotIn("plural", en_xml)
        self.assertNotIn("custom entry,", en_xml)  # the singular arm never reaches the resource

    def test_kotlin_accessor_selects_arm_by_language_and_count(self):
        formats = self._outputs()[f"{i18n_lib.GEN_PKG_DIR}/StringResolverFormats.kt"]
        self.assertIn("if (displayLanguage == DisplayLanguage.ENGLISH)", formats)
        # Each count selects its own arm independently (assert the 1st AND 2nd placeholder).
        self.assertIn('(if (customDict == 1) "%1\\$d custom entry" else "%1\\$d custom entries")', formats)
        self.assertIn('(if (frequency == 1) "%2\\$d frequency record" else "%2\\$d frequency records")', formats)
        self.assertIn("formatTemplate(", formats)
        self.assertIn("formatString(StringKey.PROBE_IMP, customDict, frequency)", formats)  # else fallback
        self.assertIn("import com.siansiansu.taigikeyboard.i18n.DisplayLanguage", formats)
        self.assertIn("import com.siansiansu.taigikeyboard.i18n.formatTemplate", formats)

    def test_swift_accessor_selects_arm_by_language_and_count(self):
        formats = self._outputs()[f"{i18n_lib.IOS_GEN_DIR}/StringResolverFormats.swift"]
        self.assertIn("if language == .english", formats)
        # Each count selects its own arm independently (assert the 1st AND 2nd placeholder).
        self.assertIn('(customDict == 1 ? "%1$lld custom entry" : "%1$lld custom entries")', formats)
        self.assertIn('(frequency == 1 ? "%2$lld frequency record" : "%2$lld frequency records")', formats)
        self.assertIn("formatTemplate(", formats)
        self.assertIn("format(.probeImp, Int64(customDict), Int64(frequency))", formats)  # default fallback

    def test_plural_authored_for_non_english_rejected(self):
        # Only English carries a plural selector (CLDR en: n == 1); a plural in another language would
        # silently apply the wrong rule, so the codegen rejects it loudly.
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "probe",
                {"imp": _plural_key({"hanji": "{n} x", "ja": "{n, plural, one {#} other {#}}"}, {"n": "int"})},
            )
            with self.assertRaises(ValueError) as ctx:
                build_outputs(repo)
            self.assertIn("only English", str(ctx.exception))


# In-app content (i18n/content/*.json) is a nested tree with its OWN schema, separate from the flat
# i18n/*.json namespaces and NOT emitted by `make i18n` (the codegen glob is non-recursive — i18n_lib.py
# scans i18n/*.json only, so the i18n/content/ subfolder is skipped); the platforms decode it directly.
# The constants below mirror the iOS/Android LocalizedContentText model.
CONTENT_FILES = ["i18n/content/features.json", "i18n/content/faq.json"]
EXPECTED_CONTENT_LANGS = {"hanji", "tailo", "poj", "en", "ja"}
EXPECTED_CONTENT_STRING_COUNT = 82


def _content_canonical(doc: dict) -> str:
    # The one serialization content/*.json is stored in — json.dumps(indent=2, ensure_ascii=False).
    return json.dumps(doc, ensure_ascii=False, indent=2)


class ProductionContentTests(unittest.TestCase):
    # Smoke test against the REAL committed content/*.json (no Node, no mock). A normal iOS/Android build
    # does NOT prove the bundled JSON decodes — the iOS loader silently returns [] on a decode failure — so
    # this gates that production content is well-formed, canonical, and complete in all 5 languages.
    def _localizable(self, doc):
        items = doc.get("features")
        if items is None:
            items = doc.get("faqs")
        out = []
        for entry in items:
            out.append(entry["title"])
            if "summary" in entry:
                out.append(entry["summary"])
            for paragraph in entry["paragraphs"]:
                out.append(paragraph["text"])
                attachment = paragraph.get("attachment")
                if isinstance(attachment, dict) and "text" in attachment:
                    out.append(attachment["text"])
        return out

    def test_production_content_well_formed_canonical_and_complete(self):
        repo_root = Path(__file__).resolve().parents[2]
        total = 0
        for rel in CONTENT_FILES:
            path = repo_root / rel
            text = path.read_text(encoding="utf-8")
            doc = json.loads(text)
            self.assertEqual(text, _content_canonical(doc), f"{rel} is not in canonical json.dumps(indent=2) form")
            for obj in self._localizable(doc):
                total += 1
                self.assertEqual(set(obj), EXPECTED_CONTENT_LANGS,
                                 f"{rel}: localizable object missing/extra languages: {sorted(obj)}")
                for lang, value in obj.items():
                    self.assertIsInstance(value, str, f"{rel}: {lang} is not a string")
                    self.assertTrue(value.strip(), f"{rel}: {lang} is empty")
        self.assertEqual(total, EXPECTED_CONTENT_STRING_COUNT, f"expected {EXPECTED_CONTENT_STRING_COUNT} localizable content strings")


class WindowsEmitTest(unittest.TestCase):
    _outputs = staticmethod(_build_probe_outputs)

    def _windows_key(self, values, platforms=("android", "ios", "macos", "windows", "linux")):
        return {"scope": {"platforms": list(platforms), "surfaces": ["host"]}, "values": values}

    def test_rust_module_carries_every_production_language(self):
        # Same shape as macOS: no resource bundle, so every production language is a generated map
        # with a DISTINCT sentinel per language, and `.system` maps nothing.
        outputs = self._outputs(
            {"k": self._windows_key({"hanji": "字", "tailo": "jī-tailo", "poj": "jī-poj", "en": "Word", "ja": "文字"})},
        )
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn("pub enum StringKey {", rust)
        self.assertIn("    ProbeK,", rust)
        self.assertIn('Self::ProbeK => "i18n_probe_k",', rust)
        for lang, sentinel in (("hanji", "字"), ("tailo", "jī-tailo"), ("poj", "jī-poj"), ("en", "Word"), ("ja", "文字")):
            body = rust.split(f"fn {lang}(key: StringKey)", 1)[1].split("\n}", 1)[0]
            self.assertIn(f'StringKey::ProbeK => "{sentinel}"', body)
        for variant in i18n_lib.RUST_LANGUAGE_VARIANTS.values():
            self.assertIn(f"DisplayLanguage::{variant} =>", rust)
        self.assertIn("DisplayLanguage::System => None", rust)

    def test_windows_scope_filters_keys_and_leaves_other_platforms_byte_identical(self):
        shared = self._windows_key({"hanji": "S"})
        windows_only = self._windows_key({"hanji": "W"}, platforms=("windows",))
        macos_only = self._windows_key({"hanji": "M"}, platforms=("macos",))
        before = self._outputs({"shared": shared, "macosOnly": macos_only})
        after = self._outputs({"shared": shared, "macosOnly": macos_only, "windowsOnly": windows_only})
        rust = after[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn("ProbeShared", rust)
        self.assertIn("ProbeWindowsOnly", rust)
        self.assertNotIn("ProbeMacosOnly", rust)
        for path, content in before.items():
            if path != i18n_lib.WINDOWS_GEN_FILE:
                self.assertEqual(content, after[path], path)

    def test_format_key_emits_positional_template_and_typed_fn(self):
        outputs = self._outputs(
            {
                "why": {
                    "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                    "placeholders": {"reason": "string", "count": "int"},
                    "values": {"hanji": "失敗{count}次（{reason}）", "en": "{reason}: failed {count} times"},
                }
            },
        )
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        # Base-text order fixes the slots: count={0}, reason={1} — the reordered English keeps its mapping.
        self.assertIn('StringKey::ProbeWhy => "失敗{0}次（{1}）"', rust)
        self.assertIn('StringKey::ProbeWhy => "{1}: failed {0} times"', rust)
        self.assertIn("pub fn probe_why(&self, count: i64, reason: &str) -> String {", rust)
        self.assertIn("self.format(StringKey::ProbeWhy, &[&count, &reason])", rust)

    def test_english_plural_branches_on_count(self):
        outputs = self._outputs(
            {
                "rows": {
                    "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                    "placeholders": {"n": "int"},
                    "values": {"hanji": "{n} 列", "en": "{n, plural, one {# row} other {# rows}}"},
                }
            },
        )
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn("if self.language == DisplayLanguage::English {", rust)
        self.assertIn('if n == 1 { "{0} row" } else { "{0} rows" }', rust)
        self.assertIn("return self.format_template(&template, &[&n]);", rust)

    def test_several_plurals_each_follow_their_own_count(self):
        # Two plural nodes in one message must not share the first node's count — the reason the
        # emitter lowers per node (Kotlin/Swift `_plural_template_parts` model) instead of per arm.
        outputs = self._outputs(
            {
                "result": {
                    "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                    "placeholders": {"imported": "int", "skipped": "int"},
                    "values": {
                        "hanji": "匯入{imported}筆，略過{skipped}筆",
                        "en": "{imported, plural, one {# entry} other {# entries}} imported, "
                        "{skipped, plural, one {# entry} other {# entries}} skipped",
                    },
                }
            },
        )
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn('if imported == 1 { "{0} entry" } else { "{0} entries" }', rust)
        self.assertIn('if skipped == 1 { "{1} entry" } else { "{1} entries" }', rust)
        self.assertIn('" imported, "', rust)
        self.assertIn("pub fn probe_result(&self, imported: i64, skipped: i64) -> String {", rust)

    def test_rust_parameters_are_snake_case(self):
        outputs = self._outputs(
            {
                "result": {
                    "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                    "placeholders": {"customDict": "int"},
                    "values": {
                        "hanji": "{customDict} 項",
                        "en": "{customDict, plural, one {# entry} other {# entries}}",
                    },
                }
            },
        )
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn("pub fn probe_result(&self, custom_dict: i64) -> String {", rust)
        self.assertIn('if custom_dict == 1 { "{0} entry" } else { "{0} entries" }', rust)
        self.assertIn("self.format(StringKey::ProbeResult, &[&custom_dict])", rust)

    def test_rust_keyword_placeholder_and_snake_case_collision_rejected(self):
        with self.assertRaisesRegex(ValueError, "non-keyword identifier"):
            i18n_lib.validate_namespace(
                "probe",
                {
                    "namespace": "probe",
                    "keys": {
                        "k": {
                            "scope": {"platforms": ["windows"], "surfaces": ["host"]},
                            "placeholders": {"loop": "int"},
                            "values": {"hanji": "{loop}"},
                        }
                    },
                },
                Path("probe.json"),
            )
        with self.assertRaisesRegex(ValueError, "duplicate Rust accessor"):
            i18n_lib._validate_global(
                [
                    ("probe", "aB", {"scope": {"platforms": ["windows"], "surfaces": ["host"]}, "values": {"hanji": "1"}}),
                    ("probe", "a_b", {"scope": {"platforms": ["windows"], "surfaces": ["host"]}, "values": {"hanji": "2"}}),
                ]
            )

    def test_windows_scoped_to_zero_keys_is_rejected_at_cli_boundary(self):
        with self.assertRaises(ValueError) as raised:
            i18n_lib.validate_platform_has_keys([], "windows")
        self.assertIn("windows", str(raised.exception))


class CaptionTest(unittest.TestCase):
    @staticmethod
    def _entry(platforms, hanji="字", en="Word", **extra):
        return {
            "scope": {"platforms": list(platforms), "surfaces": ["host"]},
            "values": {"hanji": hanji, "en": en},
            **extra,
        }

    def test_info_suffix_auto_pairs_across_macos_rust_and_web(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "settings",
                {
                    "autoSpace": self._entry(["ios", "macos", "windows", "linux", "web"]),
                    "autoSpaceInfo": self._entry(["ios", "macos", "windows", "web"], hanji="說明", en="Info"),
                    "sharedRow": self._entry(["windows", "linux"]),
                    "sharedRowInfo": self._entry(["windows", "linux"], hanji="共用", en="Shared"),
                    "noCaption": self._entry(["ios", "macos", "windows", "linux", "web"]),
                },
            )
            outputs = build_outputs(repo)

        macos_key = outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift"]
        self.assertIn("var infoKey: StringKey? {", macos_key)
        self.assertIn("case .settingsAutoSpace: .settingsAutoSpaceInfo", macos_key)
        self.assertNotIn("case .settingsNoCaption:", macos_key)

        ios_key = outputs[f"{i18n_lib.IOS_GEN_DIR}/StringKey.swift"]
        self.assertNotIn("infoKey", ios_key)

        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn("pub fn info_key(self, platform: DesktopPlatform) -> Option<StringKey> {", rust)
        info_fn = rust.split("pub fn info_key(self, platform: DesktopPlatform) -> Option<StringKey> {", 1)[1].split(
            "\n    }", 1
        )[0]
        self.assertIn(
            "(Self::SettingsAutoSpace, DesktopPlatform::Windows) => Some(Self::SettingsAutoSpaceInfo),",
            info_fn,
        )
        self.assertNotIn("(Self::SettingsAutoSpace, DesktopPlatform::Linux)", info_fn)
        self.assertIn(
            "(Self::SettingsSharedRow, DesktopPlatform::Windows | DesktopPlatform::Linux) => Some(Self::SettingsSharedRowInfo),",
            info_fn,
        )
        self.assertNotIn("SettingsNoCaption", info_fn)

        web_js = outputs[i18n_lib.WEB_STRINGS_FILE]
        marker = "export const CAPTIONS = "
        captions, _ = json.JSONDecoder().raw_decode(web_js, web_js.index(marker) + len(marker))
        self.assertEqual(captions, {"settings.autoSpace": "settings.autoSpaceInfo"})

    def test_caption_scoped_only_to_other_platforms_is_excluded(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "settings",
                {
                    "autoSpace": self._entry(["android", "ios", "macos", "windows", "web"]),
                    "autoSpaceInfo": self._entry(["android", "ios"], hanji="手機說明", en="Mobile info"),
                },
            )
            outputs = build_outputs(repo)

        macos_key = outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift"]
        self.assertIn("var infoKey: StringKey? {\n        nil\n    }", macos_key)
        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn(
            "pub fn info_key(self, platform: DesktopPlatform) -> Option<StringKey> {\n        let _ = (self, platform);\n        None\n    }",
            rust,
        )
        web_js = outputs[i18n_lib.WEB_STRINGS_FILE]
        marker = "export const CAPTIONS = "
        captions, _ = json.JSONDecoder().raw_decode(web_js, web_js.index(marker) + len(marker))
        self.assertEqual(captions, {})

    def test_orphan_info_key_without_base_is_ignored(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "dictionary",
                {"learningRecordsCountCapInfo": self._entry(["macos", "windows", "linux"], hanji="上限", en="Cap")},
            )
            outputs = build_outputs(repo)

        self.assertIn("var infoKey: StringKey? {\n        nil\n    }", outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift"])

    def test_caption_for_pairs_cross_namespace_and_allows_disjoint_platforms(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "settings",
                {
                    "literalRomanCandidate": self._entry(["android", "ios", "macos", "windows", "web"]),
                    "literalRomanCandidateInfo": self._entry(["android", "ios"], hanji="手機版", en="Mobile"),
                },
            )
            _write_namespace(
                repo,
                "desktop",
                {
                    "literalRomanCandidateInfo": self._entry(
                        ["macos", "windows", "web"],
                        hanji="電腦版",
                        en="Desktop",
                        captionFor="settings.literalRomanCandidate",
                    ),
                },
            )
            outputs = build_outputs(repo)

        macos_key = outputs[f"{i18n_lib.MACOS_GEN_DIR}/StringKey.swift"]
        self.assertIn("case .settingsLiteralRomanCandidate: .desktopLiteralRomanCandidateInfo", macos_key)
        self.assertNotIn("settingsLiteralRomanCandidateInfo", macos_key)

        rust = outputs[i18n_lib.WINDOWS_GEN_FILE]
        self.assertIn(
            "(Self::SettingsLiteralRomanCandidate, DesktopPlatform::Windows) => Some(Self::DesktopLiteralRomanCandidateInfo),",
            rust,
        )

        web_js = outputs[i18n_lib.WEB_STRINGS_FILE]
        marker = "export const CAPTIONS = "
        captions, _ = json.JSONDecoder().raw_decode(web_js, web_js.index(marker) + len(marker))
        self.assertEqual(captions, {"settings.literalRomanCandidate": "desktop.literalRomanCandidateInfo"})

    def test_shared_rust_artifact_isolates_windows_and_linux_captions(self):
        # Single-platform caption must not leak to the other platform in shared generated.rs
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "settings",
                {
                    "row": self._entry(["windows", "linux"]),
                    "rowInfo": self._entry(["windows"], hanji="窗說明", en="Win info"),
                },
            )
            outputs = build_outputs(repo)

        info_fn = (
            outputs[i18n_lib.WINDOWS_GEN_FILE]
            .split("pub fn info_key(self, platform: DesktopPlatform) -> Option<StringKey> {", 1)[1]
            .split("\n    }", 1)[0]
        )
        self.assertIn("(Self::SettingsRow, DesktopPlatform::Windows) => Some(Self::SettingsRowInfo),", info_fn)
        self.assertNotIn("DesktopPlatform::Linux", info_fn)

        # Divergent Windows-only and Linux-only captions on the same base key emit separate arms
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "settings", {"row": self._entry(["windows", "linux"])})
            _write_namespace(
                repo,
                "desktop",
                {
                    "capWin": self._entry(["windows"], hanji="窗", en="Win", captionFor="settings.row"),
                    "capLin": self._entry(["linux"], hanji="企鵝", en="Lin", captionFor="settings.row"),
                },
            )
            outputs = build_outputs(repo)

        info_fn = (
            outputs[i18n_lib.WINDOWS_GEN_FILE]
            .split("pub fn info_key(self, platform: DesktopPlatform) -> Option<StringKey> {", 1)[1]
            .split("\n    }", 1)[0]
        )
        self.assertIn("(Self::SettingsRow, DesktopPlatform::Windows) => Some(Self::DesktopCapWin),", info_fn)
        self.assertIn("(Self::SettingsRow, DesktopPlatform::Linux) => Some(Self::DesktopCapLin),", info_fn)

    def test_overlapping_platform_caption_collisions_rejected(self):
        # <key>Info + captionFor overlapping on macos
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(
                repo,
                "settings",
                {
                    "row": self._entry(["android", "macos"]),
                    "rowInfo": self._entry(["android", "macos"], hanji="舊", en="Old"),
                },
            )
            _write_namespace(
                repo,
                "desktop",
                {
                    "rowAlt": self._entry(["macos"], hanji="新", en="New", captionFor="settings.row"),
                },
            )
            with self.assertRaisesRegex(ValueError, "duplicate caption for settings.row on platform 'macos'"):
                build_outputs(repo)

        # Two captionFor keys overlapping on windows
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            _write_namespace(repo, "settings", {"row": self._entry(["windows"])})
            _write_namespace(
                repo,
                "desktop",
                {
                    "capOne": self._entry(["windows"], hanji="一", en="One", captionFor="settings.row"),
                    "capTwo": self._entry(["windows"], hanji="二", en="Two", captionFor="settings.row"),
                },
            )
            with self.assertRaisesRegex(ValueError, "duplicate caption for settings.row on platform 'windows'"):
                build_outputs(repo)

    def test_invalid_caption_for_and_constraints_rejected(self):
        invalid_cases = [
            # Bad format
            (
                {"a": self._entry(["macos"]), "b": self._entry(["macos"], captionFor="notDotted")},
                None,
                "lowerCamelCase",
            ),
            # Self-targeting
            (
                {"a": self._entry(["macos"], captionFor="probe.a")},
                None,
                "cannot target itself",
            ),
            # Missing target
            (
                {"b": self._entry(["macos"], captionFor="probe.missing")},
                None,
                "does not exist",
            ),
            # Target missing platform declared on caption
            (
                {"a": self._entry(["android"]), "b": self._entry(["macos"], captionFor="probe.a")},
                None,
                "not scoped to platform",
            ),
            # Placeholder in paired caption
            (
                {
                    "a": self._entry(["macos"]),
                    "aInfo": {
                        "scope": {"platforms": ["macos"], "surfaces": ["host"]},
                        "placeholders": {"n": "int"},
                        "values": {"hanji": "{n} 項", "en": "{n} items"},
                    },
                },
                None,
                "must not use placeholders",
            ),
            # Chained caption targeting another caption
            (
                {
                    "a": self._entry(["macos"]),
                    "aInfo": self._entry(["macos"]),
                    "b": self._entry(["macos"], captionFor="probe.aInfo"),
                },
                None,
                "cannot also be targeted as a caption base",
            ),
        ]
        for keys, extra_ns, msg in invalid_cases:
            with self.subTest(msg=msg):
                with tempfile.TemporaryDirectory() as tmp:
                    repo = Path(tmp)
                    _write_namespace(repo, "probe", keys)
                    if extra_ns:
                        for ns, ns_keys in extra_ns.items():
                            _write_namespace(repo, ns, ns_keys)
                    with self.assertRaisesRegex(ValueError, msg):
                        build_outputs(repo)


if __name__ == "__main__":
    unittest.main()
