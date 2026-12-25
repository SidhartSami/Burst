"""Test client for the Rust shared library and CLI."""
import ctypes
from functools import lru_cache
import json
import os
from pathlib import Path
import subprocess


@lru_cache(maxsize=1)
def _load(path):
    fn = ctypes.CDLL(path).burst_files_v1
    fn.argtypes = (ctypes.c_char_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t)
    fn.restype = ctypes.c_ssize_t
    return fn


def invoke(operation, **payload):
    executable = os.environ.get("BURST_NATIVE_ENGINE")
    if not executable:
        raise ValueError("Missing BURST_NATIVE_ENGINE")
    if not Path(executable).is_absolute():
        raise ValueError("BURST_NATIVE_ENGINE must point to an absolute path")
    if Path(executable).suffix.lower() in {".dll", ".so", ".dylib"}:
        request = json.dumps(dict(operation=operation, **payload), default=str).encode()
        response = ctypes.create_string_buffer(65536)
        size = _load(executable)(request, len(request), response, len(response))
        if size <= 0:
            raise RuntimeError(response.raw[:-size].decode(errors="replace") or "Native operation failed")
        return json.loads(response.raw[:size])
    process = subprocess.run(
        [executable, operation],
        input=json.dumps(payload, default=str).encode(),
        capture_output=True,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    if process.returncode:
        raise RuntimeError(process.stderr.decode(errors="replace").strip() or "Native operation failed")
    return json.loads(process.stdout)
