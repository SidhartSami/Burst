"""Compare the desktop merge paths on identical local chunks including IPC overhead."""
import asyncio
import hashlib
import os
from pathlib import Path
import statistics
import sys
import tempfile
from time import perf_counter

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "backend"))
from merger import merge_chunks
from native_engine import invoke


async def benchmark(binary):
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
                if mode == "rust":
                    os.environ["BURST_NATIVE_ENGINE"] = str(binary)
                else:
                    os.environ.pop("BURST_NATIVE_ENGINE", None)
                start = perf_counter()
                await merge_chunks(chunks, output, len(part) * len(chunks), [len(part)] * len(chunks))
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
    asyncio.run(benchmark(Path(sys.argv[1]).resolve()))
