"""Compare the desktop merge paths on identical local chunks including IPC overhead."""
import shutil
import hashlib
import os
from pathlib import Path
import statistics
import sys
import tempfile
from time import perf_counter

from native_engine import invoke


def python_merge(chunks, output, size):
    if any(chunk.stat().st_size != size for chunk in chunks):
        raise ValueError("Chunk size mismatch")
    temp = output.with_suffix(".tmp")
    with temp.open("wb") as dest:
        for chunk in chunks:
            with chunk.open("rb") as src:
                shutil.copyfileobj(src, dest, 1024 * 1024)
        dest.flush()
        os.fsync(dest.fileno())
        if dest.tell() != size * len(chunks):
            raise ValueError("Merged size mismatch")
    temp.replace(output)


def benchmark(binary):
    os.environ["BURST_NATIVE_ENGINE"] = str(binary)
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        chunks = [root / str(i) for i in range(8)]
        reference = hashlib.sha256()
        for i, path in enumerate(chunks):
            part = bytes([i]) * (8 * 1024 * 1024)
            path.write_bytes(part)
            reference.update(part)
        output = root / "assembled.bin"
        samples = {"python": [], "rust": []}
        for i in range(6):
            for mode in (["python", "rust"] if i % 2 == 0 else ["rust", "python"]):
                start = perf_counter()
                if mode == "rust":
                    invoke("merge", chunk_paths=chunks, output_path=output,
                           expected_size=len(part) * len(chunks), expected_chunk_sizes=[len(part)] * len(chunks))
                else:
                    python_merge(chunks, output, len(part))
                elapsed = perf_counter() - start
                if i:
                    samples[mode].append(elapsed)
                with output.open("rb") as file:
                    assert hashlib.file_digest(file, "sha256").digest() == reference.digest()
                if mode == "rust":
                    result = invoke("verify-checksum", file_path=output, expected=reference.hexdigest())
                    assert result["match"] and result["algorithm"] == "sha256"
        for mode, values in samples.items():
            print(f"{mode} 64 MiB merge median {statistics.median(values)*1000:.1f} ms over {len(values)} runs")


if __name__ == "__main__":
    benchmark(Path(sys.argv[1]).resolve())
