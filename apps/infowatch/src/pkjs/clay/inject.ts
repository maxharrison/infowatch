// Clay custom function. Clay serializes this function with toString() and runs
// it inside the config web page, so it must stay self-contained: no imports,
// no references to anything outside its own body, and no syntax that makes the
// compiler emit helpers (classes, spread, for-of, etc.).

interface StoredFetchStatus {
    time: string;
    name: string;
    error?: FetchFailure;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type ClayItem = any;

/** Clay's config page API (`this` inside the custom function). */
interface ClayConfigApi {
    EVENTS: { AFTER_BUILD: string };
    meta: {
        userData: {
            lastFetchSuccess?: string | null;
            lastFetchAttempt?: string | null;
            /** Suggested label for each city, by time zone. */
            cityLabels: { [zone: string]: string };
        };
    };
    on(event: string, handler: () => void): void;
    getItemByMessageKey(messageKey: string): ClayItem;
    serialize(): unknown;
}

const customClay = function (this: ClayConfigApi, minified: { $: ClayItem }) {
    var clayConfig = this;
    var $ = minified.$;

    /**
     * Parse stored JSON safely.
     *
     * @param value Raw JSON string.
     * @returns Parsed object or null.
     */
    function parseStoredJson(value: string | null | undefined): StoredFetchStatus | null {
        if (value === null || value === undefined) {
            return null;
        }

        try {
            return JSON.parse(value);
        }
        catch (ex) {
            return null;
        }
    }

    clayConfig.on(clayConfig.EVENTS.AFTER_BUILD, function() {
        var lastFetchSuccessTime: number | null;
        var attemptText;

        var clayFetch = clayConfig.getItemByMessageKey('fetch');
        clayFetch.set(false);

        // Save initial states to detect changes to provider
        var clayOwmApiKey = clayConfig.getItemByMessageKey('owmApiKey');
        var clayProvider = clayConfig.getItemByMessageKey('provider');
        var clayLocation = clayConfig.getItemByMessageKey('location');
        var initProvider = clayProvider.get();
        var initOwmApiKey = clayOwmApiKey.get();
        var initLocation = clayLocation.get();

        // Configure default provide section layout
        if (initProvider !== 'openweathermap') {
            clayOwmApiKey.hide();
        }

        // Configure logic for updating the provider section layout
        clayProvider.on('change', function(this: ClayItem) {
            if (this.get() === 'openweathermap') {
                clayOwmApiKey.show();
            }
            else {
                clayOwmApiKey.hide();
            }
            console.log('Provider set to ' + this.get());
        });

        // Show only the second city options that apply
        var claySecondCityEnabled = clayConfig.getItemByMessageKey('secondCityEnabled');
        var claySecondCity = clayConfig.getItemByMessageKey('secondCity');
        var clayOffset = clayConfig.getItemByMessageKey('secondCityOffset');
        var clayLabel = clayConfig.getItemByMessageKey('secondCityLabel');

        function setVisible(item: ClayItem, visible: boolean) {
            if (visible) {
                item.show();
            }
            else {
                item.hide();
            }
        }

        function layoutSecondCity() {
            var enabled = Boolean(claySecondCityEnabled.get());
            setVisible(claySecondCity, enabled);
            setVisible(clayLabel, enabled);
            setVisible(clayOffset, enabled && claySecondCity.get() === 'custom');
        }

        layoutSecondCity();
        claySecondCityEnabled.on('change', layoutSecondCity);
        claySecondCity.on('change', function() {
            var label = clayConfig.meta.userData.cityLabels[claySecondCity.get()];
            if (label) {
                clayLabel.set(label);
            }
            layoutSecondCity();
        });

        // Show last weather fetch status
        lastFetchSuccessTime = null;
        var lastFetchSuccess = parseStoredJson(clayConfig.meta.userData.lastFetchSuccess);
        if (lastFetchSuccess !== null) {
            var date = new Date(lastFetchSuccess.time);
            lastFetchSuccessTime = date.getTime();
            $('#lastFetchSpan').ht(date.toLocaleDateString() + ' ' + date.toLocaleTimeString() + ' with ' + lastFetchSuccess.name);
        }

        var lastFetchAttempt = parseStoredJson(clayConfig.meta.userData.lastFetchAttempt);
        if (lastFetchAttempt !== null && lastFetchAttempt.error) {
            var attemptDate = new Date(lastFetchAttempt.time);
            var attemptTime = attemptDate.getTime();
            var shouldShowLastAttempt = !Boolean(lastFetchSuccessTime) || attemptTime > (lastFetchSuccessTime as number);

            if (shouldShowLastAttempt) {
                attemptText = '<br>Last failed attempt:<br>';
                attemptText += attemptDate.toLocaleDateString() + ' ' + attemptDate.toLocaleTimeString() + ' with ' + lastFetchAttempt.name;
                attemptText += '<br>Error: ' + lastFetchAttempt.error.stage + ': ' + lastFetchAttempt.error.code;
                $('#lastAttemptBlock').ht(attemptText);
            }
        }

        // Override submit handler to force re-fetch if provider config changed
        $('#main-form').on('submit', function() {
            var returnTo;
            if (clayProvider.get() !== initProvider
                || clayOwmApiKey.get() !== initOwmApiKey
                || clayLocation.get() !== initLocation) {
                clayFetch.set(true);
            }

            // Copied from original handler ($.off requires non-anonymous handler)
            returnTo = (window as unknown as { returnTo?: string }).returnTo || 'pebblejs://close#';
            location.href = returnTo +
                encodeURIComponent(JSON.stringify(clayConfig.serialize()));
        });
    });
};

export = customClay;
