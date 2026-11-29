#!/usr/bin/env python3
"""Tests for tools/contributors.py (no network; file writes go to a temp dir)."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import contributors


def row(login: str, kind: str = "User") -> dict:
    return {
        "login": login,
        "type": kind,
        "avatar_url": f"https://avatars.example/{login}",
    }


class PeopleTests(unittest.TestCase):
    def test_drops_bots_and_keeps_api_order(self) -> None:
        rows = [row("b-user"), row("dependabot[bot]", "Bot"), row("a-user")]
        self.assertEqual(
            [c.login for c in contributors.people(rows)], ["b-user", "a-user"]
        )

    def test_resource_name_is_android_safe(self) -> None:
        (person,) = contributors.people([row("Kisaragi-Hiu")])
        self.assertEqual(person.resource_name, "contributor_kisaragi_hiu")

    def test_colliding_names_fail(self) -> None:
        with self.assertRaisesRegex(ValueError, "contributor_a_b"):
            contributors.people([row("a-b"), row("A_b")])


class ImageExtensionTests(unittest.TestCase):
    def test_detects_png_and_jpeg(self) -> None:
        self.assertEqual(contributors.image_extension(b"\x89PNG\r\n\x1a\n"), "png")
        self.assertEqual(contributors.image_extension(b"\xff\xd8\xff\xe0"), "jpg")

    def test_rejects_other_formats(self) -> None:
        with self.assertRaises(ValueError):
            contributors.image_extension(b"GIF89a")


class SourceTests(unittest.TestCase):
    def test_generated_lists_name_every_contributor(self) -> None:
        people = contributors.people([row("madmaxieee"), row("MiaShopgal")])
        swift = contributors.swift_source(people)
        kotlin = contributors.kotlin_source(people)
        self.assertIn(
            'Contributor(login: "MiaShopgal", image: "contributor_miashopgal"),', swift
        )
        self.assertIn(
            'Contributor("madmaxieee", R.drawable.contributor_madmaxieee),', kotlin
        )


class WriteTests(unittest.TestCase):
    def setUp(self) -> None:
        temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(temp_dir.cleanup)
        root = Path(temp_dir.name)
        self.ios = root / "Assets.xcassets"
        self.android = root / "drawable-nodpi"
        self.ios.mkdir()
        self.android.mkdir()
        patcher = unittest.mock.patch.multiple(
            contributors, IOS_ASSETS=self.ios, ANDROID_DRAWABLES=self.android
        )
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_stale_assets_removed_and_new_avatar_written(self) -> None:
        (self.ios / "contributor_gone.imageset").mkdir()
        (self.ios / "brand_github.imageset").mkdir()
        (self.android / "contributor_gone.png").write_bytes(b"")
        contributors.remove_stale()
        (person,) = contributors.people([row("Mia-Shopgal")])
        contributors.write_avatar(person, b"\xff\xd8data", "jpg")

        self.assertEqual(
            sorted(p.name for p in self.ios.iterdir()),
            ["brand_github.imageset", "contributor_mia_shopgal.imageset"],
        )
        self.assertEqual(
            [p.name for p in self.android.iterdir()], ["contributor_mia_shopgal.jpg"]
        )
        contents = json.loads(
            (self.ios / "contributor_mia_shopgal.imageset/Contents.json").read_text()
        )
        self.assertEqual(
            contents["images"],
            [{"filename": "contributor_mia_shopgal.jpg", "idiom": "universal"}],
        )


if __name__ == "__main__":
    unittest.main()
