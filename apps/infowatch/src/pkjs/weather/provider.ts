import SunCalc = require('suncalc');
import storageKeys = require('../storage-keys');

const XHR_TIMEOUT_MS = 5000;
const AIR_QUALITY_URL = 'https://air-quality-api.open-meteo.com/v1/air-quality';
const GPS_CACHE_KEY = 'gpsCache';
const GPS_CACHE_MAX_AGE_MS = 24 * 60 * 60 * 1000;
const GEOCODE_CACHE_KEY = storageKeys.GEOCODE_CACHE_KEY;
const RATE_LIMIT_BACKOFF_KEY = storageKeys.GEOCODE_BACKOFF_KEY;

/** Coordinates arrive as numbers (GPS) or strings (manual / geocoded). */
type Coordinate = number | string;
type CoordinatesCallback = (lat: Coordinate, lon: Coordinate) => void;
type FailureCallback = (failure: FetchFailure) => void;

interface GeocodeCache {
    query: string;
    lat: string;
    lon: string;
    time: number;
}

interface GeocodeBackoff {
    until?: number;
    attempts?: number;
}

interface GpsCache {
    lat: number;
    lon: number;
    time: number;
}

type LocationOverride =
    | { type: 'gps'; query: null; latitude: null; longitude: null }
    | { type: 'manual_coordinates'; query: string; latitude: string; longitude: string }
    | { type: 'manual_address'; query: string; latitude: null; longitude: null };

type LocationMode = LocationOverride['type'];

/**
 * Perform an HTTP request and return response text.
 *
 * @param url Request URL.
 * @param type HTTP method.
 * @param onSuccess Callback with response text.
 * @param onFailure Callback with error details.
 */
function request(
    url: string,
    type: string,
    onSuccess: (responseText: string) => void,
    onFailure: (error: RequestFailure) => void
): void {
    const xhr = new XMLHttpRequest();
    xhr.timeout = XHR_TIMEOUT_MS;
    xhr.onload = function() {
        if (xhr.status >= 200 && xhr.status < 300) {
            onSuccess(xhr.responseText);
            return;
        }
        onFailure({
            code: 'status_' + xhr.status,
            detail: 'http_status'
        });
    };
    xhr.onerror = function() {
        onFailure({
            code: 'network_error',
            detail: 'xhr_error'
        });
    };
    xhr.ontimeout = function() {
        onFailure({
            code: 'timeout',
            detail: 'xhr_timeout'
        });
    };
    xhr.open(type, url);
    xhr.send();
}

/**
 * Build a normalized fetch failure payload.
 *
 * @param stage Failure stage identifier.
 * @param code Failure code identifier.
 * @returns Normalized failure object.
 */
function failure(stage: string, code: string): FetchFailure {
    return {
        stage: stage,
        code: code
    };
}

/**
 * Parse stored JSON and clear invalid values.
 *
 * @param key localStorage key.
 * @returns Parsed value or null when missing/invalid.
 */
function readStoredJson<T>(key: string): T | null {
    const raw = localStorage.getItem(key);

    if (raw === null) {
        return null;
    }

    try {
        return JSON.parse(raw);
    }
    catch (ex) {
        localStorage.removeItem(key);
        return null;
    }
}

/**
 * Normalize a location query for cache lookups.
 *
 * @param location Query string.
 * @returns Normalized query string.
 */
function normalizeLocationQuery(location: string): string {
    return location.trim();
}

/**
 * Read the cached geocode result for the active location.
 *
 * @param location Query string.
 * @returns Cached geocode, or null when absent or for another query.
 */
function readGeocodeCache(location: string): GeocodeCache | null {
    const cachedGeocode = readStoredJson<GeocodeCache>(GEOCODE_CACHE_KEY);
    const normalizedLocation = normalizeLocationQuery(location);

    if (cachedGeocode && typeof cachedGeocode.query === 'string') {
        if (normalizeLocationQuery(cachedGeocode.query) === normalizedLocation) {
            return cachedGeocode;
        }
    }

    if (cachedGeocode && typeof cachedGeocode.query !== 'string') {
        localStorage.removeItem(GEOCODE_CACHE_KEY);
    }

    return null;
}

/**
 * Persist a successful geocode lookup.
 *
 * @param location Query string.
 * @param lat Latitude.
 * @param lon Longitude.
 */
function writeGeocodeCache(location: string, lat: string, lon: string): void {
    const entry: GeocodeCache = {
        query: normalizeLocationQuery(location),
        lat: lat,
        lon: lon,
        time: Date.now()
    };
    localStorage.setItem(GEOCODE_CACHE_KEY, JSON.stringify(entry));
}

/**
 * Record a LocationIQ 429 backoff window.
 *
 * @returns Backoff duration in milliseconds.
 */
function writeGeocodeBackoff(): number {
    const currentBackoff = readStoredJson<GeocodeBackoff>(RATE_LIMIT_BACKOFF_KEY);
    const attempts = currentBackoff && currentBackoff.attempts ? currentBackoff.attempts : 0;
    const backoffMs = attempts > 0
        ? Math.min(30000 * Math.pow(2, attempts), 1800000)
        : 60000;

    const entry: GeocodeBackoff = {
        until: Date.now() + backoffMs,
        attempts: attempts + 1
    };
    localStorage.setItem(RATE_LIMIT_BACKOFF_KEY, JSON.stringify(entry));

    return backoffMs;
}

// https://github.com/mattrossman/forecaswatch2/issues/59#issue-1317582743
const r_lat_long = /^([-+]?\d*\.?\d+)\s*,\s*([-+]?\d*\.?\d+)$/;

/**
 * Parse a location override into GPS, manual coordinates, or an address.
 *
 * @param location Location override value.
 * @returns Parsed override state.
 */
function parseLocationOverride(location: unknown): LocationOverride {
    const trimmedLocation = typeof location === 'string' ? normalizeLocationQuery(location) : null;
    if (trimmedLocation === null || trimmedLocation.length === 0) {
        return {
            type: 'gps',
            query: null,
            latitude: null,
            longitude: null
        };
    }

    const match = trimmedLocation.match(r_lat_long);
    if (match !== null) {
        return {
            type: 'manual_coordinates',
            query: trimmedLocation,
            latitude: match[1],
            longitude: match[2]
        };
    }

    return {
        type: 'manual_address',
        query: trimmedLocation,
        latitude: null,
        longitude: null
    };
}

/**
 * Base weather provider. Subclasses override `withProviderData` (and
 * optionally `withSunEvents`) to fill the trend fields before `fetch` sends
 * the payload to the watch.
 */
class WeatherProvider {
    static request = request;

    numEntries = 24;
    name = 'Template';
    id = 'interface';
    /** Address query used for overriding the GPS. */
    location: string | null = null;
    countryCode: string | null = null;
    usedGpsCache = false;
    gpsErrorCode: number | null = null;
    locationMode: LocationMode | null = null;

    // Filled by withProviderData before getPayload() runs.
    tempTrend?: number[];
    precipTrend?: number[];
    humidityTrend?: number[];
    startTime?: number;
    currentTemp?: number;
    uvIndex?: number;
    /** Current air quality index (US AQI in the US, European AQI elsewhere). */
    airQuality?: number;
    cityName?: string;
    sunEvents?: SunEvent[];

    gpsEnable(): void {
        this.location = null;
    }

    gpsOverride(location: string): void {
        this.location = location;
    }

    /**
     * Determine whether the provider is currently rate-limited for geocoding.
     *
     * @returns True when forward geocoding should be skipped.
     */
    isGeocodeBackoffActive(): boolean {
        const locationOverride = parseLocationOverride(this.location);

        if (locationOverride.type !== 'manual_address') {
            return false;
        }

        if (readGeocodeCache(locationOverride.query) !== null) {
            return false;
        }

        const backoffData = readStoredJson<GeocodeBackoff>(RATE_LIMIT_BACKOFF_KEY);
        if (!backoffData) {
            return false;
        }

        if (Date.now() < (backoffData.until || 0)) {
            return true;
        }

        localStorage.removeItem(RATE_LIMIT_BACKOFF_KEY);
        return false;
    }

    /**
     * Find the next two sun events (i.e. 24 hours worth).
     *
     * @param lat Latitude.
     * @param lon Longitude.
     * @param callback Receives the next two sun events.
     * @param onFailure Receives a failure when the calculation throws.
     */
    withSunEvents(
        lat: Coordinate,
        lon: Coordinate,
        callback: (sunEvents: SunEvent[]) => void,
        onFailure: FailureCallback
    ): void {
        const dateNow = new Date();
        const dateTomorrow = new Date(new Date().setDate(dateNow.getDate() + 1));
        let resultsToday: SunCalc.GetTimesResult;
        let resultsTomorrow: SunCalc.GetTimesResult;

        try {
            resultsToday = SunCalc.getTimes(dateNow, Number(lat), Number(lon));
            resultsTomorrow = SunCalc.getTimes(dateTomorrow, Number(lat), Number(lon));
        }
        catch (ex) {
            onFailure(failure('sun_events', 'calc_error'));
            return;
        }

        const processResults = function(results: SunCalc.GetTimesResult): SunEvent[] {
            return [
                { type: 'sunrise', date: results.sunrise },
                { type: 'sunset', date: results.sunset }
            ];
        };

        const sunEvents = processResults(resultsToday).concat(processResults(resultsTomorrow));
        const nextSunEvents = sunEvents.filter(function(sunEvent) {
            return sunEvent.date > dateNow;
        });
        const next24HourSunEvents = nextSunEvents.slice(0, 2);
        console.log('The next ' + sunEvents[0].type + ' is at ' + sunEvents[0].date.toTimeString());
        console.log('The next ' + sunEvents[1].type + ' is at ' + sunEvents[1].date.toTimeString());
        callback(next24HourSunEvents);
    }

    /**
     * Reverse-geocode coordinates into a display name.
     *
     * @param lat Latitude.
     * @param lon Longitude.
     * @param callback Receives the city name and ISO country code.
     * @param onFailure Receives a failure when the lookup fails.
     */
    withCityName(
        lat: Coordinate,
        lon: Coordinate,
        callback: (cityName: string, countryCode: string | null) => void,
        onFailure: FailureCallback
    ): void {
        const url = 'https://geocode.arcgis.com/arcgis/rest/services/World/GeocodeServer/reverseGeocode?f=json&langCode=EN&location='
            + lon + ',' + lat;

        request(
            url,
            'GET',
            function(response) {
                let body: { address?: { District?: string; City?: string; Region?: string; CountryCode?: string } };
                try {
                    body = JSON.parse(response);
                }
                catch (ex) {
                    onFailure(failure('reverse_geocode', 'parse_error'));
                    return;
                }

                const address = body.address || {};
                const name = address.District || address.City || address.Region || 'Unknown';
                const countryCode = address.CountryCode || null;
                console.log('Running callback with city: ' + name + ', countryCode=' + countryCode);
                callback(name, countryCode);
            },
            function(error) {
                console.log('[!] Reverse geocode failed: ' + JSON.stringify(error));
                onFailure(failure('reverse_geocode', error.code));
            }
        );
    }

    /**
     * Look up the current air quality index from Open-Meteo, which needs no
     * API key and works whichever weather provider is selected. The US AQI
     * (0-500) is used in the US, the European AQI (0-100+) elsewhere. Air
     * quality is optional: on any failure the callback gets undefined and
     * the watch hides the reading.
     *
     * @param lat Latitude.
     * @param lon Longitude.
     * @param callback Receives the index, or undefined when unavailable.
     */
    withAirQuality(lat: Coordinate, lon: Coordinate, callback: (airQuality: number | undefined) => void): void {
        const field = this.countryCode === 'USA' || this.countryCode === 'US' ? 'us_aqi' : 'european_aqi';
        const url = AIR_QUALITY_URL + '?latitude=' + lat + '&longitude=' + lon + '&current=' + field;

        request(
            url,
            'GET',
            function(response) {
                let value: unknown;
                try {
                    const body: { current?: { [field: string]: unknown } } = JSON.parse(response);
                    value = body.current ? body.current[field] : undefined;
                }
                catch (ex) {
                    value = undefined;
                }
                if (typeof value === 'number' && isFinite(value)) {
                    console.log('Air quality (' + field + '): ' + value);
                    callback(value);
                    return;
                }
                console.log('[!] Air quality missing from response');
                callback(undefined);
            },
            function(error) {
                console.log('[!] Air quality lookup failed: ' + JSON.stringify(error));
                callback(undefined);
            }
        );
    }

    /**
     * Resolve the manual location override into coordinates.
     *
     * @param callback Receives latitude and longitude.
     * @param onFailure Receives a failure when geocoding fails.
     */
    withGeocodeCoordinates(callback: CoordinatesCallback, onFailure: FailureCallback): void {
        const locationiqKey = 'pk.5a61972cde94491774bcfaa0705d5a0d';
        const locationOverride = parseLocationOverride(this.location);

        console.log('WeatherProvider.withGeocodeCoordinates override: ' + JSON.stringify(this.location));
        if (locationOverride.type === 'manual_coordinates') {
            this.locationMode = 'manual_coordinates';
            console.log('regex matched, override is lat/long');
            callback(locationOverride.latitude, locationOverride.longitude);
            return;
        }

        if (locationOverride.type !== 'manual_address') {
            onFailure(failure('forward_geocode', 'invalid_location'));
            return;
        }

        const query = locationOverride.query;
        const url = 'https://us1.locationiq.com/v1/search.php?key=' + locationiqKey
            + '&q=' + encodeURIComponent(query)
            + '&format=json';

        // Keep cached coordinates usable even while LocationIQ is in backoff.
        const cachedGeocode = readGeocodeCache(query);
        if (cachedGeocode !== null) {
            console.log('Using cached geocode for: ' + query);
            this.locationMode = 'manual_address';
            callback(cachedGeocode.lat, cachedGeocode.lon);
            return;
        }

        // Check rate limit backoff: skip geocoding if we're still in cooldown from a 429
        if (this.isGeocodeBackoffActive()) {
            console.log('[!] Geocoding in backoff cooldown, skipping');
            onFailure(failure('forward_geocode', 'backoff'));
            return;
        }

        this.locationMode = 'manual_address';
        console.log('Looking up coordinates for address override');
        request(
            url,
            'GET',
            function(response) {
                let locations: { lat: string; lon: string }[];
                try {
                    locations = JSON.parse(response);
                }
                catch (ex) {
                    onFailure(failure('forward_geocode', 'parse_error'));
                    return;
                }

                if (!Array.isArray(locations) || locations.length === 0) {
                    console.log('[!] No geocoding results');
                    onFailure(failure('forward_geocode', 'no_results'));
                    return;
                }

                const closest = locations[0];
                console.log('Query ' + query + ' geocoded to ' + closest.lat + ', ' + closest.lon);
                // Cache the successful geocode result
                writeGeocodeCache(query, closest.lat, closest.lon);
                callback(closest.lat, closest.lon);
            },
            function(error) {
                console.log('[!] Forward geocode failed: ' + JSON.stringify(error));

                // Apply exponential backoff on 429 responses
                if (error.code === 'status_429') {
                    const backoffMs = writeGeocodeBackoff();
                    console.log('[!] LocationIQ 429, backing off for ' + (backoffMs / 1000) + 's');
                }
                else {
                    // Clear backoff on non-429 errors (e.g. network issues)
                    localStorage.removeItem(RATE_LIMIT_BACKOFF_KEY);
                }
                onFailure(failure('forward_geocode', error.code));
            }
        );
    }

    /**
     * Read the phone's GPS position, falling back to a fresh cached fix.
     *
     * @param callback Receives latitude and longitude.
     * @param onFailure Receives a failure when no position is available.
     */
    withGpsCoordinates(callback: CoordinatesCallback, onFailure: FailureCallback): void {
        const provider = this;
        const options: PositionOptions = {
            enableHighAccuracy: true,
            maximumAge: 10000,
            timeout: 10000
        };

        provider.usedGpsCache = false;
        provider.gpsErrorCode = null;

        function success(pos: GeolocationPosition): void {
            const lat = pos.coords.latitude;
            const lon = pos.coords.longitude;
            console.log('FOUND LOCATION: lat= ' + lat + ' lon= ' + lon);
            const entry: GpsCache = {
                lat: lat,
                lon: lon,
                time: Date.now()
            };
            localStorage.setItem(GPS_CACHE_KEY, JSON.stringify(entry));
            provider.usedGpsCache = false;
            provider.gpsErrorCode = null;
            callback(lat, lon);
        }

        function error(err: GeolocationPositionError): void {
            console.log('location error (' + err.code + '): ' + err.message);

            const errCode = Number(err && err.code);
            provider.gpsErrorCode = errCode;

            const cached = localStorage.getItem(GPS_CACHE_KEY);
            if (cached !== null) {
                let parsed: GpsCache | null;
                try {
                    parsed = JSON.parse(cached);
                }
                catch (ex) {
                    parsed = null;
                }

                let cacheIsFresh = true;
                if (GPS_CACHE_MAX_AGE_MS > 0) {
                    cacheIsFresh = Boolean(
                        parsed &&
                        typeof parsed.time === 'number' &&
                        Date.now() - parsed.time <= GPS_CACHE_MAX_AGE_MS
                    );
                }

                if (
                    parsed &&
                    typeof parsed.lat === 'number' &&
                    typeof parsed.lon === 'number' &&
                    cacheIsFresh
                ) {
                    console.log('Using cached GPS coordinates: lat= ' + parsed.lat + ' lon= ' + parsed.lon);
                    provider.usedGpsCache = true;
                    provider.gpsErrorCode = errCode;
                    callback(parsed.lat, parsed.lon);
                    return;
                }
            }

            onFailure(failure('coordinates', 'gps_' + err.code));
        }

        navigator.geolocation.getCurrentPosition(success, error, options);
    }

    /**
     * Resolve coordinates from GPS or the manual location override.
     *
     * @param callback Receives latitude and longitude.
     * @param onFailure Receives a failure when no coordinates are available.
     */
    withCoordinates(callback: CoordinatesCallback, onFailure: FailureCallback): void {
        this.usedGpsCache = false;
        this.gpsErrorCode = null;
        this.locationMode = null;

        const locationOverride = parseLocationOverride(this.location);
        if (locationOverride.type === 'gps') {
            this.locationMode = 'gps';
            console.log('Using GPS');
            this.withGpsCoordinates(callback, onFailure);
            return;
        }

        console.log('Using geocoded coordinates');
        this.withGeocodeCoordinates(callback, onFailure);
    }

    /**
     * Fill the trend fields for the given coordinates. Subclasses override this.
     *
     * @param lat Latitude.
     * @param lon Longitude.
     * @param force Whether the user forced a refresh.
     * @param onSuccess Called once `hasValidData()` would be true.
     * @param onFailure Receives a failure when the provider cannot supply data.
     */
    withProviderData(
        lat: Coordinate,
        lon: Coordinate,
        force: boolean,
        onSuccess: () => void,
        onFailure: FailureCallback
    ): void {
        console.log('This is the fallback implementation of withProviderData');
        onSuccess();
    }

    /**
     * Run the full fetch pipeline and send the weather payload to the watch.
     *
     * @param onSuccess Called after the watch acknowledges the payload.
     * @param onFailure Receives the first failure from any stage.
     * @param force Whether the user forced a refresh.
     */
    fetch(onSuccess: () => void, onFailure: FailureCallback, force: boolean): void {
        const provider = this;
        this.countryCode = null;
        this.locationMode = null;

        this.withCoordinates(function(lat, lon) {
            provider.withCityName(lat, lon, function(cityName, countryCode) {
                provider.countryCode = countryCode;
                provider.withSunEvents(lat, lon, function(sunEvents) {
                    provider.withProviderData(lat, lon, force, function() {
                        provider.withAirQuality(lat, lon, function(airQuality) {
                            provider.airQuality = airQuality;
                            // if the provider contains valid weather details,
                            // then we can safely call getPayload()
                            if (provider.hasValidData()) {
                                console.log('Lets get the payload for ' + cityName);
                                // Send to Pebble
                                provider.cityName = cityName;
                                provider.sunEvents = sunEvents;
                                Pebble.sendAppMessage(
                                    provider.getPayload(),
                                    function() {
                                        console.log('Weather info sent to Pebble successfully!');
                                        onSuccess();
                                    },
                                    function() {
                                        console.log('Error sending weather info to Pebble!');
                                        onFailure(failure('app_message', 'nack'));
                                    }
                                );
                            }
                            else {
                                console.log('Fetch cancelled: insufficient data.');
                                onFailure(failure('provider_data', 'invalid_data'));
                            }
                        });
                    }, function(providerFailure) {
                        onFailure(providerFailure || failure('provider_data', 'unknown_error'));
                    });
                }, function(sunFailure) {
                    onFailure(sunFailure || failure('sun_events', 'unknown_error'));
                });
            }, function(cityFailure) {
                onFailure(cityFailure || failure('reverse_geocode', 'unknown_error'));
            });
        }, function(coordinateFailure) {
            onFailure(coordinateFailure || failure('coordinates', 'unknown_error'));
        });
    }

    /**
     * Check that every trend field is set and long enough to send.
     *
     * @returns True when getPayload() can run.
     */
    hasValidData(): boolean {
        if (this.tempTrend !== undefined && this.precipTrend !== undefined && this.humidityTrend !== undefined
            && this.startTime !== undefined && this.currentTemp !== undefined) {
            // trends are filled with enough data
            if (this.tempTrend.length >= this.numEntries && this.precipTrend.length >= this.numEntries
                && this.humidityTrend.length >= this.numEntries) {
                console.log('Data from ' + this.name + ' is good, ready to fetch.');
                return true;
            }
            return false;
        }

        if (this.tempTrend === undefined) {
            console.log('Temperature trend array was not set properly');
        }
        if (this.precipTrend === undefined) {
            console.log('Precipitation trend array was not set properly');
        }
        if (this.humidityTrend === undefined) {
            console.log('Humidity trend array was not set properly');
        }
        if (this.startTime === undefined) {
            console.log('Start time value was not set properly');
        }
        if (this.currentTemp === undefined) {
            console.log('Current temperature value was not set properly');
        }
        console.log('Data does not pass the checks.');
        return false;
    }

    /**
     * Build the weather AppMessage. Call only after hasValidData() is true
     * and cityName/sunEvents are set.
     *
     * @returns AppMessage dictionary for the watch.
     */
    getPayload(): AppMessagePayload {
        const tempTrend = this.tempTrend as number[];
        const precipTrend = this.precipTrend as number[];
        const humidityTrend = this.humidityTrend as number[];
        const sunEvents = this.sunEvents as SunEvent[];

        // Get the rounded (integer) temperatures for those hours
        const temps = tempTrend.slice(0, this.numEntries).map(function(temperature) {
            return Math.round(temperature);
        });
        const precips = precipTrend.slice(0, this.numEntries).map(function(probability) {
            return Math.round(probability * 100);
        });
        // Humidity is already a [0,100] percentage from the providers, unlike precipTrend's [0,1] fraction.
        const humidities = humidityTrend.slice(0, this.numEntries).map(function(percent) {
            return Math.round(percent);
        });
        const tempsIntView = new Int16Array(temps);
        const tempsByteArray: number[] = Array.prototype.slice.call(new Uint8Array(tempsIntView.buffer));
        const sunEventsIntView = new Int32Array(sunEvents.map(function(sunEvent) {
            return sunEvent.date.getTime() / 1000; // Seconds since epoch
        }));
        const sunEventsByteArray: number[] = Array.prototype.slice.call(new Uint8Array(sunEventsIntView.buffer));
        return {
            TEMP_TREND_INT16: tempsByteArray,
            PRECIP_TREND_UINT8: precips, // Holds values within [0,100]
            HUMIDITY_TREND_UINT8: humidities, // Holds values within [0,100]
            FORECAST_START: this.startTime as number,
            NUM_ENTRIES: this.numEntries,
            CURRENT_TEMP: Math.round(this.currentTemp as number),
            CITY: this.cityName as string,
            // UV index, rounded to a whole number. -1 signals "unknown" so the
            // watch can hide it when a provider does not supply UV data.
            UV_INDEX: (typeof this.uvIndex === 'number' && isFinite(this.uvIndex)) ? Math.round(this.uvIndex) : -1,
            // Air quality index, rounded; -1 when unavailable, like UV_INDEX.
            AIR_QUALITY: (typeof this.airQuality === 'number' && isFinite(this.airQuality))
                ? Math.round(this.airQuality) : -1,
            // The first byte determines whether the list of events starts on a sunrise (0) or sunset (1)
            SUN_EVENTS: [sunEvents[0].type === 'sunrise' ? 0 : 1].concat(sunEventsByteArray)
        };
    }
}

export = WeatherProvider;
