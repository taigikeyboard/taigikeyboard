"""Shared pytest fixtures for the dictionary pipeline tests."""

from __future__ import annotations

import pytest

from common.taigi_bridge import TaigiConverter


@pytest.fixture
def converter():
    """A fresh taigi-converter bridge, closed after the test."""
    c = TaigiConverter()
    yield c
    c.close()
