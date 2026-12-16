import { useEffect, useState } from "react";
import { ArrowDownToLine, X } from "lucide-react";

const day = 86400000;
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

export default function Updates({ api }) {
  const [offer, setOffer] = useState(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [hidden, setHidden] = useState(false);

  useEffect(() => {
    const controller = new AbortController();
    async function check() {
      try {
        const response = await fetch(api + "/updates", {
          cache: "no-store",
          signal: controller.signal,
        });
        if (!response.ok) return;
        const release = await response.json();
        if (!controller.signal.aborted) {
          setOffer(release.available ? release : null);
          setHidden(false);
        }
      } catch {
        // An offline check can retry on the next launch or daily interval.
      }
    }
    const first = setTimeout(check, 3500);
    const interval = setInterval(check, day);
    return () => {
      controller.abort();
      clearTimeout(first);
      clearInterval(interval);
    };
  }, [api]);

  async function update() {
    setBusy(true);
    setMessage("Downloading and verifying changed files…");
    try {
      const response = await fetch(api + "/updates", {
        method:"POST",
        headers:{"Content-Type":"application/json","X-Burst-Action":"update"},
        body: JSON.stringify({ version:offer.version })
      });
      const data = await response.json();
      if (!response.ok || !data.restarting) throw Error(data.detail || "Update failed.");
      setMessage("Restarting Burst…");
      await delay(1800);
      for (let i = 0; i < 30; i++) {
        const ready = await fetch(api + "/settings", {cache:"no-store"}).catch(() => null);
        if (ready?.ok) return window.location.reload();
        await delay(500);
      }
      setMessage("Open Burst again to finish updating.");
    } catch (error) {
      setMessage(error.message || "Couldn’t install the update. Try again later.");
    } finally {
      setBusy(false);
    }
  }
  if (!offer || hidden) return null;
  return <aside className="update-bar" aria-label="Software updates">
    <strong>Update available · Burst {offer.version}</strong>
    {!offer.manual && <span>{offer.files} changed {offer.files === 1 ? "file" : "files"} · {(offer.bytes/1048576).toFixed(2)} MB</span>}
    {offer.manual ? <a className="btn-primary-small" href="https://github.com/SidhartSami/Burst/releases/latest" target="_blank" rel="noreferrer">View release</a> :
        <button disabled={busy} className="btn-primary-small" onClick={update}><ArrowDownToLine size={14}/>Update and restart</button>}
    <button disabled={busy} onClick={()=>{setHidden(true);setMessage("");}}>Later <X size={14}/></button>
    {message && <span role="status">{message}</span>}
  </aside>;
}
