// Keep the source index even when two rows have the same URL.
export function matchingBatchIndices(files, search) {
  const query = search.toLowerCase();
  const indices = [];
  files.forEach((file, index) => {
    if (!query || file.filename.toLowerCase().includes(query) || file.url.toLowerCase().includes(query)) {
      indices.push(index);
    }
  });
  return indices;
}

export function sharedInterfaceIps(statuses, activeJobs) {
  const seen = new Set();
  const shared = new Set();
  function record(ip) {
    if (seen.has(ip)) shared.add(ip);
    seen.add(ip);
  }
  for (const id of new Set(activeJobs)) {
    const job = statuses[id];
    if (job?.status !== "downloading") continue;
    if (job.type === "torrent") {
      for (const ip of job.interface_ips || []) record(ip);
    } else {
      for (const iface of Object.values(job.interfaces || {})) {
        if (iface.status !== "excluded" && iface.status !== "cancelled" && iface.status !== "disconnected") {
          record(iface.ip_address);
        }
      }
    }
  }
  return shared;
}
