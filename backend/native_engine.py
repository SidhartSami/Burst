"""Opt-in bridge while the desktop backend is being migrated."""
import json
import os
from pathlib import Path
import subprocess


def invoke(operation, **payload):
    executable = os.environ.get("BURST_NATIVE_ENGINE")
    if not executable:
        return None
    if not Path(executable).is_absolute():
        raise ValueError("BURST_NATIVE_ENGINE must point to an absolute path")
    process = subprocess.run(
        [executable, operation],
        input=json.dumps(payload, default=str).encode(),
        capture_output=True,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    if process.returncode:
        raise RuntimeError(process.stderr.decode(errors="replace").strip() or "Native operation failed")
    return json.loads(process.stdout)
