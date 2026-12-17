import { useCallback, useEffect, useRef, useState } from "react";
import { type Config, type LocatedWeather, type WeatherCity, type WeatherLocationMode, locateWeather, searchWeatherCities, cancelWeatherLocation, openWeatherLocationSettings } from "./config";
import { Card, Row, SubRow, Toggle, Select, VisualChoices } from "./controls";
import type { WeatherStyle } from "./config";
import type { Texts } from "./i18n";
import { WeatherCardPreview, WeatherStylePreview } from "./visuals";

/** Location consent belongs to this foreground process. Enabled weather obtains
 * its first fix here; the Dock never opens permission prompts in the background. */
export function WeatherSettings({ config, texts: t, onChange, wallpaper }: {
  config: Config; texts: Texts; onChange: (patch: Partial<Config>) => void; wallpaper: string | null;
}) {
  const [status, setStatus] = useState("");
  const mode = config.weatherLocationMode ?? "auto";
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<WeatherCity[]>([]);
  const [searchStatus, setSearchStatus] = useState("");
  const [searching, setSearching] = useState(false);
  const searchGeneration = useRef(0);
  const searchPending = useRef(false);
  const searchEnabled = useRef(!!config.weather && mode === "city");
  searchEnabled.current = !!config.weather && mode === "city";
  const desired = useRef(!!config.weather && mode === "auto");
  const generation = useRef(0);
  const mounted = useRef(true);
  const pending = useRef<Promise<LocatedWeather> | null>(null);
  const waitingForFocus = useRef(false);
  const focusRetry = useRef(false);
  const locale = useRef(config.language);
  locale.current = config.language;
  const attempted = useRef("");
  const change = useRef(onChange);
  change.current = onChange;

  const locate = useCallback(function locate() {
    if (!desired.current || pending.current || !mounted.current) return;
    // A fresh Settings window can mount before Windows has activated it.
    // Wait for its real focus event instead of burning a request or retry timer.
    if (typeof document !== "undefined" && !document.hasFocus()) {
      waitingForFocus.current = true;
      setStatus("focus");
      return;
    }
    waitingForFocus.current = false;
    focusRetry.current = false;
    const expected = generation.current;
    setStatus("locating");
    const language = locale.current === "auto" ? navigator.language.split("-")[0] : locale.current;
    const request = locateWeather(language);
    pending.current = request;
    request.then((location) => {
      if (mounted.current && desired.current && generation.current === expected) {
        const { city, ...fix } = location;
        attempted.current = `${fix.latitudeE2}:${fix.longitudeE2}:${fix.updatedAt}`;
        change.current({ weatherLocation: fix, weatherAutoCity: city ?? null });
        setStatus("");
      }
    }).catch((error: unknown) => {
      if (mounted.current && desired.current && generation.current === expected) {
        waitingForFocus.current = error === "focus";
        setStatus(typeof error === "string" ? error : "unavailable");
        if (error === "denied") change.current({ weatherLocation: null, weatherAutoCity: null });
      }
    }).finally(() => {
      pending.current = null;
      // A quick off/on waits for the cancelled native request, rather than
      // stacking permission prompts or keeping a retry timer alive.
      if (mounted.current && desired.current && (generation.current !== expected || focusRetry.current)) {
        focusRetry.current = false;
        locate();
      }
    });
  }, []);

  useEffect(() => {
    mounted.current = true;
    const onFocus = () => {
      if (!waitingForFocus.current || !desired.current) return;
      waitingForFocus.current = false;
      setStatus("");
      if (pending.current) focusRetry.current = true;
      else locate();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      mounted.current = false;
      window.removeEventListener("focus", onFocus);
      generation.current += 1;
      searchGeneration.current += 1;
      if (pending.current) void cancelWeatherLocation().catch(() => {});
    };
  }, [locate]);

  useEffect(() => {
    const wasEnabled = desired.current;
    desired.current = !!config.weather && mode === "auto";
    if (!desired.current) {
      if (wasEnabled) generation.current += 1;
      if (pending.current) void cancelWeatherLocation().catch(() => {});
      return;
    }
    if (status && status !== "locating") return;
    const fix = config.weatherLocation;
    const key = fix ? `${fix.latitudeE2}:${fix.longitudeE2}:${fix.updatedAt}` : "";
    const named = fix && config.weatherAutoCity?.latitudeE2 === fix.latitudeE2 && config.weatherAutoCity?.longitudeE2 === fix.longitudeE2;
    if (!fix || Date.now() / 1000 - fix.updatedAt > 6 * 3600 || (!named && attempted.current !== key)) {
      attempted.current = key;
      locate();
    }
  }, [config.weather, config.weatherLocation, config.weatherAutoCity, mode, locate, status]);

  const toggle = (enabled: boolean) => {
    generation.current += 1;
    desired.current = enabled && mode === "auto";
    searchGeneration.current += 1;
    setResults([]);
    setSearchStatus("");
    setStatus("");
    onChange(enabled ? { weather: true } : { weather: false, weatherLocation: null, weatherAutoCity: null });
    if (desired.current) locate();
    else if (pending.current) void cancelWeatherLocation().catch(() => {});
  };
  const chooseMode = (next: WeatherLocationMode) => {
    generation.current += 1;
    searchGeneration.current += 1;
    desired.current = !!config.weather && next === "auto";
    setStatus(""); setResults([]); setSearchStatus("");
    onChange({ weatherLocationMode: next });
    if (pending.current) void cancelWeatherLocation().catch(() => {});
    if (desired.current && (!config.weatherLocation || Date.now() / 1000 - config.weatherLocation.updatedAt > 6 * 3600)) locate();
  };
  const search = () => {
    const name = query.trim();
    if (searchPending.current || !config.weather || mode !== "city" || name.length < 2) return;
    const expected = ++searchGeneration.current;
    searchPending.current = true;
    setSearching(true); setResults([]); setSearchStatus("");
    const language = config.language === "auto" ? navigator.language.split("-")[0] : config.language;
    void searchWeatherCities(name, language).then((cities) => {
      if (!mounted.current || !searchEnabled.current || searchGeneration.current !== expected) return;
      setResults(cities);
      setSearchStatus(cities.length ? "" : "empty");
    }).catch(() => {
      if (mounted.current && searchEnabled.current && searchGeneration.current === expected) setSearchStatus("error");
    }).finally(() => {
      searchPending.current = false;
      if (mounted.current) setSearching(false);
    });
  };
  const message = status === "locating" ? t.weatherLocating
    : status === "denied" ? t.weatherDenied
    : status === "focus" ? t.weatherNeedsFocus
    : status ? t.weatherUnavailable
    : !config.weatherLocation ? t.weatherNeedsLocation : "";
  const autoCity = config.weatherAutoCity && config.weatherAutoCity.latitudeE2 === config.weatherLocation?.latitudeE2
    && config.weatherAutoCity.longitudeE2 === config.weatherLocation?.longitudeE2 ? config.weatherAutoCity.label : "";

  const style = config.weatherStyle ?? "sky";
  return <Card title={t.weatherTitle}>
    <WeatherCardPreview on={!!config.weather} style={style} compact={!!config.weatherCompact}
      degrees={config.weatherTemperatureUnit === "fahrenheit" ? "64°" : "18°"} wallpaper={wallpaper} />
    <Row label={t.weatherShow} hint={t.weatherHint}>
      <Toggle label={t.weatherShow} checked={!!config.weather} onChange={toggle} />
    </Row>
    <SubRow label={t.weatherLocation} open={!!config.weather}>
      <Select label={t.weatherLocation} value={mode} onChange={chooseMode} options={[
        { value: "auto", label: t.weatherAutomatic }, { value: "city", label: t.weatherChooseCity },
      ]} />
    </SubRow>
    <SubRow label={t.weatherTemperatureUnit} open={!!config.weather}>
      <Select label={t.weatherTemperatureUnit} value={config.weatherTemperatureUnit ?? "celsius"}
        onChange={(weatherTemperatureUnit) => onChange({ weatherTemperatureUnit })} options={[
          { value: "celsius", label: t.weatherCelsius }, { value: "fahrenheit", label: t.weatherFahrenheit },
        ]} />
    </SubRow>
    <SubRow label={t.weatherStyle} open={!!config.weather} stacked>
      <VisualChoices<WeatherStyle>
        label={t.weatherStyle}
        hideLabel
        value={style}
        options={[
          { value: "sky", label: t.weatherStyleSky, preview: <WeatherStylePreview style="sky" wallpaper={wallpaper} /> },
          { value: "glass", label: t.weatherStyleGlass, preview: <WeatherStylePreview style="glass" wallpaper={wallpaper} /> },
        ]}
        onChange={(weatherStyle) => onChange({ weatherStyle })}
      />
    </SubRow>
    <SubRow label={t.weatherCompact} hint={t.weatherCompactHint} open={!!config.weather}>
      <Toggle label={t.weatherCompact} checked={!!config.weatherCompact}
        onChange={(weatherCompact) => onChange({ weatherCompact })} />
    </SubRow>
    <SubRow label={autoCity || t.weatherAutomatic} hint={message || undefined} open={!!config.weather && mode === "auto"} stacked>
      <div className="weather-settings-actions" aria-live="polite">
        <span className="sr-only" role="status">{message}</span>
        <button type="button" className="push" disabled={status === "locating"}
          onClick={() => { generation.current += 1; locate(); }}>{t.weatherUpdateLocation}</button>
        {status && status !== "locating" ? <button type="button" className="push"
          onClick={() => void openWeatherLocationSettings().catch(() => setStatus("unavailable"))}>{t.weatherLocationPrivacy}</button> : null}
      </div>
    </SubRow>
    <SubRow label={t.weatherCity} hint={config.weatherCity?.label ?? t.weatherCityHint}
      open={!!config.weather && mode === "city"} stacked>
      <form className="weather-city-search" onSubmit={(event) => { event.preventDefault(); search(); }}>
        <input type="search" aria-label={t.weatherCity} placeholder={t.weatherCityPlaceholder}
          maxLength={100} value={query} onChange={(event) => {
            searchGeneration.current += 1;
            setQuery(event.target.value); setResults([]); setSearchStatus("");
          }} />
        <button type="submit" className="push" disabled={searching || query.trim().length < 2}>
          {searching ? t.weatherSearching : t.weatherSearch}
        </button>
      </form>
      <div role="status" className="row-hint">
        {searchStatus === "empty" ? t.weatherNoCities : searchStatus === "error" ? t.weatherSearchError : ""}
      </div>
      {results.length ? <ul className="weather-city-results" aria-label={t.weatherCityResults}>
        {results.map((city) => <li key={`${city.label}:${city.latitudeE2}:${city.longitudeE2}`}>
          <button type="button" aria-pressed={config.weatherCity?.label === city.label
            && config.weatherCity?.latitudeE2 === city.latitudeE2 && config.weatherCity?.longitudeE2 === city.longitudeE2}
            onClick={() => { onChange({ weatherCity: city }); setResults([]); setQuery(""); }}>{city.label}</button>
        </li>)}
      </ul> : null}
    </SubRow>

  </Card>;
}
