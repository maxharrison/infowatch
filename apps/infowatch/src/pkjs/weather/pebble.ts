import WundergroundProvider = require('./wunderground');

type Coordinate = number | string;
type FailureCallback = (failure: FetchFailure) => void;

const HOUR_SECONDS = 60 * 60;

/**
 * Read a source from the Pebble app's plugins once.
 *
 * @param category Source category.
 * @param item Source item.
 * @param callback Receives the first instance, or null when there is none or
 *     it cannot be read (an older Pebble app, or permission not given yet).
 */
function readFirst(category: string, item: string, callback: (properties: PluginProperties | null) => void): void {
    if (typeof Pebble.subscribeToSource !== 'function') {
        callback(null);
        return;
    }

    let done = false;
    function finish(properties: PluginProperties | null): void {
        if (done) {
            return;
        }
        done = true;
        // Later, in case this runs before subscribeToSource has returned.
        setTimeout(function() {
            subscription.unsubscribe();
        }, 0);
        callback(properties);
    }
    const subscription = Pebble.subscribeToSource({
        category: category,
        item: item,
        limit: 1,
        onData: function(update) {
            finish(update.instances.length > 0 ? update.instances[0].properties : null);
        },
        onError: function(error) {
            console.log('[!] Plugin source ' + category + '/' + item + ' failed: ' + error.code);
            finish(null);
        }
    });
}

/**
 * Get a property's number.
 *
 * @param property Plugin property, if the plugin sent it.
 * @returns The value and its unit, or null.
 */
function number(property: PluginProperty | undefined): PluginNumber | null {
    return property && property.numericValue ? property.numericValue : null;
}

/**
 * Convert a plugin temperature to Fahrenheit, which the watch expects.
 *
 * @param value Temperature.
 * @param unit Unit the plugin reported.
 * @returns Temperature in Fahrenheit.
 */
function toFahrenheit(value: number, unit: string | undefined): number {
    return unit === '°F' ? value : value * 9 / 5 + 32;
}

/**
 * Take the hours from `startTime` on out of an hourly series.
 *
 * @param property Series property, if the plugin sent it.
 * @param startTime First hour wanted, in epoch seconds.
 * @param count Number of hours wanted.
 * @returns The values and their unit, or null if any hour is missing.
 */
function hours(
    property: PluginProperty | undefined,
    startTime: number,
    count: number
): { values: number[]; unit?: string } | null {
    const series = property && property.series;
    if (!series || !series.numericValue || series.start === undefined || series.stepSec !== HOUR_SECONDS) {
        return null;
    }
    const first = Math.round((startTime - series.start) / HOUR_SECONDS);
    if (first < 0) {
        return null;
    }
    const values = series.numericValue.values.slice(first, first + count).filter(function(value) {
        return typeof value === 'number';
    }) as number[];
    return values.length === count ? { values: values, unit: series.numericValue.unit } : null;
}

/**
 * Weather from the Pebble app, for the first of the user's weather locations.
 * Falls back to Weather Underground while the app does not offer everything
 * the forecast graph needs: hourly rain is newer than the plugin itself.
 */
class PebbleProvider extends WundergroundProvider {
    constructor() {
        super();
        this.id = 'pebble';
    }

    withCoordinates(callback: (lat: Coordinate, lon: Coordinate) => void, onFailure: FailureCallback): void {
        const useGps = super.withCoordinates.bind(this, callback, onFailure);
        readFirst('preferences', 'weather_location', function(location) {
            const lat = location && number(location.latitude);
            const lon = location && number(location.longitude);
            // Absent for "current location".
            if (lat && lon) {
                callback(lat.value, lon.value);
            }
            else {
                useGps();
            }
        });
    }

    withProviderData(
        lat: Coordinate,
        lon: Coordinate,
        force: boolean,
        onSuccess: () => void,
        onFailure: FailureCallback
    ): void {
        const provider = this;
        const useFallback = super.withProviderData.bind(this, lat, lon, force, onSuccess, onFailure);
        readFirst('weather', 'location', function(weather) {
            const startTime = Math.floor(Date.now() / 1000 / HOUR_SECONDS) * HOUR_SECONDS;
            const current = weather && number(weather.temperature);
            const temps = weather && hours(weather.hourly_temperature, startTime, provider.numEntries);
            const precips = weather && hours(weather.hourly_precipitation, startTime, provider.numEntries);
            if (!weather || !current || !temps || !precips) {
                console.log('Pebble weather is incomplete, using Weather Underground');
                provider.name = 'Weather Underground';
                useFallback();
                return;
            }

            provider.name = 'Pebble';
            provider.startTime = startTime;
            provider.currentTemp = toFahrenheit(current.value, current.unit);
            provider.tempTrend = temps.values.map(function(value) {
                return toFahrenheit(value, temps.unit);
            });
            provider.precipTrend = precips.values.map(function(percent) {
                return percent / 100;
            });
            const uv = number(weather.uv_index);
            provider.uvIndex = uv ? uv.value : undefined;
            onSuccess();
        });
    }
}

export = PebbleProvider;
