import { ExternalLink } from "lucide-react";
import { BROWSER_EXTENSION_URLS, openStoreUrl } from "../config/extensions";

/**
 * Reusable row option for each supported browser store.
 */
function BrowserStoreOption({ icon, name, storeName, url, onToast }) {
  const isAvailable = Boolean(url);

  return (
    <button
      type="button"
      className="extensions-popover-option"
      disabled={!isAvailable}
      onClick={() => {
        if (isAvailable) {
          openStoreUrl(url, onToast);
        }
      }}
      title={isAvailable ? `Open ${name} extension on ${storeName}` : "Store link unavailable"}
    >
      <div className="extensions-popover-option-icon">
        {icon}
      </div>
      <div className="extensions-popover-option-text">
        <span className="extensions-popover-option-title">{name}</span>
      </div>
      <ExternalLink size={14} className="extensions-popover-option-ext" />
    </button>
  );
}

export default function ExtensionsPopover({ chromeSvg, firefoxSvg, onToast }) {
  return (
    <section className="connection-popover extensions-popover-options" aria-label="Browser extensions">
        <BrowserStoreOption
          icon={chromeSvg}
          name="Chrome / Edge"
          storeName="Chrome Web Store"
          url={BROWSER_EXTENSION_URLS.chrome}
          onToast={onToast}
        />
        <BrowserStoreOption
          icon={firefoxSvg}
          name="Firefox / Zen"
          storeName="Firefox Add-ons"
          url={BROWSER_EXTENSION_URLS.firefox}
          onToast={onToast}
        />
    </section>
  );
}
