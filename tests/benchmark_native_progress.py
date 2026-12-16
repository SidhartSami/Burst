"""Measure one torrent progress update, including the desktop bridge overhead."""
import os
from pathlib import Path
import statistics
import sys
from time import perf_counter

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "backend"))
from native_engine import invoke
from torrent import _is_piece_wanted


class Metadata:
    def piece_length(self):
        return 64 * 1024

    def num_files(self):
        return 500

    def files(self):
        return self

    def file_size(self, index):
        return self.piece_length() * 8

    def total_size(self):
        return self.file_size(0) * self.num_files()


def compare(engine):
    os.environ["BURST_NATIVE_ENGINE"] = str(engine.resolve())
    info = Metadata()
    sizes = [info.file_size(i) for i in range(info.num_files())]
    pieces = [i % 3 != 0 for i in range(info.total_size() // info.piece_length())]
    priorities = {i: 0 for i in range(0, len(sizes), 2)}

    def original():
        return sum(info.piece_length() for i, done in enumerate(pieces)
                   if done and _is_piece_wanted(info, i, priorities))

    def native():
        return invoke("torrent-progress", sizes=sizes, pieces=pieces,
                      piece_length=info.piece_length(), priorities=priorities)

    expected = original()
    for fn in (original, native):
        assert fn() == expected
        times = []
        for _ in range(5):
            start = perf_counter()
            value = fn()
            times.append(perf_counter() - start)
            assert value == expected
        print(f"{fn.__name__} median {statistics.median(times) * 1000:.3f} ms")


if __name__ == "__main__":
    compare(Path(sys.argv[1]))
