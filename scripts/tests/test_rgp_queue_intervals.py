"""Regression for interval arithmetic and refusal of the withdrawn clock claim.

This synthetic file exercises the inherited parser's existing record layout;
it is not a validation of arbitrary RDF versions or an actual Radeon capture.
"""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest


class QueueIntervals(unittest.TestCase):
    def test_nested_interval_does_not_shorten_busy_window_or_infer_cpu_wait(self):
        asic = bytearray(32)
        struct.pack_into('<Q', asic, 24, 1000)
        chunks = [('AsicInfo', bytes(asic))]
        for start, end in ((100, 200), (150, 175)):
            event = bytearray(72)
            struct.pack_into('<Q', event, 8, 7)
            struct.pack_into('<I', event, 16, 0)
            struct.pack_into('<I', event, 36, 1)
            struct.pack_into('<QQQ', event, 48, 0, start, end)
            chunks.append(('QueueEvent', bytes(event)))
        offset = 32 + 64 * len(chunks)
        directory = bytearray()
        body = bytearray()
        for index, (name, payload) in enumerate(chunks):
            directory += struct.pack('<16sIIqqqq8x', name.encode(), index, 1, 0, 0, offset, len(payload))
            offset += len(payload)
            body += payload
        image = struct.pack('<8sIIQQ', b'AMD_RDF\0', 3, 0, 32, len(directory)) + directory + body
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / 'synthetic.rgp'
            path.write_bytes(image)
            result = subprocess.run([sys.executable, str(Path(__file__).parents[1] / 'rgp_queues.py'), str(path)],
                                    text=True, capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('over 100.0 ms', result.stdout)
        self.assertIn('busy 100.0 ms, idle 0.0 ms', result.stdout)
        self.assertIn('CPU-to-GPU submit latency: unavailable', result.stdout)
        self.assertNotIn('GPU was waiting', result.stdout)


if __name__ == '__main__':
    unittest.main()
