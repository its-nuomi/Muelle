/**
 * Sidebar icons in the style of macOS System Settings: a white glyph on a
 * rounded tile of the section's colour. Static markup, so it lives outside
 * the components that use it.
 */

import type { ReactNode } from "react";

export type SectionId = "appearance" | "dock" | "windows" | "menubar" | "island" | "search" | "system";

const TILES: Record<SectionId, [string, string]> = {
  appearance: ["#5c5c62", "#1c1c1e"],
  dock: ["#4aa3ff", "#0a6cf0"],
  windows: ["#b57bff", "#7d3ff0"],
  menubar: ["#ff9f45", "#f0640a"],
  island: ["#ff6b8f", "#e0245e"],
  search: ["#4fd08a", "#17944f"],
  system: ["#a1a1a6", "#6e6e73"],
};

const GLYPHS: Record<SectionId, ReactNode> = {
  // A circle half light, half dark, as macOS draws Appearance.
  appearance: (
    <>
      <circle cx="12" cy="12" r="6.6" fill="none" stroke="#fff" strokeWidth="1.6" />
      <path d="M12 5.4a6.6 6.6 0 0 1 0 13.2z" fill="#fff" />
    </>
  ),
  // A dock: three icons on a shelf.
  dock: (
    <>
      <rect x="4" y="14.5" width="16" height="5" rx="1.6" fill="#fff" opacity="0.55" />
      <rect x="6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="10.3" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="14.6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
    </>
  ),
  // Two overlapping windows.
  windows: (
    <>
      <rect x="4.5" y="5.5" width="11" height="8.5" rx="1.4" fill="#fff" opacity="0.55" />
      <rect x="8.5" y="9.5" width="11" height="9" rx="1.4" fill="#fff" />
      <rect x="8.5" y="9.5" width="11" height="2.2" rx="1" fill="#000" opacity="0.18" />
    </>
  ),
  // A bar across the top of a screen.
  menubar: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="2" fill="#fff" opacity="0.55" />
      <rect x="4" y="5" width="16" height="3.6" rx="1.6" fill="#fff" />
      <circle cx="16.8" cy="6.8" r="0.9" fill="#f0640a" />
    </>
  ),
  // The notch hanging from the top edge of a screen.
  island: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="2" fill="#fff" opacity="0.55" />
      <path d="M7 5h10v1.6a3 3 0 0 1-3 3h-4a3 3 0 0 1-3-3z" fill="#fff" />
    </>
  ),
  // A magnifying glass.
  search: (
    <g fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round">
      <circle cx="10.5" cy="10.5" r="4.8" />
      <path d="m14.2 14.2 4.3 4.3" />
    </g>
  ),
  // A gear.
  system: (
    <path
      fill="#fff"
      d="M924.8 626.1l-65.4-55.9c3.1-19 4.7-38.4 4.7-57.7s-1.6-38.8-4.7-57.7l65.4-55.9a32.03 32.03 0 0 0 9.3-35.2l-.9-2.6a442.5 442.5 0 0 0-79.6-137.7l-1.8-2.1a32.12 32.12 0 0 0-35.1-9.5l-81.2 28.9c-30-24.6-63.4-44-99.6-57.5l-15.7-84.9a32.05 32.05 0 0 0-25.8-25.7l-2.7-.5c-52-9.4-106.8-9.4-158.8 0l-2.7.5a32.05 32.05 0 0 0-25.8 25.7l-15.8 85.3a353.4 353.4 0 0 0-98.9 57.3l-81.8-29.1a32 32 0 0 0-35.1 9.5l-1.8 2.1a445.9 445.9 0 0 0-79.6 137.7l-.9 2.6c-4.5 12.5-.8 26.5 9.3 35.2l66.2 56.5c-3.1 18.8-4.6 38-4.6 57c0 19.2 1.5 38.4 4.6 57l-66 56.5a32.03 32.03 0 0 0-9.3 35.2l.9 2.6c18.1 50.3 44.8 96.8 79.6 137.7l1.8 2.1a32.12 32.12 0 0 0 35.1 9.5l81.8-29.1c29.8 24.5 63 43.9 98.9 57.3l15.8 85.3a32.05 32.05 0 0 0 25.8 25.7l2.7.5a448.3 448.3 0 0 0 158.8 0l2.7-.5a32.05 32.05 0 0 0 25.8-25.7l15.7-84.9c36.2-13.6 69.6-32.9 99.6-57.5l81.2 28.9a32 32 0 0 0 35.1-9.5l1.8-2.1c34.8-41.1 61.5-87.4 79.6-137.7l.9-2.6c4.3-12.4.6-26.3-9.5-35m-412.3 52.2c-97.1 0-175.8-78.7-175.8-175.8s78.7-175.8 175.8-175.8s175.8 78.7 175.8 175.8s-78.7 175.8-175.8 175.8"
      transform="translate(1.8 1.8) scale(0.01953125)"
    />
  ),
};

/** The look every tile shares: a white glyph on the tile's gradient. */
function Tile({ id, colors: [top, bottom], className, size, children }: {
  id: string; colors: [string, string]; className?: string; size: number; children: ReactNode;
}) {
  return (
    <svg className={className} viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <defs>
        <linearGradient id={`tile-${id}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor={top} />
          <stop offset="1" stopColor={bottom} />
        </linearGradient>
      </defs>
      <rect width="24" height="24" rx="5.5" fill={`url(#tile-${id})`} />
      {children}
    </svg>
  );
}

export function SectionIcon({ section }: { section: SectionId }) {
  return <Tile id={section} colors={TILES[section]} className="nav-icon" size={22}>{GLYPHS[section]}</Tile>;
}

const BLUE: [string, string] = ["#4aa3ff", "#0a6cf0"];
const GREY: [string, string] = TILES.system;
const FOLDER = "M5 8.2A1.7 1.7 0 0 1 6.7 6.5h3l1.7 1.8h5.9A1.7 1.7 0 0 1 19 10v6a1.7 1.7 0 0 1-1.7 1.7H6.7A1.7 1.7 0 0 1 5 16z";
const PAGE = "M8.3 5h4.9L17 8.8v8.7A1.5 1.5 0 0 1 15.5 19H8.3a1.5 1.5 0 0 1-1.5-1.5v-11A1.5 1.5 0 0 1 8.3 5z";
/** Strokes on a tile. */
const line = (d: string, color = "#fff") =>
  <path d={d} fill="none" stroke={color} strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />;

/** What the search can find and where it looks, told apart by color in lists
 * that would otherwise be rows of words. */
const KINDS = {
  apps: [BLUE, line("M12 6 7.5 17.5M12 6l4.5 11.5M6 14.3h12")],
  settings: [GREY, GLYPHS.system],
  folders: [["#5cc8f5", "#1f8fd6"], <path d={FOLDER} fill="#fff" />],
  files: [["#a7b0be", "#6b7687"], <path d={PAGE} fill="#fff" />],
  contents: [["#ffb54a", "#f0830a"], <><path d={PAGE} fill="#fff" />{line("M9.3 11h5M9.3 13.5h5M9.3 16h3", "#f0830a")}</>],
  definitions: [["#ff7a6b", "#e03a2e"], <><path d="M5 7.2c2.5-1 4.8-.8 6.4.5v10c-1.6-1.2-3.9-1.4-6.4-.5zM19 7.2c-2.5-1-4.8-.8-6.4.5v10c1.6-1.2 3.9-1.4 6.4-.5z" fill="#fff" /></>],
  calculator: [["#ffa64a", "#f07a0a"], line("M8.5 6v5M6 8.5h5M13.5 8.5H18M6.5 14l3.5 3.5M10 14l-3.5 3.5M13.5 14.5H18M13.5 17H18")],
  addresses: [["#5ad0c8", "#17978f"], line("M10.3 13.7a3 3 0 0 0 4.3 0l2.5-2.5a3 3 0 0 0-4.3-4.3l-.8.8M13.7 10.3a3 3 0 0 0-4.3 0l-2.5 2.5a3 3 0 0 0 4.3 4.3l.8-.8")],
  web: [BLUE, line("M12 5.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM5.5 12h13M12 5.5c-4 4-4 9 0 13M12 5.5c4 4 4 9 0 13")],
  learn: [["#b57bff", "#7d3ff0"], <path d="m12 5 2.1 4.5 4.9.6-3.6 3.4.9 4.9-4.3-2.4-4.3 2.4.9-4.9L5 10.1l4.9-.6z" fill="#fff" />],
  history: [GREY, line("M12 5.8a6.2 6.2 0 1 0 0 12.4 6.2 6.2 0 0 0 0-12.4zM12 8.7V12l2.3 1.7")],
  desktop: [BLUE, <path d="M6.3 6h11.4A1.3 1.3 0 0 1 19 7.3v7a1.3 1.3 0 0 1-1.3 1.3h-4.2V17H15a.8.8 0 0 1 0 1.6H9A.8.8 0 0 1 9 17h1.5v-1.4H6.3A1.3 1.3 0 0 1 5 14.3v-7A1.3 1.3 0 0 1 6.3 6z" fill="#fff" />],
  documents: [["#5cc8f5", "#1f8fd6"], <><path d={PAGE} fill="#fff" />{line("M9.3 11h5M9.3 13.5h5M9.3 16h3", "#1f8fd6")}</>],
  downloads: [["#4fd08a", "#17944f"], line("M12 5.8v8M8.7 10.7 12 14l3.3-3.3M6.5 17.7h11")],
  pictures: [["#ff8fb0", "#e0457a"], <><path d="M6.5 6.5h11A1.5 1.5 0 0 1 19 8v8a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 16V8a1.5 1.5 0 0 1 1.5-1.5z" fill="#fff" /><path d="m6.3 16 3.6-4.5 2.5 2.9 1.8-2 3.5 3.6z" fill="#e0457a" /><circle cx="15.5" cy="9.6" r="1.3" fill="#e0457a" /></>],
  music: [["#ff6b7d", "#e8213f"], <><path d="M9.6 7.3 17.5 5.5v9.3h-1.7V9.3L11.3 10.3v6.2H9.6z" fill="#fff" /><ellipse cx="9" cy="16.5" rx="2.3" ry="1.8" fill="#fff" /><ellipse cx="15.2" cy="14.9" rx="2.3" ry="1.8" fill="#fff" /></>],
  videos: [["#b57bff", "#7d3ff0"], <><rect x="4.5" y="7.5" width="10.5" height="9" rx="1.8" fill="#fff" /><path d="m16 11 3.5-2.3v6.6L16 13z" fill="#fff" /></>],
  added: [BLUE, <><path d={FOLDER} fill="#fff" />{line("M12 10.7v4.6M9.7 13h4.6", "#0a6cf0")}</>],
  excluded: [["#ff7a6b", "#e03a2e"], <><path d={FOLDER} fill="#fff" />{line("M9.7 13h4.6", "#e03a2e")}</>],
  hidden: [GREY, line("M5 12c1.8-3 4.2-4.5 7-4.5s5.2 1.5 7 4.5c-1.8 3-4.2 4.5-7 4.5S6.8 15 5 12zM12 10.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4zM6.5 17.5l11-11")],
  refresh: [GREY, line("M17.8 10A6.2 6.2 0 0 0 6.5 9.3M6.2 6.5v3h3M6.2 14a6.2 6.2 0 0 0 11.3.7M17.8 17.5v-3h-3")],
  index: [GREY, line("M6 7.5h12M6 12h12M6 16.5h7")],
} satisfies Record<string, [[string, string], ReactNode]>;

export type KindId = keyof typeof KINDS;

export function KindIcon({ kind }: { kind: KindId }) {
  const [colors, glyph] = KINDS[kind];
  return <Tile id={`kind-${kind}`} colors={colors} size={22}>{glyph}</Tile>;
}
