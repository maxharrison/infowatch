interface CalendarEvent {
    name: string;
    /** Epoch seconds. */
    start: number;
}

// As many as the watch can show and store.
const MAX_NAME_LENGTH = 20;

/**
 * Upcoming events, soonest first, as last reported by the Pebble app. Null
 * until it reports any, so the watch keeps the event it has.
 */
let events: CalendarEvent[] | null = null;
/** The event the watch was last sent, to send only changes. */
let sent: string | null = null;

/**
 * Get the text of a plugin property.
 *
 * @param property Plugin property, if the plugin sent it.
 * @returns Its text, or an empty string.
 */
function text(property: PluginProperty | undefined): string {
    const shape = property && (property.longText || property.shortText);
    return shape ? shape.text : '';
}

/**
 * Build the AppMessage for an event.
 *
 * @param event Event to show, or undefined for none.
 * @returns AppMessage dictionary for the watch.
 */
function eventPayload(event: CalendarEvent | undefined): AppMessagePayload {
    return {
        EVENT_START: event ? event.start : 0,
        // The pattern drops half an emoji left at the end by the cut.
        EVENT_NAME: event ? event.name.slice(0, MAX_NAME_LENGTH).replace(/[\uD800-\uDBFF]$/, '') : ''
    };
}

/**
 * Send the next event to the watch if it is not the one it already has.
 */
function sendNextEvent(): void {
    if (events === null) {
        return;
    }
    const now = Date.now() / 1000;
    const payload = eventPayload(events.filter(function(event) {
        return event.start > now;
    })[0]);
    const key = JSON.stringify(payload);
    if (key === sent) {
        return;
    }
    Pebble.sendAppMessage(payload, function() {
        sent = key;
    }, function() {
        console.log('[!] Failed to send the next event');
    });
}

/**
 * Follow the calendar in the Pebble app. Does nothing in Pebble apps without
 * plugins; without permission, the watch shows no event.
 */
function watchCalendar(): void {
    if (typeof Pebble.subscribeToSource !== 'function') {
        return;
    }
    Pebble.subscribeToSource({
        category: 'calendar',
        item: 'event',
        onData: function(update) {
            events = update.instances.filter(function(instance) {
                const allDay = instance.properties.all_day;
                const start = instance.properties.starts_at;
                return Boolean(start && start.timestamp) && !(allDay && allDay.boolean && allDay.boolean.value);
            }).map(function(instance) {
                return {
                    name: text(instance.properties.name),
                    start: (instance.properties.starts_at as { timestamp: { value: number } }).timestamp.value
                };
            }).sort(function(a, b) {
                return a.start - b.start;
            });
            sendNextEvent();
        },
        onError: function(error) {
            console.log('[!] Calendar failed: ' + error.code);
        }
    });
}

export = { watchCalendar: watchCalendar, sendNextEvent: sendNextEvent, eventPayload: eventPayload };
