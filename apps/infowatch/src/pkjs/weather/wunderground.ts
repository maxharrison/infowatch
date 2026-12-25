import WeatherProvider = require('./provider');

const request = WeatherProvider.request;

type Coordinate = number | string;
type FailureCallback = (failure: FetchFailure) => void;

interface WundergroundForecastEntry {
    temp: number;
    /** Probability of precipitation, 0-100. */
    pop: number;
    /** Relative humidity, 0-100. */
    rh: number;
    fcst_valid: number;
    uv_index: number;
}

class WundergroundProvider extends WeatherProvider {
    constructor() {
        super();
        this.name = 'Weather Underground';
        this.id = 'wunderground';
    }

    withWundergroundForecast(
        lat: Coordinate,
        lon: Coordinate,
        apiKey: string,
        callback: (forecasts: WundergroundForecastEntry[]) => void,
        onFailure: FailureCallback
    ): void {
        const url = 'https://api.weather.com/v1/geocode/' + lat + '/' + lon + '/forecast/hourly/48hour.json?apiKey=' + apiKey + '&language=en-US';

        console.log('Requesting ' + url);

        request(
            url,
            'GET',
            function(response) {
                let weatherData: { forecasts?: WundergroundForecastEntry[] } | null;
                try {
                    weatherData = JSON.parse(response);
                }
                catch (ex) {
                    onFailure({ stage: 'provider_data', code: 'wu_forecast_parse_error' });
                    return;
                }

                if (!weatherData || !Array.isArray(weatherData.forecasts) || weatherData.forecasts.length === 0) {
                    onFailure({ stage: 'provider_data', code: 'wu_forecast_missing_fields' });
                    return;
                }

                callback(weatherData.forecasts);
            },
            function(error) {
                onFailure({ stage: 'provider_data', code: 'wu_forecast_' + error.code });
            }
        );
    }

    withWundergroundCurrent(
        lat: Coordinate,
        lon: Coordinate,
        apiKey: string,
        callback: (temperature: number) => void,
        onFailure: FailureCallback
    ): void {
        const url = 'https://api.weather.com/v3/wx/observations/current?language=en-US&units=e&format=json'
            + '&apiKey=' + apiKey
            + '&geocode=' + lat + ',' + lon;

        console.log('Requesting ' + url);

        request(
            url,
            'GET',
            function(response) {
                let weatherData: { temperature?: unknown } | null;
                try {
                    weatherData = JSON.parse(response);
                }
                catch (ex) {
                    onFailure({ stage: 'provider_data', code: 'wu_current_parse_error' });
                    return;
                }

                if (!weatherData || typeof weatherData.temperature !== 'number') {
                    onFailure({ stage: 'provider_data', code: 'wu_current_missing_fields' });
                    return;
                }

                callback(weatherData.temperature);
            },
            function(error) {
                onFailure({ stage: 'provider_data', code: 'wu_current_' + error.code });
            }
        );
    }

    clearApiKey(): void {
        localStorage.removeItem('wundergroundApiKey');
        console.log('Cleared API key');
    }

    withApiKey(callback: (apiKey: string) => void, onFailure: FailureCallback): void {
        const savedApiKey = localStorage.getItem('wundergroundApiKey');
        const url = 'https://www.wunderground.com/';

        if (savedApiKey !== null) {
            console.log('Using saved API key for Weather Underground');
            callback(savedApiKey);
            return;
        }

        console.log('Fetching Weather Underground API key');

        request(
            url,
            'GET',
            function(response) {
                const match = response.match(/"API_KEY"\s*:\s*"([a-z0-9]+)"/)
                    || response.match(/observations\/current\?apiKey=([a-z0-9]+)/);
                if (!match || !match[1]) {
                    onFailure({ stage: 'provider_data', code: 'wu_api_key_not_found' });
                    return;
                }

                const apiKey = match[1];
                localStorage.setItem('wundergroundApiKey', apiKey);
                console.log('Fetched Weather Underground API key: ' + apiKey);
                callback(apiKey);
            },
            function(error) {
                onFailure({ stage: 'provider_data', code: 'wu_api_key_' + error.code });
            }
        );
    }

    // ============== IMPORTANT OVERRIDE ================

    withProviderData(
        lat: Coordinate,
        lon: Coordinate,
        force: boolean,
        onSuccess: () => void,
        onFailure: FailureCallback
    ): void {
        // onSuccess expects that this.hasValidData() will be true
        const provider = this;

        if (force) {
            // In case the API key becomes invalid
            console.log('Clearing Weather Underground API key for forced update');
            this.clearApiKey();
        }

        // Drop a rejected key so the next fetch gets a new one
        function handleFailure(failure: FetchFailure): void {
            if (failure.code === 'wu_current_status_401' || failure.code === 'wu_forecast_status_401') {
                provider.clearApiKey();
            }
            onFailure(failure);
        }

        this.withApiKey(function(apiKey) {
            provider.withWundergroundCurrent(lat, lon, apiKey, function(currentTemp) {
                provider.withWundergroundForecast(lat, lon, apiKey, function(forecast) {
                    provider.tempTrend = forecast.map(function(entry) {
                        return entry.temp;
                    });
                    provider.precipTrend = forecast.map(function(entry) {
                        return entry.pop / 100.0;
                    });
                    provider.humidityTrend = forecast.map(function(entry) {
                        return entry.rh;
                    });
                    provider.startTime = forecast[0].fcst_valid;
                    provider.currentTemp = currentTemp;
                    // Weather Underground's hourly forecast exposes a per-hour UV
                    // index; the first entry is the current hour.
                    provider.uvIndex = forecast[0].uv_index;
                    onSuccess();
                }, handleFailure);
            }, handleFailure);
        }, onFailure);
    }
}

export = WundergroundProvider;
