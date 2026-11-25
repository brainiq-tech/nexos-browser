// NexOS Browser fingerprinting protection, run in every frame before the
// page's own scripts. Canvas and audio readings get tiny variations that
// are stable for one site in one session but differ between sites and
// sessions, so they can't follow you around; a few values that single out
// one machine are made generic. NEXB_SEED is replaced per session.
(() => {
  const seed = NEXB_SEED >>> 0;
  let h = seed;
  for (const ch of (self.location && location.hostname) || "") {
    h = Math.imul(h ^ ch.charCodeAt(0), 2654435761) >>> 0;
  }
  const rnd = (n) => {
    let t = (h + Math.imul(n | 0, 0x6d2b79f5)) >>> 0;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const getter = (proto, key, value) => {
    try {
      if (proto && key in proto) Object.defineProperty(proto, key, { get: () => value, configurable: true });
    } catch (e) {}
  };
  // Generic machine details.
  try {
    getter(Navigator.prototype, "hardwareConcurrency", Math.min(navigator.hardwareConcurrency || 4, 4));
    getter(Navigator.prototype, "deviceMemory", 8);
    if ("getBattery" in Navigator.prototype) delete Navigator.prototype.getBattery;
  } catch (e) {}
  // Canvas: a few low bits change, per site and session.
  const C2D = self.CanvasRenderingContext2D;
  if (C2D) {
    const getImageData = C2D.prototype.getImageData;
    const noisy = (d) => {
      for (let i = 0; i < d.length; i += 4 * 61) d[i] ^= rnd(i) < 0.5 ? 1 : 0;
      return d;
    };
    C2D.prototype.getImageData = function (...a) {
      const img = getImageData.apply(this, a);
      noisy(img.data);
      return img;
    };
    const copy = (canvas) => {
      try {
        if (!canvas.width || !canvas.height) return canvas;
        const c = document.createElement("canvas");
        c.width = canvas.width;
        c.height = canvas.height;
        const x = c.getContext("2d");
        x.drawImage(canvas, 0, 0);
        const img = getImageData.call(x, 0, 0, c.width, c.height);
        noisy(img.data);
        x.putImageData(img, 0, 0);
        return c;
      } catch (e) {
        return canvas;
      }
    };
    const H = self.HTMLCanvasElement;
    if (H) {
      const toDataURL = H.prototype.toDataURL;
      H.prototype.toDataURL = function (...a) {
        return toDataURL.apply(copy(this), a);
      };
      const toBlob = H.prototype.toBlob;
      H.prototype.toBlob = function (...a) {
        return toBlob.apply(copy(this), a);
      };
    }
  }
  // WebGL: no graphics card name.
  for (const G of [self.WebGLRenderingContext, self.WebGL2RenderingContext]) {
    if (!G) continue;
    const getParameter = G.prototype.getParameter;
    G.prototype.getParameter = function (p) {
      if (p === 37445) return "NexOS";
      if (p === 37446) return "NexOS Browser";
      return getParameter.call(this, p);
    };
  }
  // Audio: inaudible variations.
  const AB = self.AudioBuffer;
  if (AB) {
    const getChannelData = AB.prototype.getChannelData;
    AB.prototype.getChannelData = function (...a) {
      const d = getChannelData.apply(this, a);
      for (let i = 0; i < d.length; i += 97) d[i] += (rnd(i) - 0.5) * 1e-7;
      return d;
    };
  }
})();
