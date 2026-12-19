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

export function SectionIcon({ section }: { section: SectionId }) {
  const [top, bottom] = TILES[section];
  const gradient = `tile-${section}`;
  return (
    <svg className="nav-icon" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
      <defs>
        <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor={top} />
          <stop offset="1" stopColor={bottom} />
        </linearGradient>
      </defs>
      <rect width="24" height="24" rx="5.5" fill={`url(#${gradient})`} />
      {GLYPHS[section]}
    </svg>
  );
}
