"""Tests de los índices de salud por copa."""

from __future__ import annotations

import numpy as np
import pytest

from ally_neo.forest.health import (
    crop_stats,
    excess_green,
    ndvi_proxy,
    percentile_rank,
    vigor_labels,
)


def test_ndvi_proxy_basic():
    ir = np.zeros((2, 2, 3), dtype=np.uint8)
    ir[..., 0] = 200  # NIR
    ir[..., 1] = 50  # rojo
    assert np.allclose(ndvi_proxy(ir), 0.6)


def test_excess_green_basic():
    rgb = np.zeros((2, 2, 3), dtype=np.uint8)
    rgb[..., 0] = 50
    rgb[..., 1] = 100
    rgb[..., 2] = 50
    assert np.allclose(excess_green(rgb), 100.0)


def test_percentile_rank_and_ties():
    assert np.allclose(percentile_rank([1, 2, 3, 4]), [0, 100 / 3, 200 / 3, 100])
    assert np.allclose(percentile_rank([5, 5, 5]), [50, 50, 50])


def test_crop_stats_and_vigor():
    index = np.arange(16, dtype=float).reshape(4, 4)
    stats = crop_stats(index, (0, 0, 2, 2))
    assert stats["mean"] == pytest.approx(2.5)
    assert vigor_labels([0, 50, 100]) == ["bajo", "medio", "alto"]
