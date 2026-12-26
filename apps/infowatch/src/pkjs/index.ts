import WundergroundProvider = require('./weather/wunderground');
import PebbleProvider = require('./weather/pebble');
import WeatherProvider = require('./weather/provider');
import clayConfig = require('./clay/config');
import customClay = require('./clay/inject');
import storageKeys = require('./storage-keys');
import pebbleColors = require('./pebble-colors');
import secondCity = require('./second-city');
import calendar = require('./calendar');
import music = require('./music');

// Plain-JS modules: the vendored Clay build and the fixture module that
// scripts/prepare-fixture.js regenerates for local fixture builds.
const Clay = require('./clay/_source.js');
const activeFixture: Fixture | null = require('./active-fixture.generated.js');

interface FetchStatus {
    time: Date;
    id: string;
    name: string;
    error?: FetchFailure;
}

interface App {
    fetchInProgress: boolean;
    pendingStartupFetch: boolean;
    settings?: ClaySettings;
    provider?: WeatherProvider;
    devConfig?: DevConfig;
}

const clay = new Clay(clayConfig, customClay, { autoHandleEvents: false });
const app: App = {  // Namespace for global app variables
    fetchInProgress: false,
    pendingStartupFetch: false
};
const KEY_FETCH_ATTEMPT = storageKeys.FETCH_ATTEMPT_KEY;
const KEY_LAST_FETCH_SUCCESS = storageKeys.LAST_FETCH_SUCCESS_KEY;
const KEY_LAST_FETCH_ATTEMPT = storageKeys.LAST_FETCH_ATTEMPT_KEY;
const KEY_GEOCODE_CACHE = storageKeys.GEOCODE_CACHE_KEY;
const KEY_GEOCODE_BACKOFF = storageKeys.GEOCODE_BACKOFF_KEY;
const KEY_SECOND_CITY_OFFSET = storageKeys.SECOND_CITY_OFFSET_KEY;
const KEY_PEBBLE_WEATHER = storageKeys.PEBBLE_WEATHER_KEY;
const DEFAULT_COLOR_WHITE = pebbleColors.GColorWhite;
const DEFAULT_COLOR_SUNDAY = pebbleColors.GColorRed;
const DEFAULT_COLOR_SATURDAY = pebbleColors.GColorOrange;

/**
 * Own-property check that works on any object (ES5-safe).
 *
 * @param object Object to inspect.
 * @param key Property name.
 * @returns True when `object` has `key` as an own property.
 */
function hasOwn(object: object, key: string): boolean {
    return Object.prototype.hasOwnProperty.call(object, key);
}

Pebble.addEventListener('appmessage', function(e) {
    const payload = e && e.payload;

    if (!payload || !hasOwn(payload, 'WATCH_HAS_FORECAST_DATA')) {
        return;
    }

    const hasForecastData = Boolean(payload.WATCH_HAS_FORECAST_DATA);

    if (hasForecastData) {
        console.log('Watch reported valid forecast data at startup.');
        app.pendingStartupFetch = false;
        return;
    }

    console.log('Watch reported no forecast data at startup.');
    app.pendingStartupFetch = true;

    if (app.provider) {
        app.pendingStartupFetch = false;
        fetch(app.provider, true);
    }
});

Pebble.addEventListener('showConfiguration', function() {
    // Set the userData here rather than in the Clay() constructor so it's actually up to date
    clay.meta.userData.lastFetchSuccess = localStorage.getItem(KEY_LAST_FETCH_SUCCESS);
    clay.meta.userData.lastFetchAttempt = localStorage.getItem(KEY_LAST_FETCH_ATTEMPT);
    clay.meta.userData.cityLabels = secondCity.CITIES.reduce(function(labels: { [zone: string]: string }, city) {
        labels[city.zone] = city.label;
        return labels;
    }, {});
    Pebble.openURL(clay.generateUrl());
    console.log('Showing clay: ' + JSON.stringify(getClaySettings()));
});

Pebble.addEventListener('webviewclosed', function(e) {
    if (e && !e.response) {
        return;
    }

    clay.getSettings(e.response, false);  // This triggers the update in localStorage
    const settings = getClaySettings();  // This reads from localStorage in sensible format
    app.settings = settings;
    const provider = refreshProvider(settings);
    sendClaySettings(settings);
    music.watchMusic(settings.showMusic);

    // Fetching goes last, after other settings have been handled
    if (settings.fetch === true) {
        console.log('Force fetch!');
        fetch(provider, true);
    }
    console.log('Closing clay: ' + JSON.stringify(getClaySettings()));
});

// Listen for when the watchface is opened
Pebble.addEventListener('ready', function() {
    app.devConfig = getDevConfig();
    maybeHandleDevStorageReset(app.devConfig);
    clayTryDefaults();
    clayTryDevConfig(app.devConfig);
    clayTryFixtureSettings(activeFixture);
    console.log('PebbleKit JS ready!');
    const settings = getClaySettings();
    app.settings = settings;
    const provider = refreshProvider(settings);
    if (activeFixture) {
        const fixture = activeFixture;
        sendClaySettings(settings, function() {
            sendFixtureWeather(fixture);
        }, function() {
            sendFixtureWeather(fixture);
        });
        return;
    }
    if (app.pendingStartupFetch) {
        app.pendingStartupFetch = false;
        fetch(provider, true);
    }
    calendar.watchCalendar();
    music.watchMusic(settings.showMusic);
    startTick();
});

/**
 * Optionally edit PKJS localStorage on boot when enabled in dev-config.js.
 *
 * @param devConfig Developer configuration object.
 */
function maybeHandleDevStorageReset(devConfig: DevConfig): void {
    const shouldClear = Boolean(devConfig && devConfig.clearPkjsStorageOnBoot);

    if (shouldClear) {
        console.log('[dev] clearPkjsStorageOnBoot=true, clearing localStorage');
        localStorage.clear();
    }
}

/**
 * Read the persisted weather fetch attempt counter.
 *
 * @returns Non-negative integer attempt counter.
 */
function getFetchAttemptCounter(): number {
    const parsed = Number(localStorage.getItem(KEY_FETCH_ATTEMPT));

    if (!isFinite(parsed) || parsed < 0) {
        return 0;
    }

    return Math.floor(parsed);
}

/**
 * Increment and persist the weather fetch attempt counter.
 *
 * @returns New attempt number after increment.
 */
function incrementFetchAttemptCounter(): number {
    const nextAttempt = getFetchAttemptCounter() + 1;
    localStorage.setItem(KEY_FETCH_ATTEMPT, String(nextAttempt));
    return nextAttempt;
}

/**
 * Reset the weather fetch attempt counter after success.
 */
function resetFetchAttemptCounter(): void {
    localStorage.setItem(KEY_FETCH_ATTEMPT, '0');
}

/**
 * Check every minute whether the weather needs refreshing, the second city's
 * clocks have changed, or the next event has started. Also retries music that
 * did not reach the watch.
 */
function startTick(): void {
    console.log('Tick from PKJS!');
    if (app.provider) {
        tryFetch(app.provider);
    }
    if (app.settings && isWatchConnected()
        && localStorage.getItem(KEY_SECOND_CITY_OFFSET) !== String(secondCity.currentOffset(app.settings))) {
        sendClaySettings(app.settings);
    }
    calendar.sendNextEvent();
    music.sendMusic();
    setTimeout(startTick, 60 * 1000); // 60 * 1000 milsec = 1 minute
}

/**
 * Send the watch-facing Clay settings as an AppMessage.
 *
 * @param settings Current Clay settings.
 * @param onSuccess Called once the watch acknowledges the message.
 * @param onFailure Called when the message is rejected.
 */
function sendClaySettings(settings: ClaySettings, onSuccess?: () => void, onFailure?: (e: unknown) => void): void {
    const offset = secondCity.currentOffset(settings);
    const payload: AppMessagePayload = {
        CLAY_TIME_LEAD_ZERO: settings.timeLeadingZero,
        CLAY_COLOR_TODAY: hasOwn(settings, 'colorToday') ? settings.colorToday : DEFAULT_COLOR_WHITE,
        CLAY_PREV_WEEK: settings.firstWeek === 'prev',
        CLAY_TIME_FONT: ['roboto', 'leco', 'bitham'].indexOf(settings.timeFont),
        CLAY_SHOW_QT: settings.showQt,
        CLAY_SHOW_BT: settings.btIcons === 'connected' || settings.btIcons === 'both',
        CLAY_SHOW_BT_DISCONNECT: settings.btIcons === 'disconnected' || settings.btIcons === 'both',
        CLAY_VIBE: settings.vibe,
        CLAY_SHOW_AM_PM: Boolean(settings.timeShowAmPm),
        CLAY_COLOR_SUNDAY: hasOwn(settings, 'colorSunday') ? settings.colorSunday : DEFAULT_COLOR_SUNDAY,
        CLAY_COLOR_SATURDAY: hasOwn(settings, 'colorSaturday') ? settings.colorSaturday : DEFAULT_COLOR_SATURDAY,
        CLAY_COLOR_TIME: hasOwn(settings, 'colorTime') ? settings.colorTime : DEFAULT_COLOR_WHITE,
        CLAY_DAY_NIGHT_SHADING: hasOwn(settings, 'dayNightShading') ? settings.dayNightShading : true,
        CLAY_SECOND_CITY_ENABLED: Boolean(settings.secondCityEnabled),
        CLAY_SECOND_CITY_OFFSET: offset,
        CLAY_SECOND_CITY_LABEL: settings.secondCityLabel || ''
    };
    Pebble.sendAppMessage(payload, function() {
        console.log('Message sent successfully: ' + JSON.stringify(payload));
        localStorage.setItem(KEY_SECOND_CITY_OFFSET, String(offset));
        if (typeof onSuccess === 'function') {
            onSuccess();
        }
    }, function(e) {
        console.log('Message failed: ' + JSON.stringify(e));
        if (typeof onFailure === 'function') {
            onFailure(e);
        }
    });
}

/**
 * Rebuild the weather provider from settings, clearing the geocode cache
 * when the location override changes.
 *
 * @param settings Current Clay settings.
 * @returns The new active provider.
 */
function refreshProvider(settings: ClaySettings): WeatherProvider {
    const oldLocation = app.provider ? app.provider.location : null;
    const provider = createProvider(settings);
    // The Pebble app has its own weather locations.
    provider.location = settings.location === '' || settings.provider === 'pebble' ? null : settings.location;
    app.provider = provider;

    // Clear geocode cache when location changes so a fresh lookup always happens
    if (oldLocation !== provider.location) {
        localStorage.removeItem(KEY_GEOCODE_CACHE);
        localStorage.removeItem(KEY_GEOCODE_BACKOFF);
    }
    return provider;
}

/**
 * Construct the provider selected in settings.
 *
 * @param settings Current Clay settings.
 * @returns A fresh provider instance.
 */
function createProvider(settings: ClaySettings): WeatherProvider {
    let provider: WeatherProvider;
    switch (settings.provider) {
        case 'pebble':
            provider = new PebbleProvider();
            break;
        case 'wunderground':
            provider = new WundergroundProvider();
            break;
        default:
            console.log('Unknown provider: "' + settings.provider + '", defaulting to wunderground');
            clay.setSettings('provider', 'wunderground');
            provider = new WundergroundProvider();
    }
    console.log('Set provider: ' + provider.name);
    return provider;
}

/**
 * Fill in defaults for settings Clay has not stored yet. Clay only considers
 * `defaultValue` upon first startup, but we need defaults set even if the
 * user has not made a custom config.
 */
function clayTryDefaults(): void {
    const persistClayString = localStorage.getItem('clay-settings');
    const defaults = getDefaultClaySettings();
    let persistClay: { [key: string]: unknown };
    if (persistClayString === null) {
        console.log('No clay settings found, setting defaults');
        localStorage.setItem(KEY_PEBBLE_WEATHER, 'true');
        localStorage.setItem('clay-settings', JSON.stringify(defaults));
        return;
    }

    try {
        persistClay = JSON.parse(persistClayString);
    }
    catch (ex) {
        console.log('Malformed clay settings found, resetting defaults');
        localStorage.setItem('clay-settings', JSON.stringify(defaults));
        return;
    }

    // Settings saved before the city list existed only have an offset.
    if (!hasOwn(persistClay, 'secondCity') && hasOwn(persistClay, 'secondCityOffset')
        && persistClay.secondCityOffset !== defaults.secondCityOffset) {
        persistClay.secondCity = secondCity.CUSTOM;
    }
    // Weather Underground used to be the default. Move its users to the Pebble
    // app's weather once, except those who chose a location only it can use.
    if (localStorage.getItem(KEY_PEBBLE_WEATHER) === null) {
        localStorage.setItem(KEY_PEBBLE_WEATHER, 'true');
        if (persistClay.provider === 'wunderground' && !persistClay.location) {
            persistClay.provider = 'pebble';
        }
    }
    for (const prop in defaults) {
        if (hasOwn(defaults, prop) && !hasOwn(persistClay, prop)) {
            persistClay[prop] = defaults[prop];
        }
    }
    localStorage.setItem('clay-settings', JSON.stringify(persistClay));
}

/**
 * Get the full Clay settings defaults needed to send a complete config payload.
 *
 * @returns Default Clay-compatible settings.
 */
function getDefaultClaySettings(): ClaySettings {
    return {
        provider: 'pebble',
        fetch: false,
        location: '',
        dayNightShading: true,
        timeLeadingZero: true,
        timeShowAmPm: false,
        timeFont: 'roboto',
        colorTime: DEFAULT_COLOR_WHITE,
        firstWeek: 'prev',
        colorToday: 0,
        colorSunday: DEFAULT_COLOR_SUNDAY,
        colorSaturday: DEFAULT_COLOR_SATURDAY,
        showQt: true,
        vibe: false,
        btIcons: 'both',
        showMusic: false,
        secondCityEnabled: true,
        secondCity: 'Asia/Bangkok',
        secondCityLabel: 'BKK',
        secondCityOffset: '420'
    };
}

/**
 * Load the optional, uncommitted src/pkjs/dev-config.js.
 *
 * @returns Developer configuration, or an empty object when absent.
 */
function getDevConfig(): DevConfig {
    try {
        return require('./dev-config.js');
    }
    catch (ex) {
        console.log('No developer configuration file found');
        return {};
    }
}

/**
 * Use values from dev-config.js to configure Clay settings by iterating over
 * the exported properties.
 *
 * @param devConfig Developer configuration object.
 */
function clayTryDevConfig(devConfig: DevConfig): void {
    const localOnlyDevConfigKeys: { [key: string]: boolean } = {
        clearPkjsStorageOnBoot: true
    };

    const persistClay = getClaySettings();
    for (const prop in devConfig) {
        if (hasOwn(devConfig, prop)) {
            if (hasOwn(localOnlyDevConfigKeys, prop)) {
                console.log('Found local-only dev setting: ' + prop);
                continue;
            }
            persistClay[prop] = devConfig[prop];
            console.log('Found dev setting: ' + prop + '=' + devConfig[prop]);
        }
    }
    localStorage.setItem('clay-settings', JSON.stringify(persistClay));
}

/**
 * Apply Clay-compatible settings from the active fixture.
 *
 * @param fixture Active fixture, or null when fixtures are disabled.
 */
function clayTryFixtureSettings(fixture: Fixture | null): void {
    if (!fixture || !fixture.claySettings || typeof fixture.claySettings !== 'object' || Array.isArray(fixture.claySettings)) {
        return;
    }

    const settings = fixture.claySettings;
    const persistClay = getClaySettings();
    for (const prop in settings) {
        if (hasOwn(settings, prop)) {
            persistClay[prop] = normalizeFixtureSetting(prop, settings[prop]);
        }
    }
    localStorage.setItem('clay-settings', JSON.stringify(persistClay));
}

/**
 * Normalize fixture settings into the same shape Clay stores locally.
 *
 * @param key Clay setting key.
 * @param value Fixture setting value.
 * @returns Normalized setting value.
 */
function normalizeFixtureSetting(key: string, value: unknown): unknown {
    if (isColorSettingKey(key)) {
        return normalizeFixtureColor(value);
    }

    return value;
}

/**
 * Determine whether a Clay setting is a color value.
 *
 * @param key Clay setting key.
 * @returns True for color settings.
 */
function isColorSettingKey(key: string): boolean {
    return key === 'colorTime' ||
        key === 'colorToday' ||
        key === 'colorSunday' ||
        key === 'colorSaturday';
}

/**
 * Normalize fixture colors from SDK color constant names.
 *
 * @param value Fixture color value.
 * @returns Clay-compatible RGB integer, or the value unchanged.
 */
function normalizeFixtureColor(value: unknown): unknown {
    if (typeof value === 'string' && hasOwn(pebbleColors, value)) {
        return pebbleColors[value];
    }

    return value;
}

/**
 * Read the Clay settings stored in localStorage.
 *
 * @returns Parsed Clay settings.
 */
function getClaySettings(): ClaySettings {
    return JSON.parse(localStorage.getItem('clay-settings') as string);
}

/**
 * Determine whether a watch is currently connected.
 *
 * @returns True when a watch is connected.
 */
function isWatchConnected(): boolean {
    try {
        return Boolean(Pebble.getActiveWatchInfo());
    }
    catch (ex) {
        console.log('Unable to read active watch info: ' + (ex as Error).message);
        return false;
    }
}

/**
 * Convert a fixture weather object into the real watch weather AppMessage payload.
 *
 * @param fixture Active fixture loaded from fixtures/<name>.json.
 * @returns Pebble weather payload, or null when invalid.
 */
function getFixtureWeatherPayload(fixture: Fixture): AppMessagePayload | null {
    if (!fixture || typeof fixture !== 'object') {
        return null;
    }

    const weather = fixture.weather;
    if (!weather || typeof weather !== 'object') {
        console.log('[fixture] Missing weather block');
        return null;
    }

    const sunEvents: SunEvent[] = Array.isArray(weather.sunEvents) ? weather.sunEvents.map(function(event) {
        return {
            type: event.type,
            date: new Date(event.epoch * 1000)
        };
    }) : [];

    const provider = new WeatherProvider();
    provider.name = 'Fixture';
    provider.id = 'fixture';
    provider.numEntries = Array.isArray(weather.temps) ? weather.temps.length : 0;
    provider.cityName = weather.city || 'Fixture City';
    provider.currentTemp = weather.currentTemp;
    if (typeof weather.uv === 'number') {
        provider.uvIndex = weather.uv;
    }
    if (typeof weather.airQuality === 'number') {
        provider.airQuality = weather.airQuality;
    }
    provider.startTime = weather.startEpoch;
    provider.tempTrend = Array.isArray(weather.temps) ? weather.temps.slice(0) : [];
    provider.precipTrend = Array.isArray(weather.precipPct) ? weather.precipPct.map(function(probabilityPercent) {
        return probabilityPercent / 100.0;
    }) : [];
    provider.humidityTrend = Array.isArray(weather.humidityPct) ? weather.humidityPct.slice(0) : [];
    provider.sunEvents = sunEvents;

    if (provider.numEntries <= 0 || sunEvents.length < 2 || !provider.hasValidData()) {
        console.log('[fixture] Invalid weather data in fixture ' + (fixture.name || '(unknown)'));
        return null;
    }

    return provider.getPayload();
}

/**
 * Send fixture weather directly to the watch, bypassing live provider fetch logic.
 *
 * @param fixture Active fixture loaded from fixtures/<name>.json.
 */
function sendFixtureWeather(fixture: Fixture): void {
    const payload = getFixtureWeatherPayload(fixture);

    if (!payload) {
        return;
    }

    console.log('[fixture] Sending weather fixture: ' + (fixture.name || '(unknown)'));
    Pebble.sendAppMessage(payload, function() {
        console.log('[fixture] Weather fixture sent successfully');
        Pebble.sendAppMessage(calendar.eventPayload(fixture.event));
    }, function(e) {
        console.log('[fixture] Weather fixture failed: ' + JSON.stringify(e));
    });
}

/**
 * Fetch weather from the provider unless a fetch is blocked or in flight.
 *
 * @param provider Active weather provider.
 * @param force Whether the user forced a refresh.
 */
function fetch(provider: WeatherProvider, force: boolean): void {
    if (!isWatchConnected()) {
        console.log('Skipping weather fetch: no watch connected.');
        return;
    }

    if (app.fetchInProgress) {
        console.log('Skipping weather fetch: another fetch is already in progress.');
        return;
    }

    if (provider.isGeocodeBackoffActive()) {
        console.log('Skipping weather fetch: geocoding is in backoff cooldown.');
        return;
    }

    console.log('Fetching from ' + provider.name);
    app.fetchInProgress = true;
    incrementFetchAttemptCounter();
    const fetchStatus: FetchStatus = {
        time: new Date(),
        id: provider.id,
        name: provider.name
    };
    localStorage.setItem(KEY_LAST_FETCH_ATTEMPT, JSON.stringify(fetchStatus));
    try {
        provider.fetch(
            function() {
                // Success, update recent fetch time
                app.fetchInProgress = false;
                fetchStatus.name = provider.name;  // Can change during the fetch
                localStorage.setItem(KEY_LAST_FETCH_SUCCESS, JSON.stringify(fetchStatus));
                resetFetchAttemptCounter();
                console.log('Successfully fetched weather!');
            },
            function(failure) {
                app.fetchInProgress = false;
                console.log('[!] Provider failed to update weather: ' + JSON.stringify(failure));
                const attemptStatus: FetchStatus = {
                    time: fetchStatus.time,
                    id: fetchStatus.id,
                    name: fetchStatus.name,
                    error: failure
                };
                localStorage.setItem(KEY_LAST_FETCH_ATTEMPT, JSON.stringify(attemptStatus));
            },
            force
        );
    }
    catch (e) {
        app.fetchInProgress = false;
        console.log('Weather fetch threw synchronously: ' + (e as Error).message);
    }
}

/**
 * Fetch only when the last successful fetch is stale.
 *
 * @param provider Active weather provider.
 */
function tryFetch(provider: WeatherProvider): void {
    if (needRefresh()) {
        fetch(provider, false);
    }
}

/**
 * Round a date down to a multiple of `minuteMod` minutes
 * (e.g. with minuteMod=30, 3:52 rolls back to 3:30).
 *
 * @param date Date to round.
 * @param minuteMod Minute granularity.
 * @returns A new, rounded Date.
 */
function roundDownMinutes(date: Date, minuteMod: number): Date {
    const out = new Date(date.getTime());
    out.setMinutes(date.getMinutes() - (date.getMinutes() % minuteMod));
    out.setSeconds(0);
    out.setMilliseconds(0);
    return out;
}

/**
 * Decide whether the weather should be refetched.
 *
 * @returns True when there is no recent successful fetch.
 */
function needRefresh(): boolean {
    // If the weather has never been fetched
    const lastFetchSuccessString = localStorage.getItem(KEY_LAST_FETCH_SUCCESS);
    if (lastFetchSuccessString === null) {
        return true;
    }
    const lastFetchSuccess: { time: string | null } = JSON.parse(lastFetchSuccessString);
    if (lastFetchSuccess.time === null) {
        // Just covering all my bases
        return true;
    }
    // If the most recent fetch is more than 30 minutes old
    return (Date.now() - roundDownMinutes(new Date(lastFetchSuccess.time), 30).getTime() > 1000 * 60 * 30);
}
