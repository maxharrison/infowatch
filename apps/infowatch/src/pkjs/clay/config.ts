import secondCity = require('../second-city');

const meta: { version: string } = require('../../../package.json');

const cityOptions = secondCity.CITIES.map(function(city) {
    return { "label": city.name, "value": city.zone };
}).concat([{ "label": "Other (UTC offset)", "value": secondCity.CUSTOM }]);

const clayConfig = [
    {
        "type": "heading",
        "defaultValue": "InfoWatch"
    },
    {
        "type": "section",
        "items": [
            {
                "type": "heading",
                "defaultValue": "Weather"
            },
            {
                "type": "input",
                "label": "Location",
                "messageKey": "location",
                "description": "Leave blank to use GPS.",
                "attributes": {
                    "placeholder": "City or address"
                }
            },
            {
                "type": "select",
                "label": "Provider",
                "messageKey": "provider",
                "defaultValue": "wunderground",
                "options": [
                    { "label": "Weather Underground", "value": "wunderground" },
                    { "label": "OpenWeatherMap", "value": "openweathermap" }
                ]
            },
            {
                "type": "input",
                "label": "API key",
                "messageKey": "owmApiKey",
                "description": "<a href='https://openweathermap.org/'>Get an OpenWeatherMap key</a>"
            },
            {
                "type": "toggle",
                "label": "Refresh when I save",
                "messageKey": "fetch",
                "description": "Last update: <span id='lastFetchSpan'>never</span><span id='lastAttemptBlock'></span>"
            }
        ]
    },
    {
        "type": "section",
        "items": [
            {
                "type": "heading",
                "defaultValue": "Second city"
            },
            {
                "type": "toggle",
                "label": "Show second city",
                "messageKey": "secondCityEnabled",
                "defaultValue": true
            },
            {
                "type": "select",
                "label": "City",
                "messageKey": "secondCity",
                "defaultValue": "Asia/Bangkok",
                "options": cityOptions
            },
            {
                "type": "select",
                "label": "UTC offset",
                "messageKey": "secondCityOffset",
                "defaultValue": "420",
                "description": "Does not adjust for daylight saving.",
                "options": [
                    { "label": "UTC-12:00", "value": "-720" },
                    { "label": "UTC-11:00", "value": "-660" },
                    { "label": "UTC-10:00", "value": "-600" },
                    { "label": "UTC-09:30", "value": "-570" },
                    { "label": "UTC-09:00", "value": "-540" },
                    { "label": "UTC-08:00", "value": "-480" },
                    { "label": "UTC-07:00", "value": "-420" },
                    { "label": "UTC-06:00", "value": "-360" },
                    { "label": "UTC-05:00", "value": "-300" },
                    { "label": "UTC-04:00", "value": "-240" },
                    { "label": "UTC-03:30", "value": "-210" },
                    { "label": "UTC-03:00", "value": "-180" },
                    { "label": "UTC-02:00", "value": "-120" },
                    { "label": "UTC-01:00", "value": "-60" },
                    { "label": "UTC+00:00", "value": "0" },
                    { "label": "UTC+01:00", "value": "60" },
                    { "label": "UTC+02:00", "value": "120" },
                    { "label": "UTC+03:00", "value": "180" },
                    { "label": "UTC+03:30", "value": "210" },
                    { "label": "UTC+04:00", "value": "240" },
                    { "label": "UTC+04:30", "value": "270" },
                    { "label": "UTC+05:00", "value": "300" },
                    { "label": "UTC+05:30", "value": "330" },
                    { "label": "UTC+05:45", "value": "345" },
                    { "label": "UTC+06:00", "value": "360" },
                    { "label": "UTC+06:30", "value": "390" },
                    { "label": "UTC+07:00", "value": "420" },
                    { "label": "UTC+08:00", "value": "480" },
                    { "label": "UTC+08:45", "value": "525" },
                    { "label": "UTC+09:00", "value": "540" },
                    { "label": "UTC+09:30", "value": "570" },
                    { "label": "UTC+10:00", "value": "600" },
                    { "label": "UTC+10:30", "value": "630" },
                    { "label": "UTC+11:00", "value": "660" },
                    { "label": "UTC+12:00", "value": "720" },
                    { "label": "UTC+12:45", "value": "765" },
                    { "label": "UTC+13:00", "value": "780" },
                    { "label": "UTC+14:00", "value": "840" }
                ]
            },
            {
                "type": "input",
                "label": "Label",
                "messageKey": "secondCityLabel",
                "defaultValue": "BKK",
                "attributes": {
                    "maxlength": 7
                }
            }
        ]
    },
    {
        "type": "section",
        "items": [
            {
                "type": "heading",
                "defaultValue": "Watchface"
            },
            {
                "type": "toggle",
                "label": "Shade the night on the graph",
                "messageKey": "dayNightShading",
                "defaultValue": true
            },
            {
                "type": "select",
                "label": "Bluetooth icon",
                "messageKey": "btIcons",
                "defaultValue": "both",
                "options": [
                    { "label": "Always", "value": "both" },
                    { "label": "Only when connected", "value": "connected" },
                    { "label": "Only when disconnected", "value": "disconnected" },
                    { "label": "Never", "value": "none" }
                ]
            },
            {
                "type": "toggle",
                "label": "Vibrate when Bluetooth disconnects",
                "messageKey": "vibe",
                "defaultValue": false
            },
            {
                "type": "toggle",
                "label": "Show Quiet Time icon",
                "messageKey": "showQt",
                "defaultValue": true
            }
        ]
    },
    {
        "type": "submit",
        "defaultValue": "Save"
    },
    {
        "type": "text",
        "defaultValue": "v" + meta.version + " · <a href=\"https://github.com/maxharrison/pebble\">GitHub</a>"
    }
];

export = clayConfig;
