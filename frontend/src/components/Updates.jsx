import { useEffect, useState } from "react";
import { ArrowDownToLine, X } from "lucide-react";

const lastCheck = "burst.lastUpdateCheck";
const day = 86400000;
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

export default function Updates({ api, settings }) {
  const [offer, setOffer] = useState(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [hidden, setHidden] = useState(false);

  async function check(manual) {
    setBusy(true);
    if (manual) setMessage("Checking GitHub…");
    try {
      const result = await fetch(api + "/updates", {cache: "no-store"});
      if (!result.ok) throw Error();
      const release = await result.json();
      localStorage.setItem(lastCheck, String(Date.now()));
      setOffer(release.available ? release : null);
      setHidden(false);
      setMessage(release.available || !manual ? "" : "No newer stable release found.");
    } catch {
      if (manual) setMessage("Couldn’t check GitHub. Try again later.");
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    const auto = () => {
      const age = Date.now() - Number(localStorage.getItem(lastCheck) || 0);
      if (age >= day || age < 0) check(false);
    };
    const first = setTimeout(auto, 3500);
    const interval = setInterval(auto, day);
    return () => {clearTimeout(first); clearInterval(interval);};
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
  if (!settings && (!offer || hidden)) return null;
  return <aside className="update-bar" aria-label="Software updates">
    {offer && !hidden ? <>
      <strong>Burst {offer.version} is available</strong>
      {!offer.manual && <span>{offer.files} changed {offer.files === 1 ? "file" : "files"} · {(offer.bytes/1048576).toFixed(2)} MB</span>}
      {offer.manual ? <a className="btn-primary-small" href="https://github.com/SidhartSami/Burst/releases/latest" target="_blank" rel="noreferrer">View release</a> :
        <button disabled={busy} className="btn-primary-small" onClick={update}><ArrowDownToLine size={14}/>Update and restart</button>}
      <button disabled={busy} onClick={()=>{setHidden(true);setMessage("");}}>Later <X size={14}/></button>
    </> : <button className="btn-secondary" disabled={busy} onClick={()=>check(true)}>Check for updates</button>}
    {message && <span role="status">{message}</span>}
  </aside>;
}
