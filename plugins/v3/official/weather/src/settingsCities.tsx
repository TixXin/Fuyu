import { Button, ListRow, Spinner, TextInput } from "fuyu-plugin/ui";
import { useCallback, useEffect, useRef, useState } from "react";
import { MAX_CITIES, coordsId, type SavedCity } from "./config.ts";
import { placeDetail } from "./format.ts";
import { LocateIcon, StarIcon, XIcon } from "./icons.tsx";
import { problemText, type textFor } from "./text.ts";
import type { CityLocation, CitySearch, FetchProblem, WeatherPlace } from "./types.ts";

type Copy = ReturnType<typeof textFor>;

function shouldAutoSearch(query: string): boolean {
  const trimmed = query.trim();
  if (!trimmed) return false;
  if (/[\u3400-\u9fff]/.test(trimmed)) return trimmed.length >= 2;
  return trimmed.length >= 3;
}

export function CityManager({
  cities,
  copy,
  searchCities,
  locateCity,
  addCity,
  removeCity,
  setPrimaryCity,
}: {
  cities: readonly SavedCity[];
  copy: Copy;
  searchCities: (query: string) => Promise<CitySearch>;
  locateCity: () => Promise<CityLocation>;
  addCity: (place: WeatherPlace) => void;
  removeCity: (id: string) => void;
  setPrimaryCity: (id: string) => void;
}) {
  const [draft, setDraft] = useState("");
  const [composing, setComposing] = useState(false);
  const [results, setResults] = useState<WeatherPlace[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<FetchProblem | "noAnswer" | null>(null);
  const [locating, setLocating] = useState(false);
  const [locateError, setLocateError] = useState<FetchProblem | "noAnswer" | null>(null);
  const seqRef = useRef(0);
  const aliveRef = useRef(true);
  const debounceRef = useRef<ReturnType<typeof globalThis.setTimeout> | null>(null);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
    };
  }, []);

  const clearDebounce = useCallback(() => {
    if (debounceRef.current !== null) {
      clearTimeout(debounceRef.current);
      debounceRef.current = null;
    }
  }, []);

  const runSearch = useCallback(
    async (raw: string) => {
      const q = raw.trim();
      if (!q) {
        setResults(null);
        setSearchError(null);
        setSearching(false);
        return;
      }
      const seq = ++seqRef.current;
      setSearching(true);
      setSearchError(null);
      try {
        const found = await searchCities(q);
        if (seq !== seqRef.current) return;
        setResults(found.problem ? null : found.results);
        setSearchError(found.problem);
      } catch {
        if (seq !== seqRef.current) return;
        setResults(null);
        setSearchError("noAnswer");
      } finally {
        if (seq === seqRef.current) setSearching(false);
      }
    },
    [searchCities],
  );

  useEffect(() => {
    clearDebounce();
    if (composing) return;
    const trimmed = draft.trim();
    if (!trimmed) {
      seqRef.current += 1;
      setResults(null);
      setSearchError(null);
      setSearching(false);
      return;
    }
    if (!shouldAutoSearch(trimmed)) return;
    // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
    debounceRef.current = setTimeout(() => {
      debounceRef.current = null;
      void runSearch(trimmed);
    }, 380);
    return clearDebounce;
  }, [clearDebounce, composing, draft, runSearch]);

  const searchTrouble = searchError && problemText(searchError === "noAnswer" ? null : searchError, searchError === "noAnswer", copy, copy.searchProblems);
  const locateTrouble = locateError && problemText(locateError === "noAnswer" ? null : locateError, locateError === "noAnswer", copy, copy.locateProblems);
  const savedIds = new Set(cities.map((item) => item.id));
  const atLimit = cities.length >= MAX_CITIES;

  const pickCandidate = (place: WeatherPlace) => {
    clearDebounce();
    addCity(place);
    setDraft("");
    setResults(null);
    setSearchError(null);
    setLocateError(null);
  };

  const runLocate = async () => {
    clearDebounce();
    setLocating(true);
    setLocateError(null);
    setSearchError(null);
    try {
      const { place, problem } = await locateCity();
      if (!aliveRef.current) return;
      if (place) pickCandidate(place);
      else setLocateError(problem ?? "noAnswer");
    } catch {
      if (!aliveRef.current) return;
      setLocateError("noAnswer");
    } finally {
      if (aliveRef.current) setLocating(false);
    }
  };

  return (
    <div className="fuyu-weather-set__cities-wrap">
      <div className="fuyu-weather-set__row">
        <span className="fuyu-weather-set__label">{copy.cityLabel}</span>
        <div className="fuyu-weather-set__search">
          <TextInput
            className="fuyu-weather-set__city"
            ariaLabel={copy.cityLabel}
            value={draft}
            disabled={atLimit}
            placeholder={atLimit ? copy.cityLimit(MAX_CITIES) : copy.cityPlaceholder}
            onChange={(value, state) => {
              setComposing(state.composing);
              setDraft(value);
            }}
            onCompositionEnd={(value) => {
              setComposing(false);
              setDraft(value);
            }}
            onSubmit={(value) => {
              clearDebounce();
              void runSearch(value);
            }}
          />
          <Button
            disabled={atLimit || searching || !draft.trim()}
            onClick={() => {
              clearDebounce();
              void runSearch(draft);
            }}
          >
            {copy.searchAction}
          </Button>
          <Button
            icon={<LocateIcon />}
            title={copy.locateTip}
            disabled={atLimit || locating}
            onClick={() => void runLocate()}
          >
            {copy.locateAction}
          </Button>
        </div>
      </div>

      <p className="fuyu-weather-set__hint">{copy.locateHint}</p>
      {locating && <Spinner size="sm" label={copy.locating} />}
      {locateTrouble && <p className="fuyu-weather-set__hint" title={locateTrouble.detail}>{locateTrouble.text}</p>}
      {searching && <Spinner size="sm" label={copy.searching} />}
      {searchTrouble && <p className="fuyu-weather-set__hint" title={searchTrouble.detail}>{searchTrouble.text}</p>}

      {results && !searching && (
        <div className="fuyu-weather-set__candidates" role="group" aria-label={copy.cityLabel}>
          {results.length === 0 ? (
            <p className="fuyu-weather-set__hint">{copy.noResults}</p>
          ) : (
            results.map((place) => {
              const id = place.id || coordsId(place.latitude, place.longitude);
              const added = savedIds.has(id);
              const detail = placeDetail(place);
              return (
                <ListRow
                  key={id}
                  title={place.name}
                  subtitle={detail || undefined}
                  disabled={added}
                  onClick={() => pickCandidate(place)}
                  trailing={added ? <span className="fuyu-weather-set__tag">{copy.addedTag}</span> : undefined}
                />
              );
            })
          )}
        </div>
      )}

      {cities.length > 0 && (
        <ul className="fuyu-weather-set__saved">
          {cities.map((city, idx) => {
            const primary = idx === 0;
            const detail = placeDetail(city);
            return (
              <li key={city.id} className="fuyu-weather-set__saved-row">
                <ListRow
                  title={city.name}
                  subtitle={detail || (city.latitude === null ? copy.unverifiedCity : undefined)}
                  trailing={
                    <span className="fuyu-weather-set__saved-actions">
                      {primary && cities.length > 1 && <span className="fuyu-weather-set__tag">{copy.primaryTag}</span>}
                      {cities.length > 1 && (
                        <Button
                          variant="ghost"
                          size="sm"
                          className={primary ? "fuyu-weather-set__icon is-on" : "fuyu-weather-set__icon"}
                          icon={<StarIcon filled={primary} />}
                          title={primary ? copy.primaryTag : copy.setPrimary}
                          ariaLabel={copy.setPrimary}
                          pressed={primary}
                          disabled={primary}
                          onClick={() => setPrimaryCity(city.id)}
                        />
                      )}
                      <Button
                        variant="ghost"
                        size="sm"
                        className="fuyu-weather-set__icon"
                        icon={<XIcon />}
                        title={copy.removeCity}
                        ariaLabel={copy.removeCity}
                        onClick={() => removeCity(city.id)}
                      />
                    </span>
                  }
                />
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
