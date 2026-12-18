import WeatherProvider = require('./provider');

const request = WeatherProvider.request;

type Coordinate = number | string;
type FailureCallback = (failure: FetchFailure) => void;

interface OwmHourly {
    dt: number;
    temp: number;
    /** Probability of precipitation, 0-1. */
    pop: number;
    /** Relative humidity, 0-100. */
    humidity: number;
}

interface OwmResponse {
    timezone: string;
    current: { temp: number; uvi: number };
    hourly: OwmHourly[];
    daily: { sunrise: number; sunset: number }[];
}

class OpenWeatherMapProvider extends WeatherProvider {
    apiKey: string;
    weatherDataCache: OwmResponse | null = null;

    constructor(apiKey: string) {
        super();
        this.name = 'OpenWeatherMap';
        this.id = 'openweathermap';
        this.apiKey = apiKey;
        console.log('Constructed with ' + apiKey);
    }

    withOwmResponse(
        lat: Coordinate,
        lon: Coordinate,
        callback: (response: OwmResponse) => void,
        onFailure: FailureCallback
    ): void {
        const provider = this;
        const url = 'https://api.openweathermap.org/data/3.0/onecall?appid=' + this.apiKey + '&lat=' + lat + '&lon=' + lon + '&units=imperial&exclude=alerts,minutely';

        console.log('Requesting ' + url);

        request(
            url,
            'GET',
            function(response) {
                let weatherData: OwmResponse | null;
                try {
                    weatherData = JSON.parse(response);
                }
                catch (ex) {
                    onFailure({ stage: 'provider_data', code: 'owm_parse_error' });
                    return;
                }
                if (!weatherData || !weatherData.hourly || !weatherData.current || !weatherData.daily) {
                    onFailure({ stage: 'provider_data', code: 'owm_missing_fields' });
                    return;
                }
                console.log('Found timezone: ' + weatherData.timezone);
                // cache weather data (use same request for sun events and weather forecast)
                provider.weatherDataCache = weatherData;
                callback(weatherData);
            },
            function(error) {
                console.log('[!] OpenWeatherMap request failed: ' + JSON.stringify(error));
                onFailure({ stage: 'provider_data', code: 'owm_' + error.code });
            }
        );
    }

    withWeatherData(
        lat: Coordinate,
        lon: Coordinate,
        callback: (response: OwmResponse) => void,
        onFailure: FailureCallback
    ): void {
        if (this.weatherDataCache === null) {
            this.withOwmResponse(lat, lon, callback, onFailure);
        }
        else {
            callback(this.weatherDataCache);
        }
    }

    // ============== IMPORTANT OVERRIDE ================
    withSunEvents(
        lat: Coordinate,
        lon: Coordinate,
        callback: (sunEvents: SunEvent[]) => void,
        onFailure: FailureCallback
    ): void {
        console.log('This is the overridden implementation of withSunEvents');
        this.withOwmResponse(lat, lon, function(owmResponse) {
            const days = owmResponse.daily;

            if (!Array.isArray(days) || days.length < 2) {
                onFailure({ stage: 'sun_events', code: 'owm_missing_daily' });
                return;
            }

            const sunEvents: SunEvent[] = [
                { type: 'sunrise', date: new Date(days[0].sunrise * 1000) },
                { type: 'sunset', date: new Date(days[0].sunset * 1000) },
                { type: 'sunrise', date: new Date(days[1].sunrise * 1000) },
                { type: 'sunset', date: new Date(days[1].sunset * 1000) }
            ];
            const now = new Date();
            const nextSunEvents = sunEvents.filter(function(sunEvent) {
                return sunEvent.date > now;
            });
            const next24HourSunEvents = nextSunEvents.slice(0, 2);
            console.log('The next ' + sunEvents[0].type + ' is at ' + sunEvents[0].date.toTimeString());
            console.log('The next ' + sunEvents[1].type + ' is at ' + sunEvents[1].date.toTimeString());
            callback(next24HourSunEvents);
        }, onFailure);
    }

    withProviderData(
        lat: Coordinate,
        lon: Coordinate,
        force: boolean,
        onSuccess: () => void,
        onFailure: FailureCallback
    ): void {
        // onSuccess expects that this.hasValidData() will be true
        const provider = this;
        console.log('This is the overridden implementation of withProviderData');
        this.withWeatherData(lat, lon, function(weatherData) {
            provider.tempTrend = weatherData.hourly.map(function(entry) {
                return entry.temp;
            });
            provider.precipTrend = weatherData.hourly.map(function(entry) {
                return entry.pop;
            });
            provider.humidityTrend = weatherData.hourly.map(function(entry) {
                return entry.humidity;
            });
            provider.startTime = weatherData.hourly[0].dt;
            provider.currentTemp = weatherData.current.temp;
            provider.uvIndex = weatherData.current.uvi;
            onSuccess();
        }, onFailure);
    }
}

export = OpenWeatherMapProvider;
