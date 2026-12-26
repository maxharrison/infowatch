// Ambient types for the PebbleKit JS runtime (ECMAScript 5.1 + a browser-ish
// subset: XMLHttpRequest, localStorage, navigator.geolocation, console).
// The DOM lib supplies those; this file adds the Pebble global and the app's
// shared data shapes.

/** A value that can be sent in an AppMessage dictionary. */
type AppMessageValue = number | string | boolean | number[];

/** AppMessage dictionary keyed by `pebble.messageKeys` names from package.json. */
interface AppMessagePayload {
    [messageKey: string]: AppMessageValue;
}

interface PebbleAppMessageEvent {
    payload?: { [messageKey: string]: unknown };
}

interface PebbleWebviewClosedEvent {
    response?: string;
}

interface PebbleGlobal {
    addEventListener(type: 'ready' | 'showConfiguration', callback: (e: unknown) => void): void;
    addEventListener(type: 'appmessage', callback: (e: PebbleAppMessageEvent) => void): void;
    addEventListener(type: 'webviewclosed', callback: (e: PebbleWebviewClosedEvent) => void): void;
    sendAppMessage(
        payload: AppMessagePayload,
        onSuccess?: (e: unknown) => void,
        onFailure?: (e: unknown) => void
    ): number;
    openURL(url: string): void;
    getActiveWatchInfo(): unknown;
    /** Missing before Pebble app 2.0.0. */
    subscribeToSource?(options: {
        category: string;
        item: string;
        limit?: number;
        /** Asks for images, in this size. */
        iconPixelSize?: { w: number; h: number };
        onData: (update: { instances: { instanceId: string; properties: PluginProperties }[] }) => void;
        onError: (error: { code: string; message: string }) => void;
    }): { unsubscribe(): void };
}

interface PluginNumber {
    value: number;
    unit?: string;
}

/** The parts of a plugin property this app reads. Any of them can be missing. */
interface PluginProperty {
    numericValue?: PluginNumber;
    shortText?: { text: string };
    longText?: { text: string };
    timestamp?: { value: number };
    boolean?: { value: boolean };
    /** Two pixels per byte, and one palette colour per byte, both in base64. */
    image?: { pixels: string; palette: string; width: number; height: number };
    series?: {
        start?: number;
        stepSec?: number;
        numericValue?: { values: (number | null)[]; unit?: string };
    };
}

interface PluginProperties {
    [property: string]: PluginProperty | undefined;
}

declare const Pebble: PebbleGlobal;

/**
 * CommonJS require, resolved by the Pebble SDK's webpack bundler. Used for
 * modules TypeScript should not emit or resolve: package.json, the vendored
 * Clay build, the generated fixture module and the optional dev-config.js.
 */
declare function require(path: string): any;

/** Normalized failure reported by a weather fetch stage. */
interface FetchFailure {
    stage: string;
    code: string;
}

/** Failure reported by the low-level HTTP request helper. */
interface RequestFailure {
    code: string;
    detail: string;
}

type SunEventType = 'sunrise' | 'sunset';

interface SunEvent {
    type: SunEventType;
    date: Date;
}

/** Settings as Clay stores them in localStorage under 'clay-settings'. */
interface ClaySettings {
    provider: string;
    fetch: boolean;
    location: string;
    dayNightShading: boolean;
    timeLeadingZero: boolean;
    timeShowAmPm: boolean;
    timeFont: string;
    colorTime: number;
    firstWeek: string;
    colorToday: number;
    colorSunday: number;
    colorSaturday: number;
    showQt: boolean;
    vibe: boolean;
    btIcons: string;
    showMusic: boolean;
    secondCityEnabled: boolean;
    /** IANA time zone, or 'custom' to use secondCityOffset. */
    secondCity: string;
    secondCityLabel: string;
    secondCityOffset: string;
    [key: string]: unknown;
}

/** Developer-only overrides from the uncommitted src/pkjs/dev-config.js. */
interface DevConfig {
    clearPkjsStorageOnBoot?: boolean;
    [claySetting: string]: unknown;
}

/** Fixture loaded from fixtures/<name>.json and normalized by scripts/prepare-fixture.js. */
interface Fixture {
    name?: string;
    claySettings?: { [key: string]: unknown };
    event?: { name: string; start: number };
    weather?: {
        city?: string;
        currentTemp: number;
        uv?: number;
        airQuality?: number;
        startEpoch: number;
        temps?: number[];
        precipPct?: number[];
        humidityPct?: number[];
        sunEvents?: { type: SunEventType; epoch: number }[];
    };
}
