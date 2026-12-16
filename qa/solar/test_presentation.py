"""Unit tests for the wp_presentation report. Run from qa/solar."""

import unittest

from presentation import summarize


def event(number, stamp, spell=1, clock=1):
    return {
        "frame": number,
        "spell": spell,
        "clock_id": clock,
        "begin_ns": stamp - 81,
        "presented_ns": stamp,
        "refresh_ns": 100,
        "result": "presented" if stamp else "discarded",
    }


class Timing(unittest.TestCase):
    def test_duplicates_are_not_an_extra_frame(self):
        a = summarize([event(2, 100), event(1, 100), event(3, 200), event(4, 0), event(5, 400)])
        self.assertEqual((a["unique"], a["repeat"], a["lost"]), (3, 1, 1))
        self.assertEqual((a["intervals"], a["slow"]), (2, 1))
        self.assertEqual(a["lag"], [81] * 3)

    def test_ignore_gaps_switches_and_unknown_clocks(self):
        a = summarize([event(1, 100, clock=-1), event(8, 2000, clock=7), event(9, 3000, spell=4, clock=-1)])
        self.assertEqual((a["intervals"], a["slow"]), (0, 0))
        self.assertIsNone(a["period"])
        self.assertEqual(a["lag"], [None] * 3)

    def test_out_of_order_feedback(self):
        a = summarize([event(2, 400), event(4, 500), event(3, 350), event(1, 300)])
        self.assertEqual((a["back"], a["period"], a["intervals"]), (1, 100, 2))

    def test_intentional_skips_and_late_presents(self):
        period = 8_337_224
        a = summarize(
            [
                dict(event(i, stamp * period), hz=hz, refresh_ns=period)
                for i, (stamp, hz) in enumerate(
                    [(1, 120), (3, 60), (5, 60), (8, 60), (10, 120), (11, 120), (13, 120)]
                )
            ]
        )
        self.assertEqual((a["intervals"], a["slow"], a["late"]), (6, 5, 2))


if __name__ == "__main__":
    unittest.main()
