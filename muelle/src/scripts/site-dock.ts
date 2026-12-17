/**
 * The header as a macOS Dock: magnification around the pointer, a bounce when
 * an icon is pressed, the open-app dot on the page or section in view, auto-hide
 * while reading, Launchpad (Ctrl/⌘ K) and a right-click menu.
 *
 * Everything is event-driven. The frame loop runs only while icons or the lens
 * are still moving, and the edge listener exists only while the Dock is hidden,
 * so a page left alone costs nothing.
 */

/** Same gaussian as the hero's dock (`dock.ts`), a little calmer for a header. */
const PEAK_SCALE = 1.55;
const SIGMA = 70 / 52;
const EASING = 0.28;
const SETTLE = 0.05;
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

export function initSiteDock() {
  const bar = document.querySelector<HTMLElement>("[data-site-dock-bar]");
  const dock = bar?.querySelector<HTMLElement>("[data-site-dock]");
  if (!bar || !dock || dock.dataset.ready === "true") return;
  dock.dataset.ready = "true";

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const items = Array.from(dock.querySelectorAll<HTMLElement>("[data-dock-item]"));
  const launchpad = bar.querySelector<HTMLDialogElement>("[data-launchpad]");
  const menu = bar.querySelector<HTMLElement>("[data-dock-menu]");

  const restSize = () => parseFloat(getComputedStyle(dock).getPropertyValue("--icon")) || 44;
  const menuOpen = () => menu !== null && !menu.hidden;

  // ------------------------------------------------------------ Magnification
  const lens = bar.querySelector<SVGElement>("[data-site-dock-lens]");
  const canHover = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  let resting = restSize();
  let widths = items.map(() => resting);
  let centers: number[] = [];
  let pointer: number | null = null;
  let lensScale = LENS_REST;
  let frame = 0;

  const measure = () => {
    resting = restSize();
    centers = items.map((item) => {
      const rect = item.getBoundingClientRect();
      return rect.left + rect.width / 2;
    });
  };

  const step = () => {
    frame = 0;
    let moving = false;
    const sigma = SIGMA * resting;

    centers.forEach((center, index) => {
      const distance = pointer === null ? 0 : pointer - center;
      const target =
        pointer === null
          ? resting
          : resting * (1 + (PEAK_SCALE - 1) * Math.exp(-(distance * distance) / (2 * sigma * sigma)));
      const delta = target - widths[index];
      if (Math.abs(delta) > SETTLE) {
        widths[index] += delta * EASING;
        moving = true;
      } else {
        widths[index] = target;
      }
    });

    const lensTarget = pointer === null ? LENS_REST : LENS_HOVER;
    if (Math.abs(lensTarget - lensScale) > 0.05) {
      lensScale += (lensTarget - lensScale) * 0.18;
      moving = true;
    } else {
      lensScale = lensTarget;
    }
    lens?.setAttribute("scale", lensScale.toFixed(2));

    // Back at rest, the stylesheet owns the size again, so a later breakpoint still applies.
    const atRest = pointer === null && !moving;
    items.forEach((item, index) => {
      item.style.width = atRest ? "" : `${widths[index]}px`;
      item.style.height = atRest ? "" : `${widths[index]}px`;
    });

    if (moving) frame = requestAnimationFrame(step);
  };

  const follow = (x: number | null) => {
    // Sizes move the centres, so an entry measures the resting row once.
    if (x !== null && pointer === null) {
      measure();
      // Settled icons start from today's resting size, which a resize may have changed.
      if (!frame) widths = items.map(() => resting);
    }
    pointer = x;
    if (!frame) frame = requestAnimationFrame(step);
  };

  if (canHover && !reduceMotion) {
    dock.addEventListener(
      "pointermove",
      (event) => {
        if (event.pointerType === "mouse" && !menuOpen()) follow(event.clientX);
      },
      { passive: true },
    );
    dock.addEventListener("pointerleave", () => follow(null));
    window.addEventListener("resize", () => pointer !== null && measure(), { passive: true });
  }

  // ------------------------------------------------------------------ Bounce
  const bounce = (item: HTMLElement) => {
    const icon = item.querySelector<HTMLElement>(".site-dock-icon");
    if (!icon || reduceMotion || typeof icon.animate !== "function") return;
    const height = item.getBoundingClientRect().height * BOUNCE_SHARE;
    // Up fast and easing out, down accelerating, as macOS bounces a launching app.
    icon.animate(
      [
        { transform: "translateY(0)", easing: "cubic-bezier(0.2, 0.7, 0.3, 1)" },
        { transform: `translateY(${height}px)`, easing: "cubic-bezier(0.6, 0, 0.8, 0.3)" },
        { transform: "translateY(0)" },
      ],
      { duration: BOUNCE_MS, iterations: 2 },
    );
  };

  dock.addEventListener("click", (event) => {
    const item = event.target instanceof Element ? event.target.closest<HTMLElement>("a[data-dock-item]") : null;
    // A cross-page link keeps bouncing until the next page replaces this one.
    if (item) bounce(item);
  });

  // ---------------------------------------------- Open-app dot: where you are
  const path = window.location.pathname.replace(/\/+$/, "") || "/";
  const setActive = (href: string | null) => {
    items.forEach((item) => {
      const active = item.dataset.href !== undefined && item.dataset.href === href;
      item.toggleAttribute("data-active", active);
      if (item.dataset.href && !item.dataset.href.includes("#")) {
        if (active) item.setAttribute("aria-current", "page");
        else item.removeAttribute("aria-current");
      }
    });
  };

  const sectionLinks = items.filter((item) => item.dataset.href?.startsWith("/#"));
  const sections =
    path === "/"
      ? sectionLinks
          .map((item) => document.getElementById(item.dataset.href?.slice(2) ?? ""))
          .filter((section): section is HTMLElement => section !== null)
      : [];

  setActive(path);
  if (sections.length > 0) {
    const inView = new Set<string>();
    // A section counts once it crosses the middle band of the window.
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

  // -------------------------------------------------------------- Auto-hide
  let hidden = false;
  let lastY = window.scrollY;
  let scrollFrame = 0;

  const revealAtEdge = (event: PointerEvent) => {
    if (event.clientY <= EDGE_REVEAL) show();
  };

  const show = () => {
    if (!hidden) return;
    hidden = false;
    bar.classList.remove("is-hidden");
    document.removeEventListener("pointermove", revealAtEdge);
  };

  const hide = () => {
    const busy =
      dock.matches(":hover") ||
      // Keyboard focus only: a link clicked with the mouse keeps focus too.
      dock.querySelector(":focus-visible") !== null ||
      launchpad?.open === true ||
      menuOpen();
    if (hidden || busy) return;
    hidden = true;
    bar.classList.add("is-hidden");
    document.addEventListener("pointermove", revealAtEdge, { passive: true });
  };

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
      });
    },
    { passive: true },
  );

  // Tabbing into a hidden Dock must bring it on screen.
  dock.addEventListener("focusin", show);

  // ---------------------------------------------------------------- Launchpad
  const search = launchpad?.querySelector<HTMLInputElement>("[data-launchpad-search]") ?? null;
  const apps = Array.from(launchpad?.querySelectorAll<HTMLAnchorElement>("[data-launchpad-app]") ?? []);
  const empty = launchpad?.querySelector<HTMLElement>("[data-launchpad-empty]") ?? null;
  const shortcut = bar.querySelector<HTMLElement>("[data-launchpad-shortcut]");
  if (shortcut && /Mac|iPhone|iPad/.test(navigator.platform)) shortcut.textContent = "⌘K";

  const filter = (query: string) => {
    const needle = query.trim().toLocaleLowerCase();
    let shown = 0;
    apps.forEach((app) => {
      const match = (app.dataset.name ?? "").toLocaleLowerCase().includes(needle);
      const cell = app.parentElement;
      if (cell) cell.hidden = !match;
      if (match) shown += 1;
    });
    if (empty) empty.hidden = shown > 0;
  };

  const openLaunchpad = () => {
    if (!launchpad || launchpad.open) return;
    closeMenu();
    launchpad.classList.remove("is-closing");
    if (search) search.value = "";
    filter("");
    launchpad.showModal();
    search?.focus();
  };

  const closeLaunchpad = (animate = true) => {
    if (!launchpad?.open || launchpad.classList.contains("is-closing")) return;
    if (!animate || reduceMotion) {
      launchpad.close();
      return;
    }
    launchpad.classList.add("is-closing");
    const done = () => {
      launchpad.classList.remove("is-closing");
      launchpad.close();
    };
    const body = launchpad.querySelector<HTMLElement>("[data-launchpad-body]");
    body?.addEventListener("animationend", done, { once: true });
    // In case the animation never runs (hidden tab, overridden styles).
    window.setTimeout(() => launchpad.open && done(), 320);
  };

  bar.querySelector("[data-launchpad-open]")?.addEventListener("click", openLaunchpad);

  if (launchpad) {
    launchpad.addEventListener("cancel", (event) => {
      event.preventDefault();
      closeLaunchpad();
    });
    // A click on the empty glass, not on an app or the search field, closes it.
    launchpad.addEventListener("click", (event) => {
      const target = event.target as Element;
      if (target.closest("[data-launchpad-app]")) closeLaunchpad(false);
      else if (!target.closest(".launchpad-search")) closeLaunchpad();
    });
    search?.addEventListener("input", () => filter(search.value));
    search?.addEventListener("keydown", (event) => {
      if (event.key !== "Enter") return;
      const first = apps.find((app) => !app.parentElement?.hidden);
      if (first) {
        event.preventDefault();
        first.click();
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
    // Shift keeps the browser's own menu within reach.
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
