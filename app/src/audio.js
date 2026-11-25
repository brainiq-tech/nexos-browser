// NexOS Browser: tells the browser when this frame starts or stops playing
// sound, for the tab's speaker icon. It watches audio and video elements
// (playing, not muted, volume above zero) and Web Audio contexts (running).
// Only "1" or "0" is sent; nothing about the media. NEXB_BRIDGE is the
// browser's per-session function name.
(() => {
  const bridge = self[NEXB_BRIDGE];
  if (typeof bridge !== "function") return;
  const media = new Set();
  const contexts = new Set();
  let last = "0";
  let timer = 0;
  const loud = (m) => !m.paused && !m.ended && !m.muted && m.volume > 0 && m.readyState > 2;
  const report = () => {
    timer = 0;
    let on = false;
    for (const m of media) {
      if (!m.isConnected) media.delete(m);
      else if (loud(m)) on = true;
    }
    for (const c of contexts) {
      if (c.state === "closed") contexts.delete(c);
      else if (c.state === "running") on = true;
    }
    const now = on ? "1" : "0";
    if (now !== last) {
      last = now;
      try { bridge("audio", now); } catch (e) {}
    }
  };
  const soon = () => { if (!timer) timer = setTimeout(report, 250); };
  const watch = (e) => {
    const m = e.target;
    if (m instanceof HTMLMediaElement) { media.add(m); soon(); }
  };
  // Media events don't bubble; listening in the capture phase sees them all.
  for (const ev of ["playing", "pause", "ended", "volumechange", "emptied", "abort"]) {
    document.addEventListener(ev, watch, true);
  }
  // Web Audio: note each context and its state changes.
  for (const name of ["AudioContext", "webkitAudioContext"]) {
    const Orig = self[name];
    if (typeof Orig !== "function") continue;
    const Wrapped = function (...a) {
      const c = new Orig(...a);
      contexts.add(c);
      c.addEventListener("statechange", soon);
      soon();
      return c;
    };
    Wrapped.prototype = Orig.prototype;
    Object.setPrototypeOf(Wrapped, Orig);
    try {
      Object.defineProperty(self, name, { value: Wrapped, writable: true, configurable: true });
    } catch (e) {}
  }
  addEventListener("pagehide", () => {
    if (last === "1") { last = "0"; try { bridge("audio", "0"); } catch (e) {} }
  });
})();
