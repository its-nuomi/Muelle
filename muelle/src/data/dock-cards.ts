/** The cards the Dock can carry, as `DockWidget` in the app names them. */
export type DockCardKind =
  | "clock"
  | "weather"
  | "media"
  | "usage"
  | "monitor"
  | "status"
  | "shelf"
  | "quote";

export interface DockCardInfo {
  kind: DockCardKind;
  label: string;
  /** Its width in icons, so the scene knows how many fit. */
  span: number;
  /** In the Dock when the page opens; the others float over it. */
  docked?: boolean;
}

export const dockCardsIntro = {
  eyebrow: "Dock cards",
  title: "A Dock that’s alive.",
  lead: "Eight live cards for the space beside your apps. Go on, add one.",
} as const;

export const dockCards: DockCardInfo[] = [
  { kind: "clock", label: "Clock", span: 2.2, docked: true },
  { kind: "weather", label: "Weather", span: 4.1, docked: true },
  { kind: "media", label: "Media", span: 4.7, docked: true },
  { kind: "usage", label: "AI usage", span: 3.9 },
  { kind: "monitor", label: "System monitor", span: 4.4 },
  { kind: "status", label: "System status", span: 2.9 },
  { kind: "shelf", label: "File shelf", span: 2.4 },
  { kind: "quote", label: "Your phrases", span: 3.5 },
];

/** Invented songs: the cover is a gradient, so no real artwork is shown. */
export const dockTracks = [
  { title: "Slow Harbor", artist: "The Night Ferry", cover: "linear-gradient(135deg, #f472b6, #7c3aed)" },
  { title: "Glass Tide", artist: "Mareas", cover: "linear-gradient(135deg, #fbbf24, #ef4444)" },
  { title: "Low Orbit", artist: "Quiet Engines", cover: "linear-gradient(135deg, #38bdf8, #1e3a8a)" },
] as const;

export const dockPhrases = ["Small steps, every day.", "Ship it, then polish.", "Breathe. Then reply."] as const;
