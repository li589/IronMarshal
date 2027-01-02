"""Check the IronMarshal tactical scenario runner's log reading and gates."""

import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from tools import ironmarshal_tactics as tactics

SAMPLE = """\
module_log tick=27001 test.wasm (seat 2): ironmarshal: kirov formation n 2 wing 7 bld 8 goal 119,100 probe 0 force 0
module_log tick=29701 test.wasm (seat 2): ironmarshal: disk drain sortie wing 8 target 125,86 count 1
module_log tick=31201 test.wasm (seat 2): ironmarshal: disk return wing 8 hp_loss 18
tick=32000 match decided, left: Computer1 (computer, bot)
bot seat=1 house=Computer1 launch_seat=2 file=test.wasm sha256=0123 stopped=no stop_tick=- frames=32000 ops_p50=56 ops_p99=3000 ops_max=180000 domains=0xf domains_seen=0xf reason=-
bot_audit seat=1 add_money=0 add_money_credits=0 ignore_prerequisites=0 instant_production=0 ignore_prerequisites_end=0 instant_production_end=0x0
computer Computer1 (computer, bot) defeated=false buildings=20 objects=40 credits=5 spent=100 built=80 units_lost=10 buildings_lost=0
final_hash=0123456789abcdef
"""


class TacticsTests(unittest.TestCase):
    def test_parse_log_reads_outcome_audit_budget_and_markers(self):
        parsed = tactics.parse_log(SAMPLE, 40000)
        self.assertEqual((parsed["outcome"], parsed["end_tick"], parsed["frames"]), ("win", 32000, 32000))
        self.assertEqual((parsed["ops_max"], parsed["stopped"], parsed["final_hash"]),
                         (180000, "no", "0123456789abcdef"))
        self.assertEqual(parsed["audit_nonzero"], {})
        counts = tactics.marker_counts(parsed["events"], ("disk drain sortie", "disk return"))
        self.assertEqual(counts, {"disk drain sortie": 1, "disk return": 1})
        ok, notes = tactics.evaluate(tactics.CASES["disk"], parsed, 400000)
        self.assertTrue(ok, notes)

    def test_loss_and_missing_markers_fail(self):
        parsed = tactics.parse_log(SAMPLE.replace("Computer1 (computer, bot)", "Computer2 (computer, Original AI)"), 40000)
        self.assertEqual(parsed["outcome"], "loss")
        ok, notes = tactics.evaluate(tactics.CASES["disk"], parsed, 400000)
        self.assertFalse(ok)
        self.assertIn("bot lost", notes)
        parsed = tactics.parse_log(SAMPLE.replace("disk return", "other event"), 40000)
        ok, notes = tactics.evaluate(tactics.CASES["disk"], parsed, 400000)
        self.assertFalse(ok)
        self.assertIn("missing markers: disk return", notes)

    def test_audit_and_ops_gates(self):
        parsed = tactics.parse_log(SAMPLE.replace("instant_production=0", "instant_production=1")
                                   .replace("ops_max=180000", "ops_max=450000"), 40000)
        ok, notes = tactics.evaluate(tactics.CASES["disk"], parsed, 400000)
        self.assertFalse(ok)
        self.assertTrue(any("audit nonzero" in note for note in notes))
        self.assertTrue(any("ops_max" in note for note in notes))

    def test_from_logs_reports_and_writes_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            (directory / "disk.log").write_text(SAMPLE, encoding="utf-8")
            output = io.StringIO()
            with redirect_stdout(output):
                code = tactics.main(["--from-logs", str(directory), "--case", "disk",
                                     "--json", str(directory / "report.json")])
            self.assertEqual(code, 0, output.getvalue())
            report = json.loads((directory / "report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["results"][0]["case"], "disk")
            self.assertTrue(report["results"][0]["ok"])

    def test_dry_run_lists_commands_without_wasm(self):
        output = io.StringIO()
        with redirect_stdout(output):
            code = tactics.main(["--dry-run", "--case", "navy", "--bench", __file__])
        self.assertEqual(code, 0)
        self.assertIn("BayOPigs.mmx", output.getvalue())


if __name__ == "__main__":
    unittest.main()
