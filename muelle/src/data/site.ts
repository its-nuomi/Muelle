export const site = {
  name: "Muelle",
  tagline: "The macOS Dock, made for Windows.",
  description:
    "Free, open-source macOS dock and Mac-style taskbar for Windows 11 and 10. Genie effect, menu bar, Spotlight and Launchpad, at 3.1 MB RAM and 0% CPU idle.",
  url: "https://muelle.crafter.run",
  ogImage: "/og-image.png",
  ogImageWidth: 1200,
  ogImageHeight: 630,
  twitterHandle: "@CrisOliveraDev",
  locale: "en_US",
  repository: "https://github.com/crafter-station/Muelle",
  releases: "https://github.com/crafter-station/Muelle/releases",
  download: "https://github.com/crafter-station/Muelle/releases/latest/download/Muelle-Setup.exe",
  issues: "https://github.com/crafter-station/Muelle/issues",
  // App/previews version; public download links resolve GitHub's published release.
  version: import.meta.env.PUBLIC_APP_VERSION,
  license: "MIT",
  keywords: [
    "macOS dock for Windows",
    "Mac dock for Windows 11",
    "Mac taskbar for Windows",
    "Mac style taskbar for Windows 11",
    "make Windows 11 look like macOS",
    "Launchpad and Spotlight for Windows",
    "Windows 11 dock",
    "Windows 10 dock",
    "free macOS dock Windows",
    "open source Windows dock",
    "MyDockFinder free alternative",
    "Winstep Nexus alternative",
    "RocketDock alternative Windows 11",
    "Genie minimize effect Windows",
    "macOS menu bar for Windows",
    "Rust Windows desktop enhancement",
  ],
} as const;

export const author = {
  name: "Cristian Olivera Chávez",
  shortName: "Cristian Olivera",
  role: "Software Engineer",
  location: "Lima, Peru",
  id: "https://crafter.run/en/team/cristianolivera1#person",
  profile: "https://crafter.run/en/team/cristianolivera1",
  github: "https://github.com/CristianOlivera1",
  x: "https://x.com/CrisOliveraDev",
  linkedin: "https://www.linkedin.com/in/cristian-olivera-chavez",
  website: "https://cristianolivera1.github.io",
} as const;

export const organization = {
  name: "Crafter Station",
  id: "https://crafter.run/#organization",
  url: "https://crafter.run",
  github: "https://github.com/crafter-station",
  products: "https://crafter.run/en/products",
  description: "The open source community of builders in Peru and LATAM.",
} as const;
