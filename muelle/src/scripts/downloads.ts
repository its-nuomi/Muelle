/**
 * Single shared client-side cache and DOM hydrator for Muelle's installer
 * download count.
 *
 * Strategy:
 * 1. Paint immediately from `localStorage` (1-hour TTL matching `/api/downloads`)
 *    merged with any build-time `data-seed` value (`Math.max` so numbers never
 *    regress to an older snapshot).
 * 2. Navigating between pages within the TTL makes ZERO network requests.
 * 3. When the cache is missing or expired, issue at most ONE deduplicated
 *    background `fetch("/api/downloads")` (served from Vercel Edge cache) and
 *    update every `[data-installer-download-count]` element on the page.
 */

const STORAGE_KEY = "muelle:downloads:v1";
const CACHE_TTL_MS = 60 * 60 * 1000; // 1 hour — mirrors /api/downloads max-age=3600
const DOWNLOAD_COUNT_API = "https://muelle.crafter.run/api/downloads";

interface CachedDownloads {
  count: number;
  fetchedAt: number;
}

const compactFormatter = new Intl.NumberFormat("en-US", {
  notation: "compact",
  maximumFractionDigits: 1,
});

const fullFormatter = new Intl.NumberFormat("en-US");

let inflight: Promise<number | null> | null = null;
let initialized = false;

function isValidCount(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function readCache(): CachedDownloads | null {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (
      !parsed ||
      typeof parsed !== "object" ||
      !("count" in parsed) ||
      !("fetchedAt" in parsed) ||
      !isValidCount(parsed.count) ||
      typeof parsed.fetchedAt !== "number" ||
      !Number.isFinite(parsed.fetchedAt)
    ) {
      return null;
    }
    return { count: parsed.count, fetchedAt: parsed.fetchedAt };
  } catch {
    return null;
  }
}

function writeCache(count: number): void {
  try {
    const payload: CachedDownloads = { count, fetchedAt: Date.now() };
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // Private browsing or disabled storage: ignore silently.
  }
}

function format(count: number, mode: string | undefined): string {
  if (mode === "full") return fullFormatter.format(count);
  const compact = compactFormatter.format(count);
  return mode === "compact-plus" ? `${compact}+` : compact;
}

function renderAll(nodes: NodeListOf<HTMLElement>, count: number): void {
  const fullLabel = `${fullFormatter.format(count)} Windows installer downloads`;
  nodes.forEach((node) => {
    const text = format(count, node.dataset.downloadFormat);
    const suffix = node.dataset.downloadSuffix ?? "";
    node.textContent = `${text}${suffix}`;
    node.title = fullLabel;
    node.setAttribute("aria-label", fullLabel);
    node.hidden = false;
    node.closest<HTMLElement>("[data-download-container]")?.removeAttribute("hidden");
  });
}

function fetchFreshCount(): Promise<number | null> {
  if (!inflight) {
    inflight = (async () => {
      try {
        const response = await fetch(DOWNLOAD_COUNT_API, {
          headers: { Accept: "application/json" },
        });
        if (!response.ok) return null;
        const data: unknown = await response.json();
        if (!data || typeof data !== "object" || !("downloadCount" in data)) return null;
        if (!isValidCount(data.downloadCount)) return null;
        writeCache(data.downloadCount);
        return data.downloadCount;
      } catch {
        return null;
      } finally {
        inflight = null;
      }
    })();
  }
  return inflight;
}

export function initDownloadCounts(): void {
  if (initialized) return;
  initialized = true;

  const nodes = document.querySelectorAll<HTMLElement>("[data-installer-download-count]");
  if (nodes.length === 0) return;

  let seed = 0;
  nodes.forEach((node) => {
    const parsed = Number(node.dataset.seed);
    if (isValidCount(parsed) && parsed > seed) seed = parsed;
  });

  const cached = readCache();
  const bestLocal = Math.max(seed, cached?.count ?? 0);
  if (bestLocal > 0) {
    renderAll(nodes, bestLocal);
  }

  const isFresh = cached !== null && Date.now() - cached.fetchedAt < CACHE_TTL_MS;
  if (isFresh) return;

  void fetchFreshCount().then((live) => {
    if (live !== null) {
      renderAll(nodes, Math.max(live, bestLocal));
    }
  });
}
