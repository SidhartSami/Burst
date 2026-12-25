"""Measure one torrent progress update, including the desktop bridge overhead."""
import os
from pathlib import Path
import statistics
import sys
from time import perf_counter

from native_engine import invoke


# Original Python selection algorithm from ce51002 for the benchmark baseline.
def _is_piece_wanted(ti, piece_idx: int, file_priorities: dict[int, int]) -> bool:
    if not file_priorities:
        return True
    p_len = ti.piece_length()
    p_start = piece_idx * p_len
    p_end = min(p_start + p_len - 1, ti.total_size() - 1)
    offset = 0
    for f_idx in range(ti.num_files()):
        f_size = ti.files().file_size(f_idx)
        f_start = offset
        f_end = offset + f_size - 1
        offset += f_size
        if not (p_end < f_start or p_start > f_end):
            if file_priorities.get(f_idx, 4) > 0:
                return True
    return False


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
