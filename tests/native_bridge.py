"""Smoke test the release library and CLI without touching the user's app data."""
import json
import hashlib
import os
from pathlib import Path
import sys
import tempfile

from native_engine import invoke


def smoke(engine):
    os.environ["BURST_NATIVE_ENGINE"] = str(engine.resolve())
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        history = root / "history.json"
        job = {"job_id": "test", "name": "ü.zip"}
        invoke("history-save", path=history, job=job)
        invoke("history-save", path=history, job=job)
        assert json.loads(history.read_text(encoding="utf-8")) == [job]
        invoke("history-clear", path=history)
        assert not history.exists()

        chunk = root / "ü.part"
        output = root / "out"
        chunk.write_bytes(b"abc")
        output.write_bytes(b"original")
        try:
            invoke("merge", chunk_paths=[chunk], output_path=output, expected_size=4, expected_chunk_sizes=[4])
        except RuntimeError as error:
            assert "Chunk size mismatch" in str(error)
        else:
            raise AssertionError("Bad chunk accepted")
        assert output.read_bytes() == b"original"
        invoke("merge", chunk_paths=[chunk], output_path=output, expected_size=3, expected_chunk_sizes=[3])
        assert output.read_bytes() == b"abc"
        for algorithm in ("md5", "sha1", "sha256"):
            expected = hashlib.new(algorithm, b"abc").hexdigest()
            result = invoke("verify-checksum", file_path=output, expected=expected.upper())
            assert result == dict(actual=expected, algorithm=algorithm, match=True, error=None)
        assert invoke("torrent-progress", piece_length=8, sizes=[3, 9],
                      pieces=[True, False], priorities={0: 0}) == 5
        print(f"{engine.name} passed")


if __name__ == "__main__":
    for path in sys.argv[1:]:
        smoke(Path(path))
