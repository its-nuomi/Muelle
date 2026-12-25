// Generated from the Dock renderer by export_settings_mascot_previews.
import crab from "./assets/mascots/crab-style.png";
import cat from "./assets/mascots/cat-style.png";
import fox from "./assets/mascots/fox-style.png";
import capybara from "./assets/mascots/capybara-style.png";
import mochi from "./assets/mascots/mochi-style.png";
import girl from "./assets/mascots/girl-style.png";
import santa from "./assets/mascots/santa-style.png";

export const STYLE_TIMELINE = {
  duration: 3600,
  lift: 3,
  drop: [[0, 9, [0, 0, 1, 1]], [0.12, 0, [0.5, 0, 1, 0.6]], [0.15, 1, [0.3, 0, 0.5, 1]], [0.18, 0, [0.5, 0, 1, 0.6]], [0.86, 0, [0, 0, 1, 1]], [0.96, 5, [0.3, 0, 0.5, 1]]],
  fade: [[0, 0, [0, 0, 1, 1]], [0.04, 1, [0, 0, 1, 1]], [0.9, 1, [0, 0, 1, 1]], [0.96, 0, [0, 0, 1, 1]]],
  shine: [[0, 0, [0, 0, 1, 1]], [0.1995, 0, [0, 0, 1, 1]], [0.2, 1, [0, 0, 1, 1]], [0.2495, 1, [0, 0, 1, 1]], [0.25, 0, [0, 0, 1, 1]], [0.5795, 0, [0, 0, 1, 1]], [0.58, 1, [0, 0, 1, 1]], [0.6195, 1, [0, 0, 1, 1]], [0.62, 0, [0, 0, 1, 1]]],
  worn: [[0, 0, [0, 0, 1, 1]], [0.1195, 0, [0, 0, 1, 1]], [0.12, 1, [0, 0, 1, 1]], [0.9395, 1, [0, 0, 1, 1]], [0.94, 0, [0, 0, 1, 1]]],
  nod: [[0, 0, [0, 0, 1, 1]], [0.2195, 0, [0, 0, 1, 1]], [0.22, -8, [0, 0, 1, 1]], [0.2995, -8, [0, 0, 1, 1]], [0.3, 0, [0, 0, 1, 1]], [0.3795, 0, [0, 0, 1, 1]], [0.38, 8, [0, 0, 1, 1]], [0.4595, 8, [0, 0, 1, 1]], [0.46, 0, [0, 0, 1, 1]], [0.5395, 0, [0, 0, 1, 1]], [0.54, -8, [0, 0, 1, 1]], [0.6195, -8, [0, 0, 1, 1]], [0.62, 0, [0, 0, 1, 1]], [0.6995, 0, [0, 0, 1, 1]], [0.7, 8, [0, 0, 1, 1]], [0.7795, 8, [0, 0, 1, 1]], [0.78, 0, [0, 0, 1, 1]]],
  sway: [[0, 0, [0, 0, 1, 1]], [0.22, 0, [0, 0, 1, 1]], [0.38, -5, [0.45, 0, 0.55, 1]], [0.54, 5, [0.45, 0, 0.55, 1]], [0.7, -5, [0.45, 0, 0.55, 1]], [0.86, 0, [0.45, 0, 0.55, 1]]],
} as const;

export const STYLE_PREVIEWS = {
  crab: { src: crab, face: 2, sways: false },
  cat: { src: cat, face: 2, sways: false },
  fox: { src: fox, face: 2, sways: false },
  capybara: { src: capybara, face: 1, sways: true },
  mochi: { src: mochi, face: 2, sways: false },
  girl: { src: girl, face: 2, sways: false },
  santa: { src: santa, face: 2, sways: false },
} as const;
