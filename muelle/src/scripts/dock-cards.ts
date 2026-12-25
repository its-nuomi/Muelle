import { Flip } from "gsap/Flip";
import { dockPhrases, dockTracks } from "@/data/dock-cards";
import { gsap, prefersReducedMotion } from "@/lib/motion";

gsap.registerPlugin(Flip);

const ICON = { min: 26, max: 48 };
/** Between two things in the Dock, in icons, and the glass around them. */
const GAP = 0.2;
const GLASS = 20;
/** A press that moves less than this is a click. */
const DRAG_AFTER = 6;

/**
 * The scene where the cards are dragged into the Dock, or added with their
 * badge. The Dock shrinks to hold them and, when they cannot fit, lets go of
 * the one that has been there longest.
 */
export function initDockCards(root: HTMLElement) {
  const stage = root.querySelector<HTMLElement>("[data-cards]");
  const air = stage?.querySelector<HTMLElement>("[data-cards-air]");
  const dock = stage?.querySelector<HTMLElement>("[data-cards-dock]");
  const glass = stage?.querySelector<HTMLElement>("[data-cards-glass]");
  const says = stage?.querySelector<HTMLElement>("[data-cards-says]");
  if (!stage || !air || !dock || !glass || !says || stage.dataset.ready !== undefined) return;

  const widgets = [...stage.querySelectorAll<HTMLElement>("[data-widget]")];
  const apps = [...stage.querySelectorAll<HTMLElement>("[data-cards-app]")];
  const still = prefersReducedMotion();
  const docked = () => [...dock.querySelectorAll<HTMLElement>("[data-widget]")];
  /** In the order they arrived, the oldest first. */
  let arrivals = docked();

  const iconFor = (cards: HTMLElement[]) => {
    // A phone shows fewer apps.
    const shown = apps.filter((app) => app.offsetWidth > 0).length;
    const icons = cards.reduce((sum, card) => sum + Number(card.dataset.span), shown) + (shown + cards.length - 1) * GAP;
    return (stage.clientWidth - 24 - GLASS) / icons;
  };

  const fit = (keep?: HTMLElement) => {
    while (iconFor(docked()) < ICON.min) {
      const oldest = arrivals.find((card) => card !== keep);
      if (!oldest) break;
      arrivals = arrivals.filter((card) => card !== oldest);
      air.append(oldest);
    }
    dock.style.setProperty("--icon", `${Math.min(ICON.max, Math.floor(iconFor(docked())))}px`);
    for (const card of widgets) {
      const inside = dock.contains(card);
      card
        .querySelector("[data-badge]")
        ?.setAttribute("aria-label", `${inside ? "Remove" : "Add"} ${card.dataset.label} ${inside ? "from" : "to"} the Dock`);
    }
  };

  /** Changes the layout and moves everything from where it was. */
  const rearrange = (change: () => void, keep?: HTMLElement, held?: HTMLElement) => {
    const moving = [...widgets.filter((card) => card !== held), ...apps];
    const before = still ? null : { items: Flip.getState(moving), glass: Flip.getState(glass) };
    change();
    fit(keep);
    if (!before) return;
    Flip.from(before.items, { duration: 0.55, ease: "back.out(1.25)", scale: true, overwrite: true });
    Flip.from(before.glass, { duration: 0.45, ease: "power3.out", overwrite: true });
  };

  const place = (card: HTMLElement, inside: boolean, before: HTMLElement | null = null, held = false) => {
    const was = dock.contains(card);
    rearrange(
      () => {
        if (inside) dock.insertBefore(card, before);
        else air.append(card);
        if (inside !== was) {
          arrivals = arrivals.filter((other) => other !== card);
          if (inside) arrivals.push(card);
        }
      },
      card,
      held ? card : undefined,
    );
  };

  const toggle = (card: HTMLElement) => {
    const inside = !dock.contains(card);
    place(card, inside);
    says.textContent = `${card.dataset.label} ${inside ? "added to" : "removed from"} the Dock`;
  };

  /* ----------------------------------------------------------- Dragging */

  let suppressClick = false;

  const drag = (card: HTMLElement, start: PointerEvent) => {
    const box = card.getBoundingClientRect();
    const grab = { x: (start.clientX - box.left) / box.width, y: (start.clientY - box.top) / box.height };
    let dragging = false;

    const follow = (event: PointerEvent) => {
      gsap.set(card, { x: 0, y: 0 });
      const rest = card.getBoundingClientRect();
      gsap.set(card, {
        x: event.clientX - rest.left - grab.x * rest.width,
        y: event.clientY - rest.top - grab.y * rest.height,
      });
    };

    const move = (event: PointerEvent) => {
      if (!dragging) {
        if (Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) < DRAG_AFTER) return;
        dragging = true;
        gsap.killTweensOf(card);
        gsap.set(card, { clearProps: "transform" });
        card.classList.add("is-dragged");
      }
      const shelf = dock.getBoundingClientRect();
      const inside = event.clientY > shelf.top - 24;
      if (inside) {
        // Offsets, not boxes: the others may still be on their way.
        const x = event.clientX - shelf.left;
        const next = docked().find((other) => other !== card && other.offsetLeft + other.offsetWidth / 2 > x) ?? null;
        const after = card.nextElementSibling;
        if (!dock.contains(card) || after !== next) place(card, true, next, true);
      } else if (dock.contains(card)) {
        place(card, false, null, true);
      }
      follow(event);
    };

    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      if (!dragging) return;
      suppressClick = true;
      window.setTimeout(() => (suppressClick = false));
      card.classList.remove("is-dragged");
      gsap.to(card, { x: 0, y: 0, duration: still ? 0 : 0.4, ease: "back.out(1.4)", clearProps: "transform" });
    };

    // On the window: a card that changes lists would lose a pointer capture.
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  /* ------------------------------------------------- What each card does */

  let track = 0;
  let progress = 38;
  let phrase = 0;
  let files = 3;
  const part = (name: string) => stage.querySelector<HTMLElement>(`[${name}]`);
  const write = (name: string, text: string) => {
    const node = part(name);
    if (node) node.textContent = text;
  };

  const showProgress = () => {
    const bar = part("data-progress");
    if (bar) bar.style.width = `${progress}%`;
  };

  const skip = (by: number) => {
    track = (track + by + dockTracks.length) % dockTracks.length;
    progress = 0;
    write("data-title", dockTracks[track].title);
    write("data-artist", dockTracks[track].artist);
    const cover = part("data-cover");
    if (cover) cover.style.background = dockTracks[track].cover;
    showProgress();
  };

  const act = (card: HTMLElement) => {
    switch (card.dataset.widget) {
      case "usage": {
        const face = card.querySelector<HTMLElement>("[data-view]");
        const views = ["1", "2", "4"];
        if (face) face.dataset.view = views[(views.indexOf(face.dataset.view ?? "") + 1) % views.length];
        break;
      }
      case "quote":
        phrase = (phrase + 1) % dockPhrases.length;
        write("data-phrase", dockPhrases[phrase]);
        break;
      case "shelf":
        files = files === 9 ? 1 : files + 1;
        write("data-files", String(files));
        break;
      default:
        return;
    }
    if (!still) gsap.fromTo(card.querySelector(".dock-card"), { scale: 0.94 }, { scale: 1, duration: 0.4, ease: "back.out(3)", clearProps: "scale" });
  };

  for (const card of widgets) {
    card.addEventListener("pointerdown", (event) => {
      const onButton = (event.target as Element).closest("button");
      // A finger scrolls the page; it adds a card with a tap.
      if (event.button === 0 && event.pointerType !== "touch" && !onButton) drag(card, event);
    });
    card.addEventListener("dragstart", (event) => event.preventDefault());
    card.addEventListener("click", (event) => {
      if (suppressClick) return;
      const button = (event.target as Element).closest<HTMLElement>("button");
      if (button?.dataset.badge !== undefined || !dock.contains(card)) return toggle(card);
      if (button?.dataset.media === "play") card.querySelector(".card-media")?.toggleAttribute("data-playing");
      else if (button?.dataset.media) skip(button.dataset.media === "next" ? 1 : -1);
      else act(card);
    });
  }

  /* -------------------------------------------- Alive only while in view */

  const wander = (value: number, by: number, low: number, high: number) =>
    Math.round(Math.min(high, Math.max(low, value + (Math.random() - 0.5) * by)));
  let cpu = 26;
  let ram = 64;

  const tick = () => {
    cpu = wander(cpu, 26, 6, 72);
    ram = wander(ram, 4, 58, 70);
    for (const [name, value] of [["cpu", cpu], ["ram", ram]] as const) {
      const bar = stage.querySelector<HTMLElement>(`[data-load="${name}"]`);
      const text = stage.querySelector<HTMLElement>(`[data-value="${name}"]`);
      if (bar) bar.style.width = `${value}%`;
      if (text) text.textContent = `${value}%`;
    }
    const up = stage.querySelector<HTMLElement>('[data-value="up"]');
    const down = stage.querySelector<HTMLElement>('[data-value="down"]');
    if (up) up.textContent = `${Math.round(8 + Math.random() * 60)} KB/s`;
    if (down) down.textContent = `${(0.4 + Math.random() * 3).toFixed(1)} MB/s`;
    if (stage.querySelector(".card-media[data-playing]")) {
      progress += 1.2;
      if (progress > 100) skip(1);
      else showProgress();
    }
  };

  let timer = 0;
  new IntersectionObserver(([entry]) => {
    stage.toggleAttribute("data-live", entry.isIntersecting);
    window.clearInterval(timer);
    if (entry.isIntersecting && !still) timer = window.setInterval(tick, 1600);
  }).observe(stage);

  let width = stage.clientWidth;
  new ResizeObserver(() => {
    if (stage.clientWidth === width) return;
    width = stage.clientWidth;
    fit();
  }).observe(stage);

  fit();
  stage.dataset.ready = "";
}
