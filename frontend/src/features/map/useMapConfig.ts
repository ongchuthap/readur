import { useEffect, useState } from 'react';
import { mapService } from '../../services/api';
import type { MapConfig } from '../../types/generated';

/** What to do without: pins on an empty map. */
const BARE: MapConfig = { background: false, attribution: '', max_zoom: 19, geocoder: false };
let known: MapConfig | null = null;

/** For tests. */
export function forgetMapConfig() {
  known = null;
}

/** What the map can do on this server; asked once. Null until known. */
export function useMapConfig(): MapConfig | null {
  const [config, setConfig] = useState(known);
  useEffect(() => {
    if (known) return undefined;
    let live = true;
    mapService
      .config()
      .then(({ data }) => {
        known = data;
        if (live) setConfig(data);
      })
      .catch(() => live && setConfig(BARE));
    return () => {
      live = false;
    };
  }, []);
  return config;
}
