// The page's readable text for NexOS AI and reader view: the article (or
// the main content), without menus, footers, scripts or ads. Returns
// "title\u0001text" with paragraphs separated by newlines.
(() => {
  const pick = document.querySelector("article") || document.querySelector("main, [role=main]") || document.body;
  if (!pick) return document.title + "\u0001";
  const skip = "nav, footer, header, aside, script, style, noscript, form, button, table, figure, cite, sup, [aria-hidden=true], [role=navigation], [role=note], .ad, .ads, .advert, .reflist, .references, .mw-references-wrap, .navbox, .infobox, .sidebar, .hatnote, .mw-editsection, .citation, .toc, #toc, .catlinks, figcaption, .gallery, .gallerybox, .gallerytext, .thumb, .thumbcaption, .noprint, .shortdescription, .mw-empty-elt, .metadata";
  const out = [];
  let size = 0;
  for (const e of pick.querySelectorAll("h1, h2, h3, p, li, blockquote")) {
    if (e.closest(skip)) continue;
    if (e.tagName === "LI" && e.closest("nav, ul.menu, ol.references, .references")) continue;
    // Stop at a references or further-reading section.
    if (/^H[23]$/.test(e.tagName) && /^(references|notes|citations|sources|further reading|external links|see also)$/i.test((e.innerText || "").trim())) break;
    const t = (e.innerText || "").replace(/\s+/g, " ").trim();
    if (t.length < 2) continue;
    out.push((/^H[1-3]$/.test(e.tagName) ? "# " : "") + t);
    size += t.length;
    if (size > 300000) break;
  }
  if (!out.length) out.push((pick.innerText || "").slice(0, 300000));
  return document.title + "\u0001" + out.join("\n");
})()
