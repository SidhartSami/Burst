"""Smoke test the release library and CLI without touching the user's app data."""
import asyncio
import hashlib
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "backend"))
from merger import merge_chunks
from native_engine import invoke


def smoke(engine):
    os.environ["BURST_NATIVE_ENGINE"] = str(engine.resolve())
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        os.environ["LOCALAPPDATA"] = tmp
        import history_manager as history

        history.HISTORY_FILE = root / "history.json"
        job = {"job_id": "test", "name": "ü.zip"}
        history.save_to_history(job)
        history.save_to_history(job)
        assert history.load_history() == [job]
        history.clear_history()
        assert history.load_history() == []

        chunk = root / "ü.part"
        output = root / "out"
        chunk.write_bytes(b"abc")
        output.write_bytes(b"original")
        try:
            asyncio.run(merge_chunks([chunk], output, 4, [4]))
        except RuntimeError as error:
            assert "Chunk size mismatch" in str(error)
        else:
            raise AssertionError("Bad chunk accepted")
        assert output.read_bytes() == b"original"
        asyncio.run(merge_chunks([chunk], output, 3, [3]))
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
