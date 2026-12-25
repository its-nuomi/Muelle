import { footerGroups, navigation } from "@/data/navigation";
import { site } from "@/data/site";

/** The drawings an app tile can carry (`AppGlyph.astro`). */
export type Glyph =
  | "anchor"
  | "star"
  | "columns"
  | "gear"
  | "question"
  | "info"
  | "github"
  | "download"
  | "grid"
  | "sparkle"
  | "list"
  | "lock"
  | "shield"
  | "document"
  | "tag"
  | "issue";

/** Gradient families, defined in `site-dock.css` as `.tint-*`. */
export type Tint =
  | "orange"
  | "pink"
  | "teal"
  | "graphite"
  | "indigo"
  | "green"
  | "night"
  | "blue"
  | "launchpad"
  | "violet"
  | "slate"
  | "red";

export interface DockApp {
  label: string;
  href: string;
  glyph: Glyph;
  tint: Tint;
  external: boolean;
}

/** How each destination looks as an app. Keyed by href so the menus keep their own labels. */
const looks: Record<string, { glyph: Glyph; tint: Tint }> = {
  "/#dock": { glyph: "anchor", tint: "orange" },
  "/features": { glyph: "star", tint: "pink" },
  "/compare": { glyph: "columns", tint: "teal" },
  "/#customize": { glyph: "gear", tint: "graphite" },
  "/#faq": { glyph: "question", tint: "indigo" },
  "/about": { glyph: "info", tint: "green" },
  "/#cards": { glyph: "grid", tint: "launchpad" },
  "/#ai-usage": { glyph: "sparkle", tint: "violet" },
  "/download": { glyph: "download", tint: "blue" },
  "/make-windows-11-look-like-mac": { glyph: "document", tint: "indigo" },
  "/changelog": { glyph: "list", tint: "slate" },
  "/privacy": { glyph: "lock", tint: "blue" },
  "/code-signing-policy": { glyph: "shield", tint: "green" },
  [site.repository]: { glyph: "github", tint: "night" },
  [site.releases]: { glyph: "tag", tint: "orange" },
  [site.issues]: { glyph: "issue", tint: "red" },
  [`${site.repository}/blob/main/LICENSE`]: { glyph: "document", tint: "graphite" },
};

const fallback = { glyph: "document", tint: "slate" } as const;
const isExternal = (href: string) => /^https?:\/\//.test(href);

const app = (label: string, href: string): DockApp => ({
  label,
  href,
  ...(looks[href] ?? fallback),
  external: isExternal(href),
});

/** The pages kept in the Dock, in the main navigation's order. */
export const dockApps: DockApp[] = navigation.map(({ label, href }) => app(label, href));

/** Hidden on narrow screens, where Launchpad still lists them. */
export const optionalDockApps = new Set(["/compare", "/about", "/#faq"]);

export const githubApp = app("GitHub", site.repository);

export const downloadApp: DockApp = {
  label: "Download for Windows",
  href: site.download,
  glyph: "download",
  tint: "blue",
  external: false,
};

/** Every destination of the site once: the Dock's first, then the footer's. */
export const launchpadApps: DockApp[] = (() => {
  const seen = new Set<string>();
  const all = [
    ...dockApps,
    ...footerGroups.flatMap((group) => group.links.map(({ label, href }) => app(label, href))),
  ];
  return all.filter(({ href }) => !seen.has(href) && seen.add(href));
})();
