// NexOS Browser password manager, page side. Offers a login to save when a
// form with a password is submitted, and says when a page has a login form
// (so the browser can offer to fill it). NEXB_BRIDGE is the browser's
// per-session function name; the browser itself decides which site this is.
(() => {
  const bridge = self[NEXB_BRIDGE];
  if (typeof bridge !== "function" || self.top !== self) return;
  const visible = (e) => !!(e && (e.offsetWidth || e.offsetHeight || e.getClientRects().length));
  const passwordField = (root) =>
    [...(root || document).querySelectorAll('input[type="password"]')].find((e) => visible(e) && e.value);
  const userFor = (pw) => {
    const scope = pw.form || document;
    const inputs = [...scope.querySelectorAll('input')].filter((e) =>
      visible(e) && /^(text|email|tel|)$/.test(e.type) && e.value && e !== pw);
    // The last one before the password field.
    let user = "";
    for (const e of inputs) {
      if (e.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING) user = e.value;
    }
    return user || (inputs[0] && inputs[0].value) || "";
  };
  let last = "";
  const offer = () => {
    const pw = passwordField();
    if (!pw) return;
    const user = userFor(pw);
    const key = user + "\u0000" + pw.value;
    if (key === last) return;
    last = key;
    try { bridge("save", user, pw.value); } catch (e) {}
  };
  addEventListener("submit", offer, true);
  addEventListener("click", (ev) => {
    const b = ev.target && ev.target.closest && ev.target.closest('button, input[type="submit"], [role="button"]');
    if (b) setTimeout(offer, 0);
  }, true);
  addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && ev.target && ev.target.type === "password") setTimeout(offer, 0);
  }, true);
  const announce = () => {
    if (document.querySelector('input[type="password"]')) {
      try { bridge("form"); } catch (e) {}
      return true;
    }
    return false;
  };
  if (document.readyState === "loading") {
    addEventListener("DOMContentLoaded", announce);
  } else {
    announce();
  }
})();
