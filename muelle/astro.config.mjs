// @ts-check
import { defineConfig, fontProviders } from "astro/config";
import sitemap, { ChangeFreqEnum } from "@astrojs/sitemap";
import tailwindcss from "@tailwindcss/vite";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

// Resolve once at build time; client previews never read repository files.
const manifest = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
const appVersion = manifest
  .match(/^\[workspace\.package\]\s*\r?\n([\s\S]*?)(?=^\[|$(?![\s\S]))/m)?.[1]
  .match(/^version\s*=\s*"(\d+\.\d+\.\d+)"/m)?.[1];
if (!appVersion) throw new Error("Missing stable workspace.package.version in Cargo.toml");

// A page's lastmod is when its source last changed in git, not when the site was built:
// search engines ignore a lastmod that moves on every build. Home and download also
// change with each release (version, size), so they follow Cargo.toml as well.
/** @type {Record<string, string[]>} */
const pageSources = {
  "/": ["src/pages/index.astro", "src/components/sections", "src/components/showcase", "src/data", "../Cargo.toml"],
  "/download": ["src/pages/download.astro", "src/components/showcase/Download.astro", "../Cargo.toml"],
  "/changelog": ["src/pages/changelog.astro", "../CHANGELOG.md"],
  "/privacy": ["src/pages/privacy.astro", "src/data/policies.ts"],
  "/code-signing-policy": ["src/pages/code-signing-policy.astro", "src/data/policies.ts"],
};
/** @param {string} path */
function lastModified(path) {
  const sources = pageSources[path] ?? [`src/pages${path}.astro`];
  try {
    const date = execFileSync("git", ["log", "-1", "--format=%cI", "--", ...sources], { encoding: "utf8" }).trim();
    return date || undefined;
  } catch {
    // No git (an archive build): leave lastmod out rather than guess.
    return undefined;
  }
}

export default defineConfig({
  // Feeds the canonical URLs and the sitemap. Keep in sync with `site.url` and Vercel (`trailingSlash: false`).
  site: "https://muelle.crafter.run",
  trailingSlash: "never",
  // The 404 page must stay out: a sitemap lists canonical, indexable URLs only.
  integrations: [
    sitemap({
      filter: (page) => !page.endsWith("/404"),
      serialize(item) {
        const path = new URL(item.url).pathname.replace(/\/$/, "") || "/";
        item.lastmod = lastModified(path);
        if (path === "/") {
          item.changefreq = ChangeFreqEnum.WEEKLY;
          item.priority = 1.0;
        } else if (["/compare", "/features", "/download", "/make-windows-11-look-like-mac"].includes(path)) {
          item.changefreq = ChangeFreqEnum.WEEKLY;
          item.priority = 0.9;
        } else if (path === "/changelog") {
          item.changefreq = ChangeFreqEnum.DAILY;
          item.priority = 0.8;
        } else if (path === "/about") {
          item.changefreq = ChangeFreqEnum.MONTHLY;
          item.priority = 0.7;
        } else {
          item.changefreq = ChangeFreqEnum.MONTHLY;
          item.priority = 0.5;
        }
        return item;
      },
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
    define: { "import.meta.env.PUBLIC_APP_VERSION": JSON.stringify(appVersion) },
    server: { fs: { allow: [".", "../apps/settings", "../assets/postcards"] } },
  },
  fonts: [
    {
      provider: fontProviders.google(),
      name: "Plus Jakarta Sans",
      cssVariable: "--font-jakarta",
      weights: [400, 500, 600, 700, 800],
      styles: ["normal"],
      subsets: ["latin"],
      display: "swap",
      fallbacks: ["system-ui", "sans-serif"],
    },
    {
      provider: fontProviders.google(),
      name: "JetBrains Mono",
      cssVariable: "--font-jetbrains",
      weights: [400, 500],
      styles: ["normal"],
      subsets: ["latin"],
      display: "swap",
      fallbacks: ["ui-monospace", "monospace"],
    },
  ],
});
