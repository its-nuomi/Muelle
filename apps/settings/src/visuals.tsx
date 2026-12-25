import { type CSSProperties, type ReactNode } from "react";
import type { Appearance, Config, DockDensity, DockPosition, DockWidget, GenieSpeed, IslandStyle, PlayerStyle, UsageGauge, WeatherStyle, WindowPreviews } from "./config";
export { MascotPreview } from "./MascotPreview";
import claudeLogo from "./assets/usage/claude.svg";
import codexLogo from "./assets/usage/codex.svg";
import downloadsIcon from "./assets/icons/downloads.webp";
import explorerIcon from "./assets/icons/file-explorer.webp";
import finderIcon from "./assets/icons/finder.webp";
import trashIcon from "./assets/icons/recycle-bin.webp";

const PATHS = {
  size: <><rect x="3" y="9" width="6" height="6" rx="1.5" /><rect x="13" y="5" width="9" height="14" rx="2" /></>,
  magnification: <><circle cx="10" cy="10" r="6" /><path d="m15 15 5 5M7 10h6m-3-3v6" /></>,
  hide: <><path d="M3 9V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v4M3 15v4a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-4M8 12h8m-3-3 3 3-3 3" /></>,
  bounce: <><rect x="8" y="9" width="8" height="8" rx="2" /><path d="m9 5 3-3 3 3M12 2v5M6 21h12" /></>,
  mascot: <><path d="M6 13a6 6 0 0 0 12 0v-2H6zM8 11V7m8 4V7M4 9l-2-3m18 3 2-3M6 13H3m15 0h3M6 16l-3 3m15-3 3 3" /><circle cx="8" cy="6" r="1" /><circle cx="16" cy="6" r="1" /></>,
  indicators: <><rect x="3" y="4" width="7" height="10" rx="2" /><rect x="14" y="4" width="7" height="10" rx="2" /><circle cx="6.5" cy="19" r="1" fill="currentColor" /><circle cx="17.5" cy="19" r="1" fill="currentColor" /></>,
  recents: <><path d="M4 10a8 8 0 1 1 1 8M4 4v6h6m2-3v5l3 2" /></>,
  divider: <><rect x="2" y="8" width="7" height="8" rx="1.5" /><path d="M12 5v14" /><rect x="15" y="8" width="7" height="8" rx="1.5" /></>,
  jumpList: <><rect x="4" y="3" width="16" height="18" rx="2" /><path d="M8 7h5M8 11h8M8 14.5h8M8 18h8" /></>,
  folder: <path d="M3 7V5a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" />,
  windows: <><rect x="3" y="3" width="13" height="11" rx="2" /><path d="M8 17v2a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-9a2 2 0 0 0-2-2" /><path d="M6 7h7" /></>,
  genie: <><path d="M4 4h16v9c0 4-8 3-8 7M4 4v9c0 4 8 3 8 7M9 21h6M7 8h10" /></>,
  shimmer: <><path d="M4 5h16M4 12h16M4 19h16" /><path d="m8 9 4-4 4 4M8 15l4-4 4 4" /></>,
  menu: <><rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 9h18m-5-3h2M6 6h1" /></>,
  music: <><path d="M9 17V5l12-2v12M9 9l12-2" /><ellipse cx="6" cy="18" rx="3" ry="2" /><ellipse cx="18" cy="16" rx="3" ry="2" /></>,
  ai: <><path d="m12 2 2.6 7.4L22 12l-7.4 2.6L12 22l-2.6-7.4L2 12l7.4-2.6z" /></>,
  headphones: <><path d="M4 14v-3a8 8 0 0 1 16 0v3" /><rect x="3" y="12" width="4" height="8" rx="2" /><rect x="17" y="12" width="4" height="8" rx="2" /></>,
  start: <><path d="M12 3v9M6 5a9 9 0 1 0 12 0" /></>,
  language: <><circle cx="12" cy="12" r="10" /><ellipse cx="12" cy="12" rx="4" ry="10" /><path d="M2 12h20" /></>,
  updates: <><path d="M20 8a8 8 0 0 0-14-3L3 8m0-5v5h5m-4 8a8 8 0 0 0 14 3l3-3m-5 0h5v5" /></>,
  reset: <><path d="M3 10a9 9 0 1 1 1 8M3 4v6h6" /></>,
  clipboard: <><rect x="8" y="3" width="8" height="4" rx="1" /><path d="M8 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2" /></>,
  tint: <path d="M12 3c3.5 4.200 6 7.300 6 10.6a6 6 0 0 1-12 0C6 10.300 8.5 7.200 12 3z" />,
  click: <><path d="m9 9 11 4-5 2-2 5z" /><path d="M4 9H2m5.5-4.5L6 3M9 4V2" /></>,
  spaces: <><rect x="3" y="5" width="8" height="6" rx="1.5" /><rect x="13" y="5" width="8" height="6" rx="1.5" /><rect x="3" y="13" width="8" height="6" rx="1.5" /><rect x="13" y="13" width="8" height="6" rx="1.5" /></>,
  info: <><circle cx="12" cy="12" r="9" /><path d="M12 11v5.5M12 7.5v.1" /></>,
  import: <path d="M12 3v11m-4-4 4 4 4-4M4 15v3a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-3" />,
  star: <path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1 6.2-5.5-2.9-5.5 2.9 1-6.2L3 9.6l6.2-.9z" />,
  external: <><path d="M14 3h7v7m0-7L10 14M10 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-5" /></>,
} satisfies Record<string, ReactNode>;

export function SettingIcon({ name, size = 18 }: { name: keyof typeof PATHS; size?: number }) {
  return <svg viewBox="0 0 24 24" width={size} height={size} fill={name === "star" ? "#f5c344" : "none"} stroke={name === "star" ? "#d69b16" : "currentColor"} strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{PATHS[name]}</svg>;
}

const MINI_ICONS = <><i /><i /><i /><i /><i /></>;

const DENSITY_PREVIEW_SPACING = {
  compact: { gap: 3, padding: 2.25 },
  normal: { gap: 4.5, padding: 3.375 },
  spacious: { gap: 6, padding: 4.5 },
} satisfies Record<DockDensity, CSSProperties>;

/** A closer view for comparing spacing, independent of the desktop layout. */
export function DockDensityPreview({ density }: { density: DockDensity }) {
  return <span className="preview-density">
    <span className="preview-dock" data-density={density}
      style={DENSITY_PREVIEW_SPACING[density]}>{MINI_ICONS}</span>
  </span>;
}

/** Illustrations only: no window capture, network, timers or animation loop. */
export function DockPreview({ position, iconSize, wallpaper, density = "normal" }: { position: DockPosition; iconSize: number; wallpaper: string | null; density?: DockDensity }) {
  return <span className="preview-screen">
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <span className="preview-topbar"><i /><i /><i /></span>
    <span className="preview-window"><i /><i /><i /></span>
    <span className="preview-dock" data-position={position} data-density={density}
      style={{ "--mini-icon": `${6 + (iconSize - 32) / 16}px` } as CSSProperties}>{MINI_ICONS}</span>
  </span>;
}

type Theme = Exclude<Appearance, "auto">;

/** One theme's bar and dock over the wallpaper. Each layer carries its own
 * wallpaper: a clipped layer cannot blur what lies outside it. */
function ThemeLayer({ theme, wallpaper, half, dark }: { theme: Theme; wallpaper: string | null; half?: boolean; dark?: boolean }) {
  return <span className="theme-layer" data-theme={theme} data-half={half ? "" : undefined} data-dark={dark ? "" : undefined}>
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <span className="theme-bar"><i /><i /><i /><b /></span>
    <span className="theme-dock">{MINI_ICONS}</span>
  </span>;
}

/** CSS material previews. Adaptive choices show both Windows palettes. */
export function ThemePreview({ appearance, wallpaper }: { appearance: Appearance; wallpaper: string | null }) {
  return <span className="preview-screen preview-theme">
    {appearance === "auto"
      ? <><ThemeLayer theme="light" wallpaper={wallpaper} /><ThemeLayer theme="dark" wallpaper={wallpaper} half /></>
      : appearance === "frosted" || appearance === "liquidGlass"
      ? <><ThemeLayer theme={appearance} wallpaper={wallpaper} /><ThemeLayer theme={appearance} wallpaper={wallpaper} half dark /></>
      : <ThemeLayer theme={appearance} wallpaper={wallpaper} />}
  </span>;
}

/** A miniature menu bar: the app's name, status icons and the clock. */
function MiniBar({ className }: { className?: string }) {
  return <span className={className ? `mini-bar ${className}` : "mini-bar"}>
    <b className="mini-bar-app" />
    <span className="mini-bar-status"><i /><i /><i /><b /></span>
  </span>;
}

/** What plays, as the island shows it: cover, title and a waveform. */
function NowPlaying() {
  return <>
    <span className="preview-album"><svg viewBox="0 0 16 16"><path d="M6 11V4l6-1v7M6 6l6-1" /><ellipse cx="4" cy="12" rx="2" ry="1.5" /><ellipse cx="10" cy="11" rx="2" ry="1.5" /></svg></span>
    <span className="bar-song"><i /><i /></span>
    <span className="bar-wave"><i /><i /><i /><i /></span>
  </>;
}

/** The notch hangs from the bar's top edge, curving into it; the bubbles
 * sit inside the bar, one for the music and one for the AI limits. */
export function IslandPreview({ style, wallpaper }: { style: IslandStyle; wallpaper: string | null }) {
  return <span className="preview-screen preview-screen-island" data-style={style}>
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <MiniBar />
    {style === "notch"
      ? <span className="island-notch">
        <svg viewBox="0 0 140 26" preserveAspectRatio="none"><path d="M0 0h140c-7 0-9 3-9 8v8c0 6-4 10-10 10H19C13 26 9 22 9 16V8C9 3 7 0 0 0z" /></svg>
        <span className="island-content"><NowPlaying /></span>
      </span>
      : <span className="island-bubbles">
        <span className="island-bubble"><NowPlaying /></span>
        <span className="island-bubble"><img src={claudeLogo} alt="" /><b>40%</b></span>
      </span>}
    <span className="preview-window island-window"><i /><i /><i /></span>
  </span>;
}

/** The player's popup in each design: the classic panel stacks cover, controls
 * and progress; the card puts them in one row, with the library, volume,
 * shuffle and repeat under it, where the dock draws them (`panels.rs`). */
export function PlayerStylePreview({ style, wallpaper }: { style: PlayerStyle; wallpaper: string | null }) {
  return <span className="preview-screen preview-player">
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <span className="player-panel" data-style={style}>
      <span className="player-art" />
      <span className="player-song"><i /><i /></span>
      <span className="player-controls">
        <svg viewBox="0 0 12 12"><path d="M2 2h1.5v8H2zM10 2v8L4 6z" /></svg>
        <span className="player-play"><svg viewBox="0 0 12 12"><path d="M3 2h2v8H3zM7 2h2v8H7z" /></svg></span>
        <svg viewBox="0 0 12 12"><path d="M8.500 2H10v8H8.500zM2 2l6 4-6 4z" /></svg>
      </span>
      <span className="player-progress"><i /></span>
      {style === "card" ? <>
        <svg className="player-line player-library" viewBox="0 0 12 12"><path d="M2 3h8M2 6h8M2 9h5" /></svg>
        <span className="player-volume">
          <svg viewBox="0 0 12 12"><path d="M1.5 4.5h2l3-2.5v8l-3-2.5h-2z" /></svg>
          <i />
        </span>
        <span className="player-modes">
          <svg className="player-line" viewBox="0 0 12 12"><path d="M1 3.5h2.5l5 5H11M1 8.5h2.5l5-5H11M9.5 2 11 3.5 9.5 5M9.5 7 11 8.5 9.5 10" /></svg>
          <svg className="player-line" viewBox="0 0 12 12"><path d="M2 6V4.5A1.5 1.5 0 0 1 3.5 3H10M8.5 1.5 10 3 8.5 4.5M10 6v1.5A1.5 1.5 0 0 1 8.5 9H2M3.5 10.5 2 9l1.5-1.5" /></svg>
        </span>
      </> : null}
    </span>
  </span>;
}

/** A quota's circle, filled as far as it is used. */
function UsageRing({ used, color }: { used: number; color: string }) {
  return <svg className="bar-ring" viewBox="0 0 20 20">
    <circle cx="10" cy="10" r="7.5" fill="none" stroke="currentColor" strokeOpacity=".22" strokeWidth="2.6" />
    <circle cx="10" cy="10" r="7.5" fill="none" stroke={color} strokeWidth="2.6" strokeLinecap="round"
      strokeDasharray={`${(used / 100) * 47.1} 47.1`} transform="rotate(-90 10 10)" />
  </svg>;
}

/** One AI's usage in the bar with each design of its percentage: in the notch,
 * classic shows logo, percentage and circle; in capsules, logo and percentage;
 * circle puts the circle before the percentage; border fills the rim. */
export function UsageGaugePreview({ gauge, notch = false, wallpaper }: { gauge: UsageGauge; notch?: boolean; wallpaper: string | null }) {
  const inNotch = notch && gauge !== "border";
  const content = gauge === "ring"
    ? <><UsageRing used={40} color="#d97757" /><b>40%</b></>
    : <>
        <img src={claudeLogo} alt="" />
        <b>40%</b>
        {inNotch ? <UsageRing used={40} color="#d97757" /> : null}
      </>;
  return <span className="preview-screen preview-gauge" data-notch={inNotch ? "" : undefined}>
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <MiniBar />
    {inNotch
      ? <span className="island-notch gauge-notch" data-gauge={gauge}>
          <svg viewBox="0 0 140 26" preserveAspectRatio="none"><path d="M0 0h140c-7 0-9 3-9 8v8c0 6-4 10-10 10H19C13 26 9 22 9 16V8C9 3 7 0 0 0z" /></svg>
          <span className="island-content">{content}</span>
        </span>
      : <span className="island-bubble gauge-capsule" data-gauge={gauge}>
          {gauge === "border" ? <svg className="gauge-rim" viewBox="0 0 52 19">
            <rect x="1" y="1" width="50" height="17" rx="8.5" />
            <rect x="1" y="1" width="50" height="17" rx="8.5" pathLength="100" strokeDasharray="40 100" />
          </svg> : null}
          {content}
        </span>}
  </span>;
}

/** Only the island's equalizer: the bars the option adds, nothing else. */
export function MusicVisualizerPreview({ on }: { on: boolean }) {
  return <span className="preview-visualizer" data-on={on ? "" : undefined}>
    <span className="viz-bars"><i /><i /><i /><i /></span>
  </span>;
}

/** A screen with the search window, the launcher's grid, or both. */
export function LaunchStylePreview({ style }: { style: "spotlight" | "launchpad" | "both" }) {
  const bar = (y: number) => <rect x="34" y={y} width="52" height="8" rx="4" fill="currentColor" opacity=".55" />;
  const grid = (top: number, rows: number) => Array.from({ length: rows * 5 }, (_, i) => (
    <rect key={i} x={32 + (i % 5) * 12} y={top + Math.floor(i / 5) * 11} width="8" height="8" rx="2" fill="var(--accent)" />
  ));
  return <svg className="preview-speed" viewBox="0 0 120 48">
    {style === "spotlight" ? <>
      {bar(6)}
      {[18, 26, 34].map((y) => <rect key={y} x="34" y={y} width="52" height="5" rx="2" fill="currentColor" opacity=".25" />)}
    </> : null}
    {style === "launchpad" ? <>{bar(3)}{grid(15, 3)}</> : null}
    {style === "both" ? <>{bar(4)}{bar(15)}{grid(27, 2)}</> : null}
  </svg>;
}

const TINTS = ["#0a84ff", "#bf5af2", "#ff375f", "#ff9f0a", "#30d158", "#8e8e93"];

/** The colours tinted icons can take; an empty value follows Windows. */
export function TintSwatches({ value, auto, custom, onChange }: {
  value: string;
  auto: string;
  custom: string;
  onChange: (value: string) => void;
}) {
  const own = value !== "" && !TINTS.includes(value);
  return <span className="tint-swatches">
    <button type="button" className="push" aria-pressed={value === ""} onClick={() => onChange("")}>{auto}</button>
    {TINTS.map((tint) => (
      <button key={tint} type="button" className="tint-swatch" aria-label={tint} aria-pressed={value === tint}
        style={{ background: tint }} onClick={() => onChange(tint)} />
    ))}
    <input type="color" className="tint-swatch" aria-label={custom} title={custom} data-chosen={own}
      value={value || "#0a84ff"} onChange={(event) => onChange(event.currentTarget.value)} />
  </span>;
}

/** The left end of the menu bar with one look of the icon. */
export function MenuIconPreview({ icon, picture }: { icon: "ring" | "windows" | "macos" | "custom"; picture?: string | null }) {
  return <span className="preview-menu-icon">
    {icon === "custom" && picture ? <img src={picture} alt="" /> : icon === "macos" ? (
      <svg viewBox="0 0 26 26" fill="currentColor" aria-hidden="true">
        <path d="M23.934 18.947c-.598 1.324-.884 1.916-1.652 3.086c-1.073 1.634-2.588 3.673-4.461 3.687c-1.666.014-2.096-1.087-4.357-1.069c-2.261.011-2.732 1.089-4.4 1.072c-1.873-.017-3.307-1.854-4.381-3.485c-3.003-4.575-3.32-9.937-1.464-12.79C4.532 7.425 6.61 6.237 8.561 6.237c1.987 0 3.236 1.092 4.879 1.092c1.594 0 2.565-1.095 4.863-1.095c1.738 0 3.576.947 4.889 2.581c-4.296 2.354-3.598 8.49.742 10.132M16.559 4.408c.836-1.073 1.47-2.587 1.24-4.131c-1.364.093-2.959.964-3.891 2.092c-.844 1.027-1.544 2.553-1.271 4.029c1.488.048 3.028-.839 3.922-1.99" />
      </svg>
    ) : (
      <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
        {icon === "ring" ? <circle cx="8" cy="8" r="5.2" fill="none" stroke="currentColor" strokeWidth="1.6" /> : null}
        {icon === "windows" ? <path d="M2 2h5.5v5.5H2zM8.5 2H14v5.5H8.5zM2 8.5h5.5V14H2zM8.5 8.5H14V14H8.5z" /> : null}
        {icon === "custom" ? <path d="M8 3v10M3 8h10" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" /> : null}
      </svg>
    )}
    <i />
  </span>;
}

export function SpeedPreview({ speed }: { speed: GenieSpeed }) {
  return <svg className="preview-speed" viewBox="0 0 120 48" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
    <rect x="20" y="4" width="36" height="24" rx="4" opacity=".65" /><path d="M20 11h36" opacity=".35" />
    <path d="M63 16c17 0 7 23 23 23m-5-4 5 4-5 3" stroke="var(--accent)" />
    {speed !== "normal" ? <path d="M12 12H5m7 6H2m10 6H5" opacity=".4" /> : null}
    {speed === "faster" ? <path d="M8 6H3m5 24H3" opacity=".25" /> : null}
    <rect x="88" y="34" width="16" height="10" rx="2" fill="var(--accent)" stroke="none" />
  </svg>;
}

/* ---------------------------------------------------------------- Menu bar
 * Small pictures of what each option adds, drawn as the bar draws it: a dark
 * glass strip with white type. Static: no timers, data or system reads. */

/** A slice of the menu bar holding `children`. */
function BarStrip({ children }: { children: ReactNode }) {
  return <span className="bar-strip">{children}</span>;
}

const BAR_ICONS = {
  mouse: <><rect x="6" y="2.5" width="12" height="19" rx="6" /><path d="M12 2.5v6" /></>,
  headset: <><path d="M4 15v-3a8 8 0 0 1 16 0v3" /><rect x="3.5" y="13" width="3.5" height="6" rx="1.5" /><rect x="17" y="13" width="3.5" height="6" rx="1.5" /><path d="M18.8 19c0 2-2 3-5 3" /><circle cx="12.5" cy="22" r="1.4" /></>,
  bell: <><path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z" /><path d="M10 20.5a2 2 0 0 0 4 0" /></>,
  start: <><rect x="4" y="4" width="7" height="7" rx="1" /><rect x="13" y="4" width="7" height="7" rx="1" /><rect x="4" y="13" width="7" height="7" rx="1" /><rect x="13" y="13" width="7" height="7" rx="1" /></>,
} satisfies Record<string, ReactNode>;

function BarIcon({ name }: { name: keyof typeof BAR_ICONS }) {
  return <svg className="bar-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">{BAR_ICONS[name]}</svg>;
}

/** The island with a song playing. */
export function MusicTilePreview() {
  return <BarStrip>
    <span className="bar-pill">
      <span className="preview-album"><svg viewBox="0 0 16 16"><path d="M6 11V4l6-1v7M6 6l6-1" /><ellipse cx="4" cy="12" rx="2" ry="1.5" /><ellipse cx="10" cy="11" rx="2" ry="1.5" /></svg></span>
      <span className="bar-song"><i /><i /></span>
      <span className="bar-wave"><i /><i /><i /><i /></span>
    </span>
  </BarStrip>;
}

/** Two providers' limits with their own logos and rings, as the island shows them. */
export function UsageTilePreview() {
  return <BarStrip>
    <span className="bar-item"><img className="bar-logo" src={claudeLogo} alt="" /><b>40%</b><UsageRing used={40} color="#d97757" /></span>
    <span className="bar-item"><img className="bar-logo" src={codexLogo} alt="" /><b>57%</b><UsageRing used={57} color="#7fb2ff" /></span>
  </BarStrip>;
}

/** A mouse and headphones with their charge, as in the bar. */
export function AccessoriesTilePreview() {
  return <BarStrip>
    <span className="bar-item"><BarIcon name="mouse" /><b>82%</b></span>
    <span className="bar-item"><BarIcon name="headset" /><b>64%</b></span>
  </BarStrip>;
}

/** CPU and memory over upload and download, as two tight columns. */
export function MonitorTilePreview() {
  return <BarStrip>
    <span className="bar-columns">
      <span><b>CPU</b> 39%</span><span><b>↑</b> 5 KB/s</span>
      <span><b>RAM</b> 83%</span><span><b>↓</b> 3 KB/s</span>
    </span>
  </BarStrip>;
}

/** The bell at the bar's end, after the clock. */
export function NotificationsTilePreview() {
  return <BarStrip>
    <span className="bar-item bar-clock"><b>10:56</b></span>
    <span className="bar-item bar-bell"><BarIcon name="bell" /><i /></span>
  </BarStrip>;
}

/** Two displays, each with its bar. */
export function DisplaysTilePreview() {
  const screen = (wide: boolean) => <span className="mini-display" data-wide={wide ? "" : undefined}>
    <span className="mini-display-bar"><i /><i /></span>
  </span>;
  return <span className="mini-displays">{screen(false)}{screen(true)}</span>;
}

/** A window preview card: the capture over the window's title. */
function PreviewCard() {
  return <span className="hover-card"><b /><i /></span>;
}

/** The pointer on the middle icon of a dock, and what then shows above it:
 * one app's preview, the previews of an app with two windows (two dots
 * under its icon), or only the app's name. */
export function HoverPreview({ mode, wallpaper }: { mode: WindowPreviews; wallpaper: string | null }) {
  return <span className="preview-screen preview-hover" data-mode={mode}>
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    {mode === "never"
      ? <span className="hover-name"><i /></span>
      : <span className="hover-cards">{mode === "multiple" ? <><PreviewCard /><PreviewCard /></> : <PreviewCard />}</span>}
    <span className="preview-dock hover-dock" style={{ "--mini-icon": "8px" } as CSSProperties}>{MINI_ICONS}</span>
    {mode === "multiple" ? <span className="hover-dots"><i /><i /></span> : null}
    <svg className="hover-pointer" viewBox="0 0 12 16"><path d="M1 1v12l3.2-3 2.3 5 2-.9-2.2-4.9H10z" /></svg>
  </span>;
}

export type HidingMode = "visible" | "automatic" | "intelligent";

/** How the bar or the dock hides: always there; gone until the pointer
 * reaches its edge; gone only while a window reaches under it. */
export function HidingPreview({ mode, target, wallpaper }: { mode: HidingMode; target: "bar" | "dock"; wallpaper: string | null }) {
  return <span className="preview-screen preview-hiding" data-mode={mode} data-target={target}>
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    {target === "bar"
      ? <MiniBar className="hiding-subject" />
      : <span className="preview-dock hiding-subject" data-position="bottom" style={{ "--mini-icon": "6px" } as CSSProperties}>{MINI_ICONS}</span>}
    <span className="preview-window hiding-window"><i /><i /><i /></span>
    {mode === "automatic" ? <svg className="hiding-pointer" viewBox="0 0 12 16"><path d="M1 1v12l3.2-3 2.3 5 2-.9-2.2-4.9H10z" /></svg> : null}
  </span>;
}

/** The cards in the order the Dock shows them (`Config::dock_widgets`): the
 * saved order, then any card it lacks where that card first appears. */
export function dockWidgets(saved: readonly string[] | undefined): DockWidget[] {
  const all: DockWidget[] = ["clock", "weather", "media", "usage", "monitor", "shelf", "quote", "status"];
  const order = (saved ?? []).filter((w, i, list): w is DockWidget => all.includes(w as DockWidget) && list.indexOf(w) === i);
  all.forEach((w, i) => { if (!order.includes(w)) order.splice(Math.min(i, order.length), 0, w); });
  return order;
}

/** The weather card as the Dock draws it: on its blue sky or on the Dock's
 * glass, with the place and the conditions or, compact, the degrees alone. */
function MiniWeather({ style, compact = false, degrees = "18°" }: { style: WeatherStyle; compact?: boolean; degrees?: string }) {
  return <span className="mini-weather" data-style={style} data-compact={compact ? "" : undefined}>
    {compact ? null : <span className="mini-weather-lines"><i /><i /></span>}
    <b>{degrees}</b>
    <i className="mini-weather-sun" />
  </span>;
}

/** One style of the weather card, alone on a strip of the Dock's glass. */
export function WeatherStylePreview({ style, wallpaper }: { style: WeatherStyle; wallpaper: string | null }) {
  return <span className="preview-screen preview-weather-style">
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <span className="clock-dock"><MiniWeather style={style} /></span>
  </span>;
}

/** Width of each mini card, for `DockCardsPreview` to fit them all. */
const MINI_CARD_WIDTH: Record<DockWidget, number> = {
  clock: 66, weather: 136, media: 140, usage: 128, monitor: 146, shelf: 78, quote: 112, status: 92,
};

function MiniClock({ locale }: { locale: string }) {
  const now = new Date();
  const parts = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).formatToParts(now);
  const time = parts.filter((p) => p.type !== "dayPeriod").map((p) => p.value).join("").trim();
  const marker = parts.find((p) => p.type === "dayPeriod")?.value ?? "";
  const day = new Intl.DateTimeFormat(locale, { weekday: "short", day: "numeric", month: "short" }).format(now).replace(/\./g, "");
  const date = day.charAt(0).toLocaleUpperCase(locale) + day.slice(1);
  return <span className="mini-clock">
<span className="mini-time">{time}{marker ? <small>{marker}</small> : null}</span>
<span className="mini-date">{date}</span>
  </span>;
}

const MINI_MEDIA = <span className="mini-media">
      <i className="mini-media-art" />
      <span className="mini-media-info">
        <i className="mini-media-title" />
        <i className="mini-media-artist" />
        <span className="mini-media-bar"><i /></span>
      </span>
      <span className="mini-media-controls">
        <span className="mini-media-next" data-previous="" />
        <span className="mini-media-play" />
        <span className="mini-media-next" />
      </span>
    </span>;

const MINI_USAGE = <span className="mini-usage">
      {([[claudeLogo, 41], [codexLogo, 78]] as const).map(([logo, used]) => (
        <span key={logo} className="mini-usage-row">
          <img src={logo} alt="" />
          <span className="mini-usage-bar"><i data-high={used >= 75 ? "" : undefined} style={{ width: `${used}%` }} /></span>
          <b>{used}%</b>
        </span>
      ))}
    </span>;

const MINI_MONITOR = <span className="mini-monitor">
      <span className="mini-monitor-col">
        <span className="mini-monitor-row">
          <em>CPU</em>
          <span className="mini-monitor-bar"><i className="is-cpu" style={{ width: "26%" }} /></span>
          <b>26%</b>
        </span>
        <span className="mini-monitor-row">
          <em>RAM</em>
          <span className="mini-monitor-bar"><i className="is-ram" style={{ width: "64%" }} /></span>
          <b>64%</b>
        </span>
      </span>
      <i className="mini-monitor-sep" aria-hidden="true" />
      <span className="mini-monitor-net">
        <span className="mini-monitor-speed"><i className="dot is-up" /><b>12 KB/s</b></span>
        <span className="mini-monitor-speed"><i className="dot is-down" /><b>1.2 MB/s</b></span>
      </span>
    </span>;

const MINI_SHELF = <span className="mini-shelf">
  <i className="mini-shelf-file" />
  <span className="mini-shelf-lines"><b>3</b><i /></span>
</span>;

const MINI_STATUS = <span className="mini-status">
      <span className="mini-status-row">
        <span className="mini-status-pill" aria-hidden="true">
          <svg viewBox="0 0 14 14"><path d="M2.2 6.2a7 7 0 0 1 9.6 0M4.2 8.4a4.2 4.2 0 0 1 5.6 0" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" /><circle cx="7" cy="10.8" r="1.1" fill="currentColor" /></svg>
        </span>
        <span className="mini-status-pill" aria-hidden="true">
          <svg viewBox="0 0 14 14"><path d="M2.5 5.4h2.2L7.4 3v8L4.7 8.6H2.5z" fill="currentColor" /><path d="M9.6 5a3 3 0 0 1 0 4" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" /></svg>
        </span>
        <span className="mini-status-pill" aria-hidden="true">
          <svg viewBox="0 0 14 14"><rect x="2" y="3.2" width="10" height="3" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.1" /><circle cx="4.2" cy="4.7" r="1" fill="currentColor" /><rect x="2" y="7.8" width="10" height="3" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.1" /><circle cx="9.8" cy="9.3" r="1" fill="currentColor" /></svg>
        </span>
      </span>
      <span className="mini-status-row">
        <span className="mini-status-pill" aria-hidden="true">
          <svg viewBox="0 0 14 14"><path d="M4 8.6 7 5.4l3 3.2" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" /></svg>
        </span>
        <span className="mini-status-pill mini-status-lang">ES</span>
        <span className="mini-status-pill" aria-hidden="true">
          <svg viewBox="0 0 16 14"><rect x="1.6" y="4" width="11.2" height="6" rx="1.6" fill="none" stroke="currentColor" strokeWidth="1.1" /><rect x="3" y="5.4" width="7.2" height="3.2" rx=".8" fill="#4ade80" /><rect x="13.4" y="5.7" width="1.2" height="2.6" rx=".6" fill="currentColor" /></svg>
        </span>
      </span>
    </span>;

/** One of the Dock's cards, small, as the current settings leave it. */
function MiniCard({ widget, config, sampleQuote }: { widget: DockWidget; config: Config; sampleQuote?: string }) {
  switch (widget) {
    case "clock": return <MiniClock locale={config.language === "auto" ? navigator.language : config.language} />;
    case "weather": return <MiniWeather style={config.weatherStyle ?? "sky"} compact={!!config.weatherCompact}
      degrees={config.weatherTemperatureUnit === "fahrenheit" ? "64°" : "18°"} />;
    case "media": return MINI_MEDIA;
    case "usage": return MINI_USAGE;
    case "monitor": return MINI_MONITOR;
    case "shelf": return MINI_SHELF;
    case "status": return MINI_STATUS;
    case "quote": return <span className="mini-quote" dir="auto"><span>{config.quotes?.[0] ?? sampleQuote}</span></span>;
  }
}

/** The card a switch turns on, beside its name: the same drawing as in
 * `DockCardsPreview`, on a piece of the Dock. */
export function DockCardIcon(card: { widget: DockWidget; config: Config; sampleQuote?: string }) {
  return <span className="dock-card-icon" aria-hidden="true"><MiniCard {...card} /></span>;
}

/** The Dock with every card that is on, in its order, as they will look
 * together: smaller the more there are, so all of them fit. */
export function DockCardsPreview({ config, wallpaper }: { config: Config; wallpaper: string | null }) {
  const on: Record<DockWidget, boolean | undefined> = {
    clock: config.dockClock, weather: config.weather, media: config.dockMusic, usage: config.dockUsage,
    monitor: config.dockSystemMonitor, shelf: config.dockShelf,
    quote: config.dockQuote && !!config.quotes?.length, status: config.dockStatus,
  };
  const compact = !!config.weatherCompact;
  const cards = dockWidgets(config.dockWidgetOrder).filter((w) => on[w]);
  const width = cards.reduce((sum, w) => sum + 6 + (w === "weather" && compact ? 64 : MINI_CARD_WIDTH[w]), 12);
  // Fewer apps beside many cards: the cards are what this shows.
  const apps = cards.length > 3 ? 2 : 5;
  return <span className="preview-screen preview-clock" aria-hidden="true">
    {wallpaper ? <img className="preview-wallpaper" src={wallpaper} alt="" /> : null}
    <span className="clock-dock" style={{ "--fit": Math.min(1, 520 / (width + apps * 39)).toFixed(3) } as CSSProperties}>
      {Array.from({ length: apps }, (_, i) => <i key={i} />)}
      {cards.length ? <span className="clock-cards">{cards.map((w) => <MiniCard key={w} widget={w} config={config} />)}</span> : null}
    </span>
  </span>;
}

/** A fixed dock item with its own icon, as the dock shows it. Start is drawn
 * as the dock draws it (`Gfx::start_brush`): a blue tile, top to bottom
 * lighter to deeper, with the white Windows logo. */
/** Generic one-color art, as the Dock turns it into a white glyph. */
const SEND_GLYPH = <svg viewBox="0 0 48 48" aria-hidden="true">
  <path d="M7 23.5 40 9 31 40l-8.5-11.5z" fill="currentColor" />
  <path d="m22.5 28.5 7.5-9.5" stroke="#000" strokeOpacity=".18" strokeWidth="2.5" strokeLinecap="round" />
</svg>;
const CHAT_GLYPH = <svg viewBox="0 0 48 48" aria-hidden="true">
  <path d="M24 9c-10.5 0-18 6.5-18 14.5 0 4.6 2.5 8.6 6.5 11.2L11 41l7.6-3.6c1.7.4 3.5.6 5.4.6 10.5 0 18-6.5 18-14.5S34.5 9 24 9z" fill="currentColor" />
</svg>;

function tileScaleVars(scalePercent: number): Record<string, string> {
  const clamped = Math.max(75, Math.min(125, scalePercent));
  const t = (clamped - 100) / 25;
  const inset = t <= 0 ? 0.05 + -t * 0.08 : 0.05 - t * 0.03;
  const box = 1 - 2 * inset;
  const artFactor = 1 + 0.1 * t;
  const colorArt = Math.max(0.55, Math.min(0.84, 0.74 * artFactor));
  const glyphArt = Math.max(0.55, Math.min(0.84, 0.62 * artFactor));
  return {
    "--tile-inset": inset.toFixed(4),
    "--tile-box": box.toFixed(4),
    "--tile-art-color": colorArt.toFixed(4),
    "--tile-art-glyph": glyphArt.toFixed(4),
    "--start-scale": (box / 0.84).toFixed(4),
  };
}

/** Original icons, or each on its tile as the Dock draws it: one-color art
 * in white on a tile of its color, any other art on a white tile, and art
 * that is a tile of its own (Finder) cut to the tile. Start and File
 * Explorer are the ones chosen below. */
export function IconStylePreview({ style, tint, tileScale = 100, start = "tile", explorer = "native" }: {
  style: "original" | "light" | "dark" | "tinted"; tint: string; tileScale?: number;
  start?: "tile" | "logo"; explorer?: "native" | "finder";
}) {
  const tiles = style !== "original";
  // `tile`: the tile's top and bottom colors; `white`: drawn as a glyph;
  // `own`: a tile of its own.
  const items: { art: ReactNode; plain: string; tile: [string, string]; white?: boolean; own?: boolean }[] = [
    explorer === "finder"
      ? { art: <img src={finderIcon} alt="" />, plain: "", tile: ["#ffffff", "#e7e7ec"], own: true }
      : { art: <img src={explorerIcon} alt="" />, plain: "", tile: ["#ffffff", "#e7e7ec"] },
    { art: SEND_GLYPH, plain: "#1f7ff2", tile: ["#6cb8ff", "#1e74ee"], white: true },
    { art: CHAT_GLYPH, plain: "#2fbf58", tile: ["#7ee08a", "#26b04c"], white: true },
    { art: <img src={trashIcon} alt="" />, plain: "", tile: ["#ffffff", "#e7e7ec"] },
  ];
  return <span className="preview-density">
    <span className="preview-dock preview-icon-style" data-tiles={tiles ? "" : undefined} data-style={style}
      style={{ "--tint": tint || "var(--accent)", ...(tiles ? tileScaleVars(tileScale) : {}) } as CSSProperties}>
      <DockItemPreview item={start === "logo" ? "start-logo" : "start"} />
      {items.map(({ art, plain, tile, white, own }, index) => <span key={index} className="icon-style-item"
        data-white={white ? "" : undefined} data-own={own ? "" : undefined}
        style={{ "--plain": plain, "--tile-top": tile[0], "--tile-bottom": tile[1] } as CSSProperties}>{art}</span>)}
    </span>
  </span>;
}

/** The Windows logo alone, as the Dock draws it (`Gfx::start_logo_brush`). */
const START_LOGO = <svg className="dock-item" viewBox="-2.62 -2.62 14.5 14.5" aria-hidden="true">
  <defs>
    <radialGradient id="start-logo-grey" cx="4.625" cy="4.625" r="4.625" gradientUnits="userSpaceOnUse">
      <stop stopColor="#cdcdcf" /><stop offset=".430686" stopColor="#c7c7c9" /><stop offset="1" stopColor="#d7d7d7" />
    </radialGradient>
    <linearGradient id="start-logo-lit" x1=".625" y1=".625" x2="4.625" y2="4.625" gradientUnits="userSpaceOnUse">
      <stop offset=".514473" stopColor="#fff" /><stop offset=".870412" stopColor="#ccccce" />
    </linearGradient>
  </defs>
  <rect width="4.42" height="4.42" fill="url(#start-logo-lit)" />
  {[[4.83, 0], [0, 4.83], [4.83, 4.83]].map(([x, y]) => <rect key={`${x}-${y}`} x={x} y={y} width="4.42" height="4.42" fill="url(#start-logo-grey)" />)}
</svg>;

type DockItem = "start" | "start-logo" | "explorer" | "finder" | "downloads" | "trash";

/** The one icon a choice changes, on a piece of the Dock. */
export function DockIconPreview({ item }: { item: DockItem }) {
  return <span className="preview-density">
    <span className="preview-dock preview-icon-style" data-style="original">
      <DockItemPreview item={item} />
    </span>
  </span>;
}

export function DockItemPreview({ item }: { item: DockItem }) {
  if (item === "start-logo") {
    return START_LOGO;
  }
  if (item === "finder") {
    return <img className="dock-item" src={finderIcon} alt="" />;
  }
  if (item === "start") {
    return <svg className="dock-item" viewBox="0 0 48 48" aria-hidden="true">
      <defs><linearGradient id="start-tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#66ccff" /><stop offset="1" stopColor="#0a6bf2" /></linearGradient></defs>
      <rect x="3.84" y="3.84" width="40.32" height="40.32" rx="9.07" fill="url(#start-tile)" />
      {[[14, 14], [25, 14], [14, 25], [25, 25]].map(([x, y]) => <rect key={`${x}-${y}`} x={x} y={y} width="10" height="10" fill="#fff" fillOpacity=".97" />)}
    </svg>;
  }
  const icon = item === "explorer" ? explorerIcon : item === "downloads" ? downloadsIcon : trashIcon;
  return <img className="dock-item" src={icon} alt="" />;
}
