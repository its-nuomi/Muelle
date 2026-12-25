import type { ImageMetadata } from "astro";
import type { MASCOT_PREVIEWS } from "../../../apps/settings/src/mascots";

/** The app's own artwork, a pixel of it a cell. */
const art = import.meta.glob<{ default: ImageMetadata }>("../../../assets/postcards/*.png", { eager: true });
const picture = (name: string) => {
  const file = art[`../../../assets/postcards/${name}.png`];
  if (!file) throw new Error(`Missing postcard artwork: ${name}`);
  return file.default.src;
};

const PARTS = ["card-front", "card-back", "envelope-front", "envelope-back", "flap-open", "flap-closed", "seal"] as const;
export const postcardArt = Object.fromEntries(PARTS.map((name) => [name, picture(name)])) as Record<
  (typeof PARTS)[number],
  string
>;

/** Every place in the album: all the artwork but the paper itself. */
export const placeCount = Object.keys(art).length - PARTS.length;

export interface Postcard {
  scene: string;
  title: string;
  message: string;
  note: string;
  mascot: keyof typeof MASCOT_PREVIEWS;
}

/** Texts as in `apps/dock/src/postcards/strings/en.rs`. */
const cards: Postcard[] = [
  {
    scene: "machu-picchu",
    title: "Machu Picchu",
    message: "I climbed 1,600 steps. The llama refused a photo.",
    note: "P.S. No rush. Everything arrives.",
    mascot: "capybara",
  },
  {
    scene: "venice",
    title: "Venice",
    message: "I asked for the main street. They pointed at the water.",
    note: "P.S. I walked sideways the whole way.",
    mascot: "crab",
  },
  {
    scene: "moon",
    title: "The Moon",
    message: "Everything weighs less here. Even Mondays.",
    note: "P.S. I bounced all the way home.",
    mascot: "mochi",
  },
  {
    scene: "cat-planet",
    title: "Planet Cat",
    message: "I asked to see their leader. Asleep. They all are.",
    note: "P.S. I didn't miss you. Well, a little.",
    mascot: "cat",
  },
  {
    scene: "christmas",
    title: "Merry Christmas",
    message: "I saved you the best spot by the tree.",
    note: "P.S. You're still on the nice list.",
    mascot: "santa",
  },
  {
    scene: "kyoto",
    title: "Kyoto",
    message: "I counted a thousand red gates. None asked for a password.",
    note: "P.S. I took a hundred photos. I look good in two.",
    mascot: "girl",
  },
  {
    scene: "inside-pc",
    title: "Inside your PC",
    message: "It's nice and warm in here. I said hi to the fan for you.",
    note: "P.S. I found a shortcut. It was longer.",
    mascot: "fox",
  },
  {
    scene: "monday",
    title: "Monday",
    message: "One star. Would not recommend.",
    note: "P.S. I knocked something off a table. By accident.",
    mascot: "cat",
  },
  {
    scene: "northern-lights",
    title: "Northern lights",
    message: "The sky had a better wallpaper than we do.",
    note: "P.S. Next time you're coming with me.",
    mascot: "girl",
  },
  {
    scene: "under-the-sea",
    title: "The bottom of the sea",
    message: "The fish are asking about you. They have no Wi-Fi.",
    note: "P.S. Nobody beats me at rock paper scissors. I play scissors.",
    mascot: "crab",
  },
  {
    scene: "candy-land",
    title: "Candy land",
    message: "I only tasted one house. All right, two.",
    note: "P.S. They mistook me for a dessert.",
    mascot: "mochi",
  },
  {
    scene: "the-cloud",
    title: "The cloud",
    message: "I found your files. Also 4,000 blurry photos.",
    note: "P.S. I hid a souvenir for you.",
    mascot: "fox",
  },
];

export const postcards = cards.map((card) => ({ ...card, picture: picture(card.scene) }));

export const postcardsIntro = {
  eyebrow: "Postcards",
  title: "You’ve got mail.",
  lead: `Once a day, your mascot comes back from a trip. ${placeCount} places to collect.`,
} as const;
