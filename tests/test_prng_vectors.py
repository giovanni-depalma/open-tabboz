"""Independent Python reference for the project PRNG and its published test vectors.

``tests/golden/prng_vectors.json`` is the cross-language contract for the PRNG specified in
the "Randomness" section of ``docs/scenario-format.md``. This module re-implements PCG32 in
plain Python, separately from ``tabboz-core``, and checks that the file matches it. The Rust
core and the WASM build check the same file, so all implementations agree draw for draw.

Running ``python tests/test_prng_vectors.py --write`` regenerates the file. Do it only on
purpose: the vectors must never change for a released format version.
"""

import json
import sys
from pathlib import Path
from typing import Any

VECTORS_PATH = Path(__file__).resolve().parent / "golden" / "prng_vectors.json"

MASK64 = (1 << 64) - 1
MULTIPLIER = 6364136223846793005
DEFAULT_STREAM = 54

SEQUENCE_SEEDS = [0, 1, 42, 2**53 - 1, 2**64 - 1]
SEQUENCE_LENGTH = 10
THRESHOLD_PROBABILITIES = [0.0, 5e-324, 1e-10, 0.1, 0.25, 1 / 3, 0.5, 0.9999999999, 1.0]
ROLL_CASES = [(42, 0.5), (7, 0.1), (2024, 0.9), (99, 0.0), (99, 1.0)]
ROLL_LENGTH = 20
BOUNDED_CASES = [(42, 1), (42, 6), (5, 1000), (11, 2**31 + 1), (13, 2**32 - 1)]
BOUNDED_LENGTH = 10
MAX_WEIGHT = 65535
DEAL_COUNT = 3

# Dealing cases: (seed, run-length encoded clamped weights as (weight, count) pairs, feed size).
# A weight of 0 marks an ineligible card.
DEAL_CASES: list[tuple[int, list[tuple[int, int]], int]] = [
    # Equal weights.
    (42, [(10, 6)], 3),
    # Zero weights mixed with positive ones.
    (7, [(0, 1), (5, 1), (0, 2), (1, 1), (30, 1), (0, 1), (12, 1)], 2),
    # Fewer eligible cards than slots: the later slots stay empty and take no draw.
    (2024, [(0, 2), (3, 1), (0, 1), (8, 1)], 4),
    # A single card.
    (99, [(17, 1)], 1),
    # Total weight 65535 * 32770 > 2**31, so the bounded draw rejects about half the time.
    (11, [(MAX_WEIGHT, 32770)], 4),
]


class Pcg32:
    """PCG-XSH-RR 64/32, matching ``pcg32_srandom_r`` and ``pcg32_random_r``."""

    def __init__(self, seed: int, stream: int = DEFAULT_STREAM) -> None:
        """Seeds the generator like the reference ``pcg32_srandom_r``.

        Args:
            seed: Initial state, a ``u64``.
            stream: Stream selector, a ``u64``; its top bit is ignored.
        """
        self.state = 0
        self.draws = 0
        self.inc = ((stream << 1) | 1) & MASK64
        self._advance()
        self.state = (self.state + seed) & MASK64
        self._advance()

    def _advance(self) -> None:
        self.state = (self.state * MULTIPLIER + self.inc) & MASK64

    def next_u32(self) -> int:
        """Returns the next 32-bit output.

        Returns:
            An integer in ``[0, 2**32)``.
        """
        old = self.state
        self._advance()
        self.draws += 1
        xorshifted = (((old >> 18) ^ old) >> 27) & 0xFFFFFFFF
        rotation = old >> 59
        return ((xorshifted >> rotation) | (xorshifted << (-rotation & 31))) & 0xFFFFFFFF

    def next_below(self, bound: int) -> int:
        """Returns a uniform integer in ``[0, bound)`` by rejection, like ``pcg32_boundedrand_r``.

        Args:
            bound: Exclusive upper bound, in ``[1, 2**32)``.

        Returns:
            An integer in ``[0, bound)``.
        """
        reject_below = (2**32 - bound) % bound
        while True:
            draw = self.next_u32()
            if draw >= reject_below:
                return draw % bound

    def roll(self, threshold: int) -> bool:
        """Consumes one draw and compares it with a threshold.

        Args:
            threshold: Integer threshold, ``floor(p * 2**32)``.

        Returns:
            Whether the draw is below the threshold.
        """
        return self.next_u32() < threshold


def expand_weights(runs: list[tuple[int, int]]) -> list[int]:
    """Expands run-length encoded weights into one weight per card.

    Args:
        runs: ``(weight, count)`` pairs, in card declaration order.

    Returns:
        The weight of every card, in declaration order.
    """
    return [weight for weight, count in runs for _ in range(count)]


def deal(rng: Pcg32, weights: list[int], size: int) -> tuple[list[int | None], int]:
    """Deals ``size`` distinct cards, following "Dealing" in ``docs/scenario-format.md``.

    Args:
        rng: Generator to draw from; it advances by the draws consumed.
        weights: Clamped weight of every card in declaration order; ``0`` means ineligible.
        size: Number of feed slots.

    Returns:
        The dealt card indices in draw order (before sorting), with ``None`` for each empty
        slot, and the number of raw draws consumed.
    """
    start = rng.draws
    dealt: set[int] = set()
    slots: list[int | None] = []
    for _ in range(size):
        total = sum(w for i, w in enumerate(weights) if i not in dealt)
        if total == 0:
            slots.append(None)
            continue
        r = rng.next_below(total)
        running = 0
        for index, weight in enumerate(weights):
            if index in dealt or weight == 0:
                continue
            running += weight
            if running > r:
                dealt.add(index)
                slots.append(index)
                break
    return slots, rng.draws - start


def threshold(probability: float) -> int:
    """Converts a probability to its integer threshold.

    Args:
        probability: A float in ``[0, 1]``.

    Returns:
        ``floor(probability * 2**32)``; the product is exact in binary floating point.
    """
    assert 0.0 <= probability <= 1.0, probability
    return int(probability * 4294967296.0)


def build_vectors() -> dict[str, Any]:
    """Computes the full vectors document from the Python reference.

    Returns:
        The JSON document, as written to ``tests/golden/prng_vectors.json``.
    """
    sequences = []
    for seed in SEQUENCE_SEEDS:
        rng = Pcg32(seed)
        sequences.append(
            {"seed": str(seed), "outputs": [rng.next_u32() for _ in range(SEQUENCE_LENGTH)]}
        )
    rolls = []
    for seed, probability in ROLL_CASES:
        rng = Pcg32(seed)
        limit = threshold(probability)
        rolls.append(
            {
                "seed": str(seed),
                "probability": probability,
                "results": [rng.roll(limit) for _ in range(ROLL_LENGTH)],
            }
        )
    bounded = []
    for seed, bound in BOUNDED_CASES:
        rng = Pcg32(seed)
        bounded.append(
            {
                "seed": str(seed),
                "bound": bound,
                "outputs": [rng.next_below(bound) for _ in range(BOUNDED_LENGTH)],
            }
        )
    deals = []
    for seed, runs, size in DEAL_CASES:
        rng = Pcg32(seed)
        weights = expand_weights(runs)
        results = []
        for _ in range(DEAL_COUNT):
            slots, draws = deal(rng, weights, size)
            results.append({"slots": slots, "draws": draws})
        deals.append(
            {
                "seed": str(seed),
                "weights": [list(run) for run in runs],
                "size": size,
                "deals": results,
            }
        )
    return {
        "description": (
            "Cross-language test vectors for the open-tabboz PRNG (PCG32, PCG-XSH-RR 64/32). "
            "See tests/golden/README.md and the Randomness section of docs/scenario-format.md."
        ),
        "algorithm": "pcg32",
        "stream": DEFAULT_STREAM,
        "sequences": sequences,
        "thresholds": [
            {"probability": p, "threshold": threshold(p)} for p in THRESHOLD_PROBABILITIES
        ],
        "rolls": rolls,
        "bounded": bounded,
        "deals": deals,
    }


def render(vectors: dict[str, Any]) -> str:
    """Serializes the vectors in the committed layout.

    Args:
        vectors: Document from ``build_vectors``.

    Returns:
        JSON text with 2-space indentation and a trailing newline.
    """
    return json.dumps(vectors, indent=2) + "\n"


def test_reference_demo_outputs() -> None:
    """The Python reference reproduces the PCG demo output for seed 42, stream 54."""
    rng = Pcg32(42, 54)
    assert [rng.next_u32() for _ in range(6)] == [
        0xA15C02B7,
        0x7B47F409,
        0xBA1D3330,
        0x83D2F293,
        0xBFA4784B,
        0xCBED606E,
    ]


def test_vectors_file_matches_reference() -> None:
    """The committed vectors are exactly what the independent reference computes."""
    committed = json.loads(VECTORS_PATH.read_text(encoding="utf-8"))
    assert committed == build_vectors()


def test_vectors_file_is_canonical() -> None:
    """The committed file uses the canonical layout, so regeneration gives no diff."""
    assert VECTORS_PATH.read_text(encoding="utf-8") == render(build_vectors())


def test_extreme_probabilities() -> None:
    """Probability 0 never fires and 1 always fires in the vectors."""
    for case in build_vectors()["rolls"]:
        if case["probability"] == 0.0:
            assert not any(case["results"])
        if case["probability"] == 1.0:
            assert all(case["results"])


def test_deal_cases_cover_edge_rules() -> None:
    """The dealing vectors cover every required case, and dealt cards are distinct."""
    cases = build_vectors()["deals"]
    saw_empty = saw_rejection = False
    for case in cases:
        weights = expand_weights([(w, c) for w, c in case["weights"]])
        eligible = sum(1 for w in weights if w > 0)
        for result in case["deals"]:
            slots = result["slots"]
            assert len(slots) == case["size"]
            dealt = [s for s in slots if s is not None]
            assert len(dealt) == len(set(dealt)) == min(eligible, case["size"])
            assert all(weights[s] > 0 for s in dealt)
            assert slots[len(dealt) :] == [None] * (case["size"] - len(dealt))
            saw_empty = saw_empty or len(dealt) < case["size"]
            saw_rejection = saw_rejection or result["draws"] > len(dealt)
            assert result["draws"] >= len(dealt)
    assert saw_empty and saw_rejection
    all_weights = [expand_weights([(w, c) for w, c in k["weights"]]) for k in cases]
    assert any(sum(weights) > 2**31 for weights in all_weights)
    assert any(0 in weights for weights in all_weights)
    assert any(len(weights) == 1 for weights in all_weights)
    assert any(len(weights) > 1 and len(set(weights)) == 1 for weights in all_weights)


if __name__ == "__main__":
    if sys.argv[1:] != ["--write"]:
        sys.exit("usage: python tests/test_prng_vectors.py --write")
    VECTORS_PATH.write_text(render(build_vectors()), encoding="utf-8")
