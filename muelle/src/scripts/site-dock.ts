/**
 * The header as a macOS Dock: GPU-composited magnification around the pointer,
 * a bounce when an icon is pressed, the open-app dot on the page or section in
 * view, auto-hide while reading, Launchpad (Ctrl/⌘ K), ambient video gating
 * and a right-click menu.
 *
 * Everything is event-driven and zero-reflow during hover. The frame loop uses
 * dt-independent exponential smoothing so 60, 120, 144 and 240 Hz displays feel
 * identical, and stops immediately once settled.
 */

const PEAK_SCALE = 1.55;
const SIGMA = 70 / 52;
/** Exponential rates (s^-1) matching 0.28 and 0.18 per frame at 60 Hz. */
const MAGNIFY_RATE = 19.7;
const LENS_RATE = 11.9;
const SETTLE_SCALE = 0.001;
const SETTLE_LENS = 0.05;
/** Refraction of the glass at rest and under the pointer, in px (`#siteDockLens`). */
const LENS_REST = 14;
const LENS_HOVER = 22;
/** Bounce away from the top edge: a third of an icon, twice, as an app launching. */
const BOUNCE_SHARE = 0.32;
const BOUNCE_MS = 520;
/** Auto-hide: only once past the hero's top, and only for deliberate scrolls. */
const HIDE_AFTER = 160;
const SCROLL_INTENT = 8;
/** The pointer reaching this close to the top edge brings a hidden Dock back. */
const EDGE_REVEAL = 6;
const COPIED_MS = 650;

interface DockNode {
  item: HTMLElement;
  icon: HTMLElement | null;
  label: HTMLElement | null;
  href: string | undefined;
  isPageLink: boolean;
}

interface NetworkInformationLike {
  saveData?: boolean;
  effectiveType?: string;
}

export function initSiteDock() {
  const bar = document.querySelector<HTMLElement>("[data-site-dock-bar]");
  const dock = bar?.querySelector<HTMLElement>("[data-site-dock]");
  if (!bar || !dock || dock.dataset.ready === "true") return;
  dock.dataset.ready = "true";

  const reducedMotionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  let reduceMotion = reducedMotionQuery.matches;

  const nodes: DockNode[] = Array.from(dock.querySelectorAll<HTMLElement>("[data-dock-item]")).map(
    (item) => {
      const href = item.dataset.href;
      return {
        item,
        icon: item.querySelector<HTMLElement>(".site-dock-icon"),
        label: item.querySelector<HTMLElement>(".site-dock-label"),
        href,
        isPageLink: Boolean(href && !href.includes("#")),
      };
    },
  );
  const glass = dock.querySelector<HTMLElement>("[data-site-dock-glass]");
  const divider = dock.querySelector<HTMLElement>("[data-dock-divider]");
  const dividerIndex = divider
    ? nodes.filter(
        ({ item }) => (item.compareDocumentPosition(divider) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0,
      ).length
    : -1;
  const dockVideo = dock.querySelector<HTMLVideoElement>("[data-site-dock-video]");
  const launchpad = bar.querySelector<HTMLDialogElement>("[data-launchpad]");
  const menu = bar.querySelector<HTMLElement>("[data-dock-menu]");

  const restSize = () => parseFloat(getComputedStyle(dock).getPropertyValue("--icon")) || 44;
  const menuOpen = () => menu !== null && !menu.hidden;

  // ------------------------------------------------------------ Magnification
  const lens = bar.querySelector<SVGElement>("[data-site-dock-lens]");
  const canHover = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  let resting = restSize();
  const scales = new Float64Array(nodes.length).fill(1);
  const centers = new Float64Array(nodes.length);
  const visible = new Uint8Array(nodes.length);
  const lastDx = new Float64Array(nodes.length);
  const lastScale = new Float64Array(nodes.length).fill(1);
  let lastDividerDx = 0;
  let lastExpand = 0;
  let lastLensAttr = String(LENS_REST);
  let layoutDirty = true;
  let pointer: number | null = null;
  let lensScale = LENS_REST;
  let frame = 0;
  let lastFrameTime = 0;
  let magnifying = false;

  /**
   * Computes resting viewport centers from `offsetLeft` / `offsetWidth`, which
   * ignore CSS transforms so mid-animation resizes or fast pointer re-entry
   * never corrupt item centers.
   */
  const measure = () => {
    resting = restSize();
    const dockRect = dock.getBoundingClientRect();
    for (let i = 0; i < nodes.length; i += 1) {
      const { item } = nodes[i];
      const w = item.offsetWidth;
      visible[i] = w > 0 ? 1 : 0;
      centers[i] = dockRect.left + item.offsetLeft + w * 0.5;
    }
    layoutDirty = false;
  };

  const clearMagnification = () => {
    for (let i = 0; i < nodes.length; i += 1) {
      scales[i] = 1;
      lastScale[i] = 1;
      lastDx[i] = 0;
      const { item, icon, label } = nodes[i];
      item.style.transform = "";
      if (icon) icon.style.transform = "";
      if (label) label.style.transform = "";
    }
    if (divider && lastDividerDx !== 0) {
      divider.style.transform = "";
      lastDividerDx = 0;
    }
    if (glass && lastExpand !== 0) {
      glass.style.removeProperty("--dock-expand");
      lastExpand = 0;
    }
    lensScale = LENS_REST;
    const restAttr = String(LENS_REST);
    if (lens && lastLensAttr !== restAttr) {
      lens.setAttribute("scale", restAttr);
      lastLensAttr = restAttr;
    }
    if (magnifying) {
      magnifying = false;
      dock.classList.remove("is-magnifying");
    }
  };

  const step = (now: number) => {
    frame = 0;
    const dt = lastFrameTime > 0 ? Math.min(Math.max((now - lastFrameTime) / 1000, 0.001), 0.05) : 1 / 60;
    lastFrameTime = now;

    if (layoutDirty) measure();

    const itemAlpha = 1 - Math.exp(-MAGNIFY_RATE * dt);
    const lensAlpha = 1 - Math.exp(-LENS_RATE * dt);
    const sigma = SIGMA * resting;
    const invTwoSigmaSq = 1 / (2 * sigma * sigma);

    let moving = false;
    let totalExtra = 0;

    for (let i = 0; i < nodes.length; i += 1) {
      let target = 1;
      if (pointer !== null && visible[i]) {
        const d = pointer - centers[i];
        target = 1 + (PEAK_SCALE - 1) * Math.exp(-(d * d) * invTwoSigmaSq);
      }
      const delta = target - scales[i];
      if (Math.abs(delta) > SETTLE_SCALE) {
        scales[i] += delta * itemAlpha;
        moving = true;
      } else {
        scales[i] = target;
      }
      if (visible[i]) {
        totalExtra += (scales[i] - 1) * resting;
      }
    }

    const lensTarget = pointer === null ? LENS_REST : LENS_HOVER;
    const lensDelta = lensTarget - lensScale;
    if (Math.abs(lensDelta) > SETTLE_LENS) {
      lensScale += lensDelta * lensAlpha;
      moving = true;
    } else {
      lensScale = lensTarget;
    }

    if (pointer === null && !moving) {
      lastFrameTime = 0;
      clearMagnification();
      return;
    }

    if (!magnifying) {
      magnifying = true;
      dock.classList.add("is-magnifying");
    }

    const halfExtra = totalExtra * 0.5;
    let accum = 0;
    let dividerDx = 0;

    for (let i = 0; i < nodes.length; i += 1) {
      if (i === dividerIndex) dividerDx = accum - halfExtra;
      const { item, icon, label } = nodes[i];
      if (!visible[i]) continue;

      const s = scales[i];
      const extra = (s - 1) * resting;
      const dx = Math.round((accum + extra * 0.5 - halfExtra) * 100) / 100;
      const roundedS = Math.round(s * 1000) / 1000;
      accum += extra;

      if (dx !== lastDx[i]) {
        item.style.transform = dx === 0 ? "" : `translate3d(${dx}px, 0, 0)`;
        lastDx[i] = dx;
      }
      if (roundedS !== lastScale[i]) {
        if (icon) icon.style.transform = roundedS === 1 ? "" : `scale(${roundedS})`;
        if (label) {
          const dy = Math.round(extra * 100) / 100;
          label.style.transform = dy === 0 ? "" : `translate3d(-50%, ${dy}px, 0)`;
        }
        lastScale[i] = roundedS;
      }
    }

    if (divider) {
      const roundedDiv = Math.round(dividerDx * 100) / 100;
      if (roundedDiv !== lastDividerDx) {
        divider.style.transform = roundedDiv === 0 ? "" : `translate3d(${roundedDiv}px, 0, 0)`;
        lastDividerDx = roundedDiv;
      }
    }

    if (glass) {
      const expand = Math.round(halfExtra * 100) / 100;
      if (expand !== lastExpand) {
        glass.style.setProperty("--dock-expand", `${expand}px`);
        lastExpand = expand;
      }
    }

    if (lens) {
      const nextLens = lensScale.toFixed(1);
      if (nextLens !== lastLensAttr) {
        lens.setAttribute("scale", nextLens);
        lastLensAttr = nextLens;
      }
    }

    if (moving) frame = requestAnimationFrame(step);
    else lastFrameTime = 0;
  };

  const follow = (x: number | null) => {
    if (reduceMotion) return;
    if (x !== null && layoutDirty) measure();
    pointer = x;
    if (!frame) {
      lastFrameTime = 0;
      frame = requestAnimationFrame(step);
    }
  };

  if (canHover) {
    dock.addEventListener(
      "pointermove",
      (event) => {
        if (
          !reduceMotion &&
          (event.pointerType === "mouse" || event.pointerType === "pen") &&
          !menuOpen()
        ) {
          follow(event.clientX);
        }
      },
      { passive: true },
    );
    dock.addEventListener("pointerleave", () => {
      if (pointer !== null) follow(null);
    });
    window.addEventListener(
      "resize",
      () => {
        layoutDirty = true;
      },
      { passive: true },
    );
  }

  // ------------------------------------------------------------------ Bounce
  const bounce = (node: DockNode) => {
    const icon = node.icon;
    if (!icon || reduceMotion || typeof icon.animate !== "function") return;
    const height = resting * BOUNCE_SHARE;
    // Animate CSS `translate` so it composes cleanly alongside `transform: scale(...)`.
    icon.animate(
      [
        { translate: "0 0", easing: "cubic-bezier(0.2, 0.7, 0.3, 1)" },
        { translate: `0 ${height}px`, easing: "cubic-bezier(0.6, 0, 0.8, 0.3)" },
        { translate: "0 0" },
      ],
      { duration: BOUNCE_MS, iterations: 2 },
    );
  };

  dock.addEventListener("click", (event) => {
    const link = event.target instanceof Element ? event.target.closest<HTMLElement>("a[data-dock-item]") : null;
    if (!link) return;
    const node = nodes.find((entry) => entry.item === link);
    if (node) bounce(node);
  });

  // ---------------------------------------------- Open-app dot: where you are
  const path = window.location.pathname.replace(/\/+$/, "") || "/";
  let activeHref: string | null | undefined = undefined;
  const setActive = (href: string | null) => {
    if (href === activeHref) return;
    activeHref = href;
    for (let i = 0; i < nodes.length; i += 1) {
      const { item, href: itemHref, isPageLink } = nodes[i];
      const active = itemHref !== undefined && itemHref === href;
      item.toggleAttribute("data-active", active);
      if (isPageLink) {
        if (active) item.setAttribute("aria-current", "page");
        else item.removeAttribute("aria-current");
      }
    }
  };

  const sectionLinks = nodes.filter(({ href }) => href?.startsWith("/#"));
  const sections =
    path === "/"
      ? sectionLinks
          .map(({ href }) => document.getElementById(href?.slice(2) ?? ""))
          .filter((section): section is HTMLElement => section !== null)
      : [];

  setActive(path);
  if (sections.length > 0) {
    const inView = new Set<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) inView.add(entry.target.id);
          else inView.delete(entry.target.id);
        });
        const current = sections.find((section) => inView.has(section.id));
        setActive(current ? `/#${current.id}` : "/");
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    sections.forEach((section) => observer.observe(section));
  }

  // ---------------------------------------------- Auto-hide & ambient video
  let hidden = false;
  let lastY = window.scrollY;
  let lastAtTop: boolean | null = null;
  let scrollFrame = 0;
  let videoAllowedToLoad = false;

  const connection = (navigator as Navigator & { connection?: NetworkInformationLike }).connection;
  const saveData =
    connection?.saveData === true ||
    connection?.effectiveType === "slow-2g" ||
    connection?.effectiveType === "2g";

  const syncAmbientVideo = () => {
    const atTop = window.scrollY <= 0;
    if (atTop !== lastAtTop) {
      lastAtTop = atTop;
      bar.classList.toggle("has-scrolled", !atTop);
    }
    if (!dockVideo) return;

    const shouldPlay =
      videoAllowedToLoad &&
      atTop &&
      !hidden &&
      !reduceMotion &&
      !saveData &&
      !document.hidden &&
      launchpad?.open !== true;

    if (!shouldPlay) {
      if (!dockVideo.paused) dockVideo.pause();
      return;
    }
    if (!dockVideo.paused) return;

    void dockVideo.play().catch((error: unknown) => {
      if (!(error instanceof DOMException && error.name === "AbortError")) {
        console.error("Could not play the site dock background video.", error);
      }
    });
  };

  // Defer downloading the 3.8 MB ambient video until after initial paint so LCP
  // (fonts, hero image, poster) is never contended.
  if (dockVideo && !saveData) {
    const enableVideo = () => {
      videoAllowedToLoad = true;
      syncAmbientVideo();
    };
    if (typeof window.requestIdleCallback === "function") {
      window.requestIdleCallback(enableVideo, { timeout: 1200 });
    } else {
      globalThis.setTimeout(enableVideo, 200);
    }
  }
  syncAmbientVideo();

  document.addEventListener("visibilitychange", syncAmbientVideo);
  reducedMotionQuery.addEventListener("change", (event) => {
    reduceMotion = event.matches;
    if (reduceMotion) {
      pointer = null;
      if (frame) {
        cancelAnimationFrame(frame);
        frame = 0;
      }
      clearMagnification();
    }
    syncAmbientVideo();
  });

  const revealAtEdge = (event: PointerEvent) => {
    if (event.clientY <= EDGE_REVEAL) show();
  };

  const show = () => {
    if (!hidden) return;
    hidden = false;
    bar.classList.remove("is-hidden");
    document.removeEventListener("pointermove", revealAtEdge);
    syncAmbientVideo();
  };

  const hide = () => {
    const busy =
      dock.matches(":hover") ||
      dock.querySelector(":focus-visible") !== null ||
      launchpad?.open === true ||
      menuOpen();
    if (hidden || busy) return;
    hidden = true;
    bar.classList.add("is-hidden");
    document.addEventListener("pointermove", revealAtEdge, { passive: true });
    syncAmbientVideo();
  };

  // Single rAF-throttled scroll handler for both ambient video and auto-hide.
  window.addEventListener(
    "scroll",
    () => {
      if (scrollFrame) return;
      scrollFrame = requestAnimationFrame(() => {
        scrollFrame = 0;
        const y = window.scrollY;
        const delta = y - lastY;
        if (y < HIDE_AFTER) show();
        else if (delta > SCROLL_INTENT) hide();
        else if (delta < -SCROLL_INTENT) show();
        if (Math.abs(delta) > SCROLL_INTENT || y < HIDE_AFTER) lastY = y;
        syncAmbientVideo();
      });
    },
    { passive: true },
  );

  // Tabbing into a hidden Dock must bring it on screen.
  dock.addEventListener("focusin", show);

  // ---------------------------------------------------------------- Launchpad
  const search = launchpad?.querySelector<HTMLInputElement>("[data-launchpad-search]") ?? null;
  const launchItems = Array.from(
    launchpad?.querySelectorAll<HTMLAnchorElement>("[data-launchpad-app]") ?? [],
  ).map((app) => ({
    app,
    cell: app.parentElement,
    name: (app.dataset.name ?? "").toLocaleLowerCase(),
  }));
  const empty = launchpad?.querySelector<HTMLElement>("[data-launchpad-empty]") ?? null;
  const shortcut = bar.querySelector<HTMLElement>("[data-launchpad-shortcut]");
  if (shortcut && /Mac|iPhone|iPad/.test(navigator.platform)) shortcut.textContent = "⌘K";

  const filter = (query: string) => {
    const needle = query.trim().toLocaleLowerCase();
    let shown = 0;
    for (let i = 0; i < launchItems.length; i += 1) {
      const { cell, name } = launchItems[i];
      const match = needle.length === 0 || name.includes(needle);
      if (cell) cell.hidden = !match;
      if (match) shown += 1;
    }
    if (empty) empty.hidden = shown > 0;
  };

  const openLaunchpad = () => {
    if (!launchpad || launchpad.open) return;
    closeMenu();
    launchpad.classList.remove("is-closing");
    if (search) search.value = "";
    filter("");
    launchpad.showModal();
    syncAmbientVideo();
    search?.focus();
  };

  const closeLaunchpad = (animate = true) => {
    if (!launchpad?.open || launchpad.classList.contains("is-closing")) return;
    const finish = () => {
      launchpad.classList.remove("is-closing");
      launchpad.close();
      syncAmbientVideo();
    };
    if (!animate || reduceMotion) {
      finish();
      return;
    }
    launchpad.classList.add("is-closing");
    const body = launchpad.querySelector<HTMLElement>("[data-launchpad-body]");
    body?.addEventListener("animationend", finish, { once: true });
    window.setTimeout(() => launchpad.open && finish(), 320);
  };

  bar.querySelector("[data-launchpad-open]")?.addEventListener("click", openLaunchpad);

  if (launchpad) {
    launchpad.addEventListener("cancel", (event) => {
      event.preventDefault();
      closeLaunchpad();
    });
    launchpad.addEventListener("click", (event) => {
      const target = event.target as Element;
      if (target.closest("[data-launchpad-app]")) closeLaunchpad(false);
      else if (!target.closest(".launchpad-search")) closeLaunchpad();
    });
    search?.addEventListener("input", () => filter(search.value));
    search?.addEventListener("keydown", (event) => {
      if (event.key !== "Enter") return;
      const first = launchItems.find(({ cell }) => !cell?.hidden);
      if (first) {
        event.preventDefault();
        first.app.click();
      }
    });
  }

  document.addEventListener("keydown", (event) => {
    if (event.key.toLowerCase() !== "k" || !(event.ctrlKey || event.metaKey) || event.altKey) return;
    const target = event.target as HTMLElement | null;
    const typing =
      target?.isContentEditable || (target?.matches("input, textarea, select") && target !== search);
    if (typing) return;
    event.preventDefault();
    if (launchpad?.open) closeLaunchpad();
    else openLaunchpad();
  });

  // ------------------------------------------------------------ Context menu
  let menuFor: HTMLAnchorElement | null = null;
  const menuItems = Array.from(menu?.querySelectorAll<HTMLButtonElement>("[role='menuitem']") ?? []);

  function closeMenu(refocus = false) {
    if (!menu || menu.hidden) return;
    menu.hidden = true;
    if (refocus) menuFor?.focus();
    menuFor = null;
    document.removeEventListener("pointerdown", outside, true);
    window.removeEventListener("scroll", dismiss);
    window.removeEventListener("resize", dismiss);
    window.removeEventListener("blur", dismiss);
  }

  const dismiss = () => closeMenu();
  const outside = (event: PointerEvent) => {
    if (!menu?.contains(event.target as Node)) closeMenu();
  };

  const openMenu = (link: HTMLAnchorElement) => {
    if (!menu) return;
    menuFor = link;
    follow(null);
    menu.hidden = false;
    const rect = link.getBoundingClientRect();
    const width = menu.offsetWidth;
    const left = Math.min(
      Math.max(8, rect.left + rect.width / 2 - width / 2),
      window.innerWidth - width - 8,
    );
    menu.style.left = `${left}px`;
    menu.style.top = `${rect.bottom + 10}px`;
    menuItems[0]?.focus();
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("scroll", dismiss, { passive: true });
    window.addEventListener("resize", dismiss);
    window.addEventListener("blur", dismiss);
  };

  dock.addEventListener("contextmenu", (event) => {
    if (event.shiftKey || !menu) return;
    const link = event.target instanceof Element ? event.target.closest<HTMLAnchorElement>("a[data-dock-item]") : null;
    if (!link) return;
    event.preventDefault();
    openMenu(link);
  });

  dock.addEventListener("keydown", (event) => {
    const link = event.target instanceof HTMLAnchorElement ? event.target : null;
    if (link && (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) {
      event.preventDefault();
      openMenu(link);
    }
  });

  menu?.addEventListener("keydown", (event) => {
    const index = menuItems.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const next = event.key === "ArrowDown" ? index + 1 : index - 1 + menuItems.length;
      menuItems[next % menuItems.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeMenu(true);
    } else if (event.key === "Tab") {
      closeMenu();
    }
  });

  menu?.addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-dock-action]");
    const link = menuFor;
    if (!button || !link) return;
    const action = button.dataset.dockAction;
    if (action === "copy") {
      const label = button.textContent;
      const restore = () => {
        button.textContent = label;
        closeMenu(true);
      };
      if (!navigator.clipboard) {
        restore();
        return;
      }
      navigator.clipboard
        .writeText(link.href)
        .then(() => {
          button.textContent = "Copied";
          window.setTimeout(restore, COPIED_MS);
        })
        .catch(restore);
      return;
    }
    closeMenu();
    if (action === "tab") window.open(link.href, "_blank", "noopener,noreferrer");
    else link.click();
  });
}
