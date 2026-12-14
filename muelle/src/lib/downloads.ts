import { site } from "@/data/site";

const PAGE_SIZE = 100;
const MAX_PAGES = 100;

let cachedBuildCount: Promise<number | null> | null = null;

/**
 * Fetches the total `.exe` installer download count across GitHub Releases once
 * per build. Used to seed static HTML (zero CLS + SEO/GEO visibility) before
 * the client cache refreshes from `/api/downloads`.
 *
 * Returns `null` offline or when rate-limited so builds never fail.
 */
export function getBuildDownloadCount(): Promise<number | null> {
  if (!cachedBuildCount) {
    cachedBuildCount = fetchTotalInstallerDownloads();
  }
  return cachedBuildCount;
}

async function fetchTotalInstallerDownloads(): Promise<number | null> {
  try {
    const api = site.repository.replace("https://github.com/", "https://api.github.com/repos/");
    const headers: Record<string, string> = {
      Accept: "application/vnd.github+json",
      "User-Agent": "Muelle-website",
    };
    if (process.env.GITHUB_TOKEN) {
      headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
    }

    let total = 0;
    for (let page = 1; page <= MAX_PAGES; page += 1) {
      const response = await fetch(`${api}/releases?per_page=${PAGE_SIZE}&page=${page}`, {
        headers,
        signal: AbortSignal.timeout(8_000),
      });
      if (!response.ok) return null;

      const releases: unknown = await response.json();
      if (!Array.isArray(releases)) return null;

      for (const release of releases) {
        if (!release || typeof release !== "object" || !Array.isArray(release.assets)) {
          continue;
        }
        for (const asset of release.assets) {
          if (
            asset &&
            typeof asset === "object" &&
            typeof asset.name === "string" &&
            asset.name.toLowerCase().endsWith(".exe") &&
            typeof asset.download_count === "number" &&
            Number.isSafeInteger(asset.download_count) &&
            asset.download_count >= 0
          ) {
            total += asset.download_count;
          }
        }
      }

      if (releases.length < PAGE_SIZE) return total > 0 ? total : null;
    }
    return total > 0 ? total : null;
  } catch {
    return null;
  }
}

export type DownloadFormat = "compact" | "compact-plus" | "full";

const compactFormatter = new Intl.NumberFormat("en-US", {
  notation: "compact",
  maximumFractionDigits: 1,
});

const fullFormatter = new Intl.NumberFormat("en-US");

export function formatDownloadCount(count: number, format: DownloadFormat = "compact"): string {
  if (format === "full") return fullFormatter.format(count);
  const compact = compactFormatter.format(count);
  return format === "compact-plus" ? `${compact}+` : compact;
}
