// NexOS Browser's YouTube ad protection, run in YouTube pages before their
// own scripts. Removes the ad entries from YouTube's player data, hides ad
// boxes, and skips an ad at once if one still starts. YouTube changes often:
// this is checked, not promised.
(() => {
  const AD_KEYS = ["adPlacements", "adSlots", "playerAds", "adBreakHeartbeatParams"];
  let pruned = 0;
  const debug = NEXB_DEBUG;
  const log = (...a) => { if (debug) console.log("[nexb] youtube:", ...a); };
  const prune = (o, depth) => {
    if (!o || typeof o !== "object" || depth > 4) return o;
    if (Array.isArray(o)) {
      for (const x of o) prune(x, depth + 1);
      return o;
    }
    for (const k of AD_KEYS) {
      if (Object.prototype.hasOwnProperty.call(o, k)) {
        delete o[k];
        pruned++;
      }
    }
    for (const k of ["playerResponse", "response", "playerConfig"]) {
      if (o[k] && typeof o[k] === "object") prune(o[k], depth + 1);
    }
    return o;
  };
  // Data YouTube parses itself.
  const parse = JSON.parse;
  JSON.parse = function (...a) {
    const r = parse.apply(this, a);
    try {
      if (r && typeof r === "object" && (r.adPlacements || r.playerAds || r.adSlots || r.playerResponse)) {
        prune(r, 0);
        log("pruned parsed data", pruned);
      }
    } catch (e) {}
    return r;
  };
  // Answers fetched from its servers.
  const rjson = Response.prototype.json;
  Response.prototype.json = function (...a) {
    return rjson.apply(this, a).then((r) => {
      try { prune(r, 0); } catch (e) {}
      return r;
    });
  };
  // The data written into the page itself.
  for (const name of ["ytInitialPlayerResponse", "ytInitialData"]) {
    let value;
    try {
      Object.defineProperty(window, name, {
        configurable: true,
        get: () => value,
        set: (v) => {
          try { prune(v, 0); } catch (e) {}
          value = v;
          log("pruned", name, pruned);
        },
      });
    } catch (e) {}
  }
  // Ad boxes.
  const css = [
    "#player-ads", "#masthead-ad", "ytd-ad-slot-renderer", "ytd-banner-promo-renderer",
    "ytd-in-feed-ad-layout-renderer", "ytd-promoted-sparkles-web-renderer", "ytd-promoted-video-renderer",
    "ytd-display-ad-renderer", "ytd-companion-slot-renderer", "ytd-action-companion-ad-renderer",
    "ytd-statement-banner-renderer", "ytd-video-masthead-ad-v3-renderer", "ytd-engagement-panel-section-list-renderer[target-id=engagement-panel-ads]",
    ".ytp-ad-overlay-container", ".ytp-ad-message-container", "ytd-rich-item-renderer:has(ytd-ad-slot-renderer)",
    "ytm-promoted-sparkles-web-renderer", "ad-slot-renderer",
  ].join(",") + "{display:none!important}";
  const addStyle = () => {
    if (document.getElementById("nexb-yt")) return;
    const s = document.createElement("style");
    s.id = "nexb-yt";
    s.textContent = css;
    (document.head || document.documentElement).appendChild(s);
  };
  if (document.documentElement) addStyle();
  document.addEventListener("DOMContentLoaded", addStyle);
  // If an ad still starts: jump to its end and press Skip.
  let skipped = 0;
  const skip = () => {
    const p = document.getElementById("movie_player");
    if (!p || !p.classList.contains("ad-showing")) return;
    const v = p.querySelector("video");
    if (v && isFinite(v.duration) && v.duration > 0) {
      v.muted = true;
      v.currentTime = v.duration;
    }
    for (const b of p.querySelectorAll(".ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button")) b.click();
    skipped++;
    log("skipped an ad", skipped);
  };
  const start = () => new MutationObserver(skip).observe(document.documentElement, { subtree: true, attributes: true, attributeFilter: ["class"] });
  if (document.documentElement) start(); else document.addEventListener("DOMContentLoaded", start);
})();
