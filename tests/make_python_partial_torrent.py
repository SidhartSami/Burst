"""Create a Python-era queue and a verified partial file using libtorrent."""
import json
from pathlib import Path
import sys
import time

import libtorrent as lt

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "backend"))
from torrent import TorrentJob, _get_libtorrent_save_path


def main():
    metadata, output, profile = map(Path, sys.argv[1:])
    info = lt.torrent_info(str(metadata))
    assert info.piece_length() == 16384
    job = TorrentJob(
        str(metadata), str(output), ["127.0.0.1"], paused=True,
        file_priorities={0: 1, 1: 7, 2: 0},
    )
    session = lt.session({"enable_dht": False, "enable_lsd": False,
                          "enable_upnp": False, "enable_natpmp": False,
                          "listen_interfaces": "127.0.0.1:0"})
    params = lt.add_torrent_params()
    params.ti = info
    params.save_path = _get_libtorrent_save_path(str(output), info)
    params.flags &= ~lt.torrent_flags.auto_managed
    params.flags |= lt.torrent_flags.override_trackers
    params.trackers = []
    handle = session.add_torrent(params)
    handle.resume()
    # Initial storage checks can discard an early add_piece request.
    deadline = time.monotonic() + 15
    while handle.status().state != lt.torrent_status.downloading:
        if time.monotonic() >= deadline:
            raise RuntimeError(f"libtorrent did not finish checking storage: {handle.status().state}")
        time.sleep(.05)
    handle.add_piece(1, bytes([2]) * 16384, 0)
    deadline = time.monotonic() + 10
    while not handle.have_piece(1):
        if time.monotonic() >= deadline:
            raise RuntimeError("libtorrent did not verify the partial piece")
        time.sleep(.05)
    handle.flush_cache()
    while time.monotonic() < deadline:
        if any(isinstance(alert, lt.cache_flushed_alert) for alert in session.pop_alerts()):
            break
        time.sleep(.05)
    session.remove_torrent(handle)
    partial = output / info.name() / "z.bin"
    assert partial.read_bytes()[:16384] == bytes([2]) * 16384
    job.downloaded = job.selected_downloaded = 16384
    (profile / "burst_active_jobs.json").write_text(
        json.dumps({"downloads": [], "torrents": [job.to_dict()]}), encoding="utf-8"
    )
    print(job.job_id)


if __name__ == "__main__":
    main()
