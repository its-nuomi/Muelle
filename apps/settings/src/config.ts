import { Channel, invoke } from "@tauri-apps/api/core";

export type Language =
  | "auto"
  | "es"
  | "en"
  | "fr"
  | "de"
  | "zh"
  | "zh-TW"
  | "hi"
  | "ar"
  | "bn"
  | "pt"
  | "ru"
  | "ko"
  | "fa"
  | "tr";
export type IslandStyle = "notch" | "bubble";
export type PlayerStyle = "classic" | "card";
export type IslandPosition = "left" | "center" | "right";
/** One capsule for every AI, or one each. */
export type UsageGrouping = "together" | "capsules";
/** What the menu bar clock shows. */
export type ClockFormat = "full" | "day" | "time";
/** When the bar moves on to the next of the user's phrases. */
export type QuoteChange = "never" | "hourly" | "daily";
/** How a quota's percentage is drawn. */
export type UsageGauge = "classic" | "ring" | "border";
export type GenieSpeed = "normal" | "fast" | "faster";
/** Which apps open their window previews while hovered. */
export type WindowPreviews = "always" | "multiple" | "never";
/** A card at the Dock's end, after the apps. */
export type DockWidget = "weather" | "clock" | "media" | "usage" | "monitor" | "shelf" | "quote" | "status";
export type MascotCharacter =
  | "crab"
  | "cat"
  | "fox"
  | "capybara"
  | "mochi"
  | "girl"
  | "santa";
export type DockPosition = "left" | "bottom" | "right";
export type DockApps = "all" | "display";
export type DockDensity = "compact" | "normal" | "spacious";
export type DockAutoHideSpeed = "smooth" | "normal" | "fast";
/** View of the existing two settings; saved atomically as a mutually exclusive pair. */
export type DockHidingMode = "visible" | "automatic" | "intelligent";
/** What icon tiles are made of. */
export type IconTileStyle = "light" | "dark" | "tinted";
/** Icons as they are, or on tiles (`iconTiles`), on the Dock and Launchpad. */
export type IconStyle = "original" | IconTileStyle;
/** File Explorer on the Dock: Windows' icon or macOS's Finder. */
export type ExplorerIcon = "native" | "finder";
/** Start on the Dock: the logo on a blue tile, or the logo alone. */
export type StartIcon = "tile" | "logo";
/** `auto` follows Windows' light or dark mode. */
export type Appearance =
  | "auto"
  | "light"
  | "dark"
  | "frosted"
  | "clear"
  | "liquidGlass";
export interface WeatherLocation {
  latitudeE2: number;
  longitudeE2: number;
  updatedAt: number;
}
export interface LocatedWeather extends WeatherLocation {
  city?: WeatherCity | null;
}
export type WeatherLocationMode = "auto" | "city";
export type WeatherTemperatureUnit = "celsius" | "fahrenheit";
/** What the weather card is drawn on: its blue sky or the Dock's glass (#201). */
export type WeatherStyle = "sky" | "glass";
export interface WeatherCity { label: string; latitudeE2: number; longitudeE2: number; timezone?: string | null }

export type SearchMonitor = "mouse" | "active" | "primary";
export type SearchEngine = "google" | "bing" | "duckduckgo" | "brave" | "ecosia" | "startpage" | "custom";
export type SearchStyle = "spotlight" | "launchpad" | "both";
export type SearchTheme = "dock" | "windows" | "light" | "dark";
export interface SearchKeyword {
  word: string;
  url: string;
}

/** Mirrors `muelle_config::SearchConfig`. */
export interface SearchConfig {
  enabled: boolean;
  hotkey: string;
  monitor: SearchMonitor;
  keepQuery: boolean;
  style: SearchStyle;
  launchBlur: boolean;
  launchDim: number;
  theme: SearchTheme;
  glass: boolean;
  opacity: number;
  corners: number;
  closeOnBlur: boolean;
  width: number;
  position: number;
  maxRows: number;
  compact: boolean;
  headers: boolean;
  showApps: boolean;
  showSystemSettings: boolean;
  showFolders: boolean;
  showFiles: boolean;
  showContents: boolean;
  showDefinitions: boolean;
  showCalculator: boolean;
  showAddresses: boolean;
  showWebSearch: boolean;
  contentResults: number;
  learn: boolean;
  standardFolders: Record<"desktop" | "documents" | "downloads" | "pictures" | "music" | "videos", boolean>;
  folders: string[];
  excludedFolders: string[];
  hiddenFiles: boolean;
  refreshMinutes: number;
  engine: SearchEngine;
  customSearch: string;
  keywordsEnabled: boolean;
  keywords: SearchKeyword[];
}

/** The ranges `muelle_config` keeps these settings within. */
export const SEARCH_LIMITS = {
  width: { min: 520, max: 960 },
  opacity: { min: 30, max: 95 },
  corners: { min: 0, max: 28 },
  position: { min: 0, max: 40 },
  maxRows: { min: 4, max: 12 },
  contentResults: { min: 1, max: 6 },
} as const;

/** Mirrors `muelle_config::MenuBarIcon`. */
export type MenuBarIcon = "ring" | "windows" | "macos" | "custom";
/** Why a picture was refused: `muelle_shell::menu_icon::Problem` codes. */
export type IconProblem = "format" | "size" | "square" | "dimensions" | "save";

/** Mirrors `muelle_config::Config`. */
export interface Config {
  version: number;
  pinned: string[];
  recent: string[];
  autoHide: boolean;
  smartHide: boolean;
  iconSize: number;
  magnification: boolean;
  magnifiedSize: number;
  dockPosition: DockPosition;
  /** Optional per-display dock edge overrides when `dockAllDisplays` is on. */
  dockPositionByDisplay?: Record<string, DockPosition>;
  dockMonitor: string | null;
  /** Show simultaneous Docks on every connected display at the same time. */
  dockAllDisplays?: boolean;
  dockApps?: DockApps;
  dockEdgeGap: number;
  /** Space between the dock and maximized windows; 0 lets them touch. */
  dockWindowGap?: number;
  dockDensity: DockDensity;
  /** Every app, folder and the Trash on the same rounded tile (#195). */
  iconTiles?: boolean;
  iconTileStyle?: IconTileStyle;
  explorerIcon?: ExplorerIcon;
  startIcon?: StartIcon;
  /** `#rrggbb` for tinted tiles; empty follows Windows' accent. */
  iconTint?: string;
  /** Tiles chosen by hand from an icon's menu: `#rrggbb`, or `none` to keep
   * that icon as it is. Keyed by the Dock item's id. */
  iconTileColors?: Record<string, string>;
  /** Percentage scale for enclosed squircle Dock icons outside Compact spacing (#236). */
  iconTileScale?: number;
  dockAutoHideSpeed: DockAutoHideSpeed;
  showStart: boolean;
  /** A tap of the Windows key opens Start on the display with the pointer. */
  startOnPointerDisplay?: boolean;
  showTrash: boolean;
  showDownloads: boolean;
  pinExplorer: boolean;
  genie: boolean;
  genieSpeed: GenieSpeed;
  showMinimized: boolean;
  showOtherWorkspaces: boolean;
  windowPreviews: WindowPreviews;
  clickShowsWindows: boolean;
  jumpLists: boolean;
  menuBar: boolean;
  menuBarAutoHide: boolean;
  menuBarSmartHide?: boolean;
  aiUsage: boolean;
  menuBarMusic: boolean;
  /** Recent default-output levels beside the track title; enabled by default, without PCM capture. */
  menuBarMusicVisualizer?: boolean;
  /** Always keep the music island visible backed by the PC's local music library. */
  menuBarLocalMusic?: boolean;
  /** Optional custom folder for local music; null uses the Windows Music folder. */
  menuBarMusicFolder?: string | null;
  menuBarIslandStyle: IslandStyle;
  /** Expand the music or AI usage island automatically on pointer hover. */
  menuBarIslandHoverExpand?: boolean;
  /** A bell at the right end of the menu bar that opens the notification center. */
  menuBarNotifications: boolean;
  /** What the clock opens (an app, shortcut or URI); null for the notification center. */
  menuBarClockTarget: string | null;
  accessoryBattery: boolean;
  weather?: boolean;
  /** A shorter weather card: the degrees and the sky only (issue #198). */
  weatherCompact?: boolean;
  weatherStyle?: WeatherStyle;
  /** The time and date in the Dock, beside the weather (issue #159). */
  dockClock?: boolean;
  /** A Now Playing media card in the Dock (issue #314). */
  dockMusic?: boolean;
  dockUsage?: boolean;
  /** Live system monitor card (CPU, RAM, network speed) in the Dock (issue #314). */
  dockSystemMonitor?: boolean;
  /** Compact system status controls card in the Dock (issue #314). */
  dockStatus?: boolean;
  /** A card that keeps copies of the files dropped on it (issue #314). */
  dockShelf?: boolean;
  /** One of the user's own phrases as a card. */
  dockQuote?: boolean;
  /** The cards' order, as dragged in the Dock. */
  dockWidgetOrder?: string[];
  /** The menu bar's tray icons, as dragged there. */
  menuBarTrayOrder?: string[];
  weatherTemperatureUnit?: WeatherTemperatureUnit;
  weatherLocation?: WeatherLocation | null;
  weatherAutoCity?: WeatherCity | null;
  weatherLocationMode?: WeatherLocationMode;
  weatherCity?: WeatherCity | null;
  menuBarSystemMonitor?: boolean;
  /** The menu bar on every display, not only the primary one. */
  menuBarAllDisplays?: boolean;
  /** As on macOS, the bar of a display not in use dims. */
  menuBarDimInactive?: boolean;
  /** An always visible bar takes the maximized window's colour. */
  menuBarWindowTint?: boolean;
  /** Whether the island shows in the menu bar. */
  menuBarIsland?: boolean;
  /** Where the island sits; "auto" keeps each style's own place. */
  menuBarIslandPosition?: IslandPosition | "auto";
  /** The AI usage leaves the island for capsules of its own. */
  menuBarUsageSeparate?: boolean;
  /** Where the separate AI usage sits; "auto" is the right. */
  menuBarUsagePosition?: IslandPosition | "auto";
  menuBarUsageGrouping?: UsageGrouping;
  /** "border" needs a capsule per AI; elsewhere it reads as "classic". */
  menuBarUsageGauge?: UsageGauge;
  /** The weekly AI limit beside the current one in the bar. */
  menuBarUsageWeekly?: boolean;
  /** Percentages beside each AI in the bar; off, only the logos. */
  menuBarUsagePercent?: boolean;
  /** Size of the items on the right of the menu bar (icon font size). */
  menuBarIconSize?: number;
  menuBarIconSpacing?: number;
  menuBarClockFormat?: ClockFormat;
  menuBarClockSize?: number;
  /** One of the user's own phrases beside the bar's status icons. */
  menuBarQuote?: boolean;
  /** The phrases, for the bar and the Dock's card. */
  quotes?: string[];
  quoteChange?: QuoteChange;
  /** The two AI spacings below apply; off, the bar keeps its own. */
  menuBarUsageManualSpacing?: boolean;
  /** Pixels between one AI and the next. */
  menuBarUsageSpacing?: number;
  /** Pixels between the circle (or the logo) and the percentage. */
  menuBarUsageInnerSpacing?: number;
  /** The player's popup; "classic" unless chosen. */
  menuBarPlayerStyle?: PlayerStyle;
  /** The notch grows as one piece with its panel; off by default. */
  menuBarIslandMerged?: boolean;
  menuBarIslandCoverTint?: boolean;
  /** Media and AI usage popups use the island's deep dark surface; on by default. */
  menuBarIslandDarkPopups?: boolean;
  /** Claude Code notices in the bar; off by default, installs its hooks. */
  menuBarIslandAiNotices?: boolean;
  /** Files dropped on the island are kept as copies to drag elsewhere; off by default. */
  menuBarShelf?: boolean;
  showIndicators: boolean;
  showRecents: boolean;
  /** A divider between pinned apps and running apps that are not pinned. */
  separatePinned?: boolean;
  bounceOnOpen: boolean;
  /** The soft highlight that sweeps across the Dock's glass. */
  dockShimmer?: boolean;
  mascot: boolean;
  mascotCharacter?: MascotCharacter;
  mascotAlwaysVisible?: boolean;
  mascotBreakReminder?: boolean;
  checkUpdates: boolean;
  autoUpdate: boolean;
  language: Language;
  appearance: Appearance;
  /** The menu bar's own theme; null (or missing) gives it the dock's. */
  menuBarAppearance: Appearance | null;
  /** The folder shown at the right of the dock, whose contents open as a menu. */
  shortcutsFolder: string | null;
  search: SearchConfig;
  menuBarCircle?: boolean;
  menuBarCircleMenu?: boolean;
  menuBarCircleExtraActions?: boolean;
  menuBarIcon?: MenuBarIcon;
  menuBarIconFile?: string | null;
}

export const ICON_SIZE = { min: 24, max: 96 } as const;
export const ICON_TILE_SCALE = { min: 75, max: 125, default: 100 } as const;
export const DOCK_EDGE_GAP = { min: 0, max: 32 } as const;
export const DOCK_WINDOW_GAP = { min: 0, max: 32 } as const;
export const USAGE_SPACING = { min: 0, max: 48 } as const;
export const USAGE_INNER_SPACING = { min: 0, max: 24 } as const;
export const MAX_MAGNIFIED_SIZE = 160;

export const loadConfig = () => invoke<Config>("get_config");
/** A `.catch` handler for failures the window recovers from on its own:
 * nothing is shown, but the error is written to muelle.log. */
export const logError = (context: string) => (error: unknown) => {
  void invoke<void>("log_frontend_error", { context, message: String(error) }).catch(() => { });
};
export const takeSettingsTarget = () =>
  invoke<"weather" | null>("settings_target");
export const defaultConfig = () => invoke<Config>("default_config");
export const saveConfig = (patch: Partial<Config>, previewMascot = false) =>
  invoke<Config>("set_config", { patch, previewMascot });
export const getAutostart = () => invoke<boolean>("get_autostart");
/** Current Windows values for display only; never merge these into Config. */
export interface WindowsPreferences {
  animations: boolean;
  displays: {
    id: string;
    name: string;
    width: number;
    height: number;
    primary: boolean;
  }[];
}

let windowsPreferencesRequest: Promise<WindowsPreferences> | undefined;
/** Coalesce overlapping focus/StrictMode reads, but reread after returning from Windows Settings. */
export const loadWindowsPreferences = () =>
  windowsPreferencesRequest ??= invoke<WindowsPreferences>(
    "windows_preferences",
  )
    .finally(() => {
      windowsPreferencesRequest = undefined;
    });
export const openAnimationSettings = () =>
  invoke<void>("open_animation_settings");
export const setAutostart = (enabled: boolean) =>
  invoke<void>("set_autostart", { enabled });
/** The folder the user picks, or null if they cancel. */
export const pickFolder = (current: string | null) =>
  invoke<string | null>("pick_folder", { current });
/** An app or shortcut for the clock to open, or null if the user cancels. */
export const pickClockTarget = (
  current: string | null,
  apps: string,
  all: string,
) => invoke<string | null>("pick_clock_target", { current, apps, all });
/** The kept copy of the picture chosen; null if the user cancels. */
export const pickMenuIcon = (current: string | null, images: string) =>
  invoke<string | null>("pick_menu_icon", { current, images });
export const menuIconPreview = (path: string) => invoke<string | null>("menu_icon_preview", { path });
export interface UpdateInfo {
  version: string;
  /** Release page with the notes, if the manifest has one. */
  notes: string | null;
}

/** Resolves to the newer version available, or null when up to date. */
export const checkUpdate = () => invoke<UpdateInfo | null>("check_update");
export const openReleaseNotes = (url: string) =>
  invoke<void>("open_release_notes", { url });
/** Fixed project URL, opened only when the user asks. */
export const openRepository = () => invoke<void>("open_repository");
/** Version, Windows build, displays and settings without location or user name. */
export const diagnostics = () => invoke<string>("diagnostics");
/** Applies a pasted report or config.json; pinned and recent apps stay. */
export const importSettings = (text: string) => invoke<Config>("import_settings", { text });
export const locateWeather = (language: string) =>
  invoke<LocatedWeather>("locate_weather", { language });
export const searchWeatherCities = (query: string, language: string) =>
  invoke<WeatherCity[]>("search_weather_cities", { query, language });
export const cancelWeatherLocation = () =>
  invoke<void>("cancel_weather_location");
export const openWeatherLocationSettings = () =>
  invoke<void>("open_weather_location_settings");
export const openWeatherAttribution = () =>
  invoke<void>("open_weather_attribution");
let wallpaperRequest: Promise<string | null> | undefined;
/** Share overlapping reads, but let a later focus retry a missing/changed image. */
export const loadWallpaperPreview = () => {
  if (!wallpaperRequest) {
    const request = invoke<string | null>("wallpaper_preview").catch(() => null)
      .finally(() => {
        if (wallpaperRequest === request) wallpaperRequest = undefined;
      });
    wallpaperRequest = request;
  }
  return wallpaperRequest;
};
let wallpaperSelectionRequest: Promise<number | null> | undefined;
/** Share overlapping reads from StrictMode or quick section navigation. */
export const loadWallpaperSelection = () => {
  if (wallpaperSelectionRequest) return wallpaperSelectionRequest;
  const request = invoke<number | null>("wallpaper_selection").finally(() => {
    if (wallpaperSelectionRequest === request) {
      wallpaperSelectionRequest = undefined;
    }
  });
  wallpaperSelectionRequest = request;
  return request;
};
export const applyWallpaper = async (id: number) => {
  await invoke<void>("apply_wallpaper", { id });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};

export interface WallpaperSlideshow { enabled: boolean; intervalMinutes: number }
export interface WallpaperProgress { completed: number; total: number }
export const loadWallpaperSlideshow = () => invoke<WallpaperSlideshow>("wallpaper_slideshow");
export const setWallpaperSlideshow = async (enabled: boolean, intervalMinutes: number, onProgress?: (progress: WallpaperProgress) => void) => {
  const progress = new Channel<WallpaperProgress>();
  if (onProgress) progress.onmessage = onProgress;
  const state = await invoke<WallpaperSlideshow>("set_wallpaper_slideshow", { enabled, intervalMinutes, progress });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
  return state;
};
export const installUpdate = () => invoke<void>("install_update");

export interface SearchStatus {
  running: boolean;
  /** The shortcut in effect; null if none could be claimed. */
  hotkey: string | null;
  /** Whether definitions have a dictionary to come from. */
  dictionary: boolean;
}
export const loadSearchStatus = () => invoke<SearchStatus>("search_status");
/** Releases the search shortcut while a new one is typed, then claims it again. */
export const suspendSearchHotkey = (suspend: boolean) => invoke<void>("suspend_search_hotkey", { suspend });
export const rebuildSearchIndex = () => invoke<void>("rebuild_search_index");
export const clearSearchHistory = () => invoke<void>("clear_search_history");
/** The section Settings was started to show, if any. */
export const initialSection = () => invoke<string | null>("initial_section");
