/** Side of the square cover, as drawn by src/watch/ui/music.rs. */
const COVER_SIZE = 48;
// More than fits on the watch, so it ends longer text in "…".
const MAX_TEXT_LENGTH = 40;

/** What is playing, or an empty title for nothing. Null until the Pebble app says. */
let current: AppMessagePayload | null = null;
/** What the watch was last sent, to send only changes. */
let sent: string | null = null;
let subscription: { unsubscribe(): void } | null = null;

/**
 * Get the text of a plugin property, cut to what the watch shows.
 *
 * @param property Plugin property, if the plugin sent it.
 * @returns Its text, or an empty string.
 */
function text(property: PluginProperty | undefined): string {
    const shape = property && (property.longText || property.shortText);
    // The pattern drops half an emoji left at the end by the cut.
    return shape ? shape.text.slice(0, MAX_TEXT_LENGTH).replace(/[\uD800-\uDBFF]$/, '') : '';
}

/**
 * Decode base64 into bytes for an AppMessage.
 *
 * @param base64 Encoded data.
 * @returns The bytes.
 */
function bytes(base64: string): number[] {
    return atob(base64).split('').map(function(character) {
        return character.charCodeAt(0);
    });
}

/**
 * Build the AppMessage for a track.
 *
 * @param track Plugin properties of the track, or undefined for none.
 * @returns AppMessage dictionary for the watch.
 */
function trackPayload(track: PluginProperties | undefined): AppMessagePayload {
    const playing = track && track.playing;
    if (!track || !playing || !playing.boolean || !playing.boolean.value) {
        return { MUSIC_TITLE: '', MUSIC_ARTIST: '' };
    }
    const payload: AppMessagePayload = { MUSIC_TITLE: text(track.title), MUSIC_ARTIST: text(track.artist) };
    const cover = track.artwork && track.artwork.image;
    if (cover && cover.width === COVER_SIZE && cover.height === COVER_SIZE) {
        payload.MUSIC_COVER_PALETTE = bytes(cover.palette);
        payload.MUSIC_COVER_PIXELS = bytes(cover.pixels);
    }
    return payload;
}

/**
 * Send what is playing to the watch if it is not what it already has.
 */
function sendMusic(): void {
    if (current === null) {
        return;
    }
    const key = JSON.stringify(current);
    if (key === sent) {
        return;
    }
    Pebble.sendAppMessage(current, function() {
        sent = key;
    }, function() {
        console.log('[!] Failed to send the music');
    });
}

/**
 * Follow the music on the phone while the setting is on. Does nothing in
 * Pebble apps without plugins; iPhones do not share their music.
 *
 * @param enabled Whether to show music.
 */
function watchMusic(enabled: boolean): void {
    if (typeof Pebble.subscribeToSource !== 'function' || enabled === (subscription !== null)) {
        return;
    }
    if (subscription) {
        subscription.unsubscribe();
        subscription = null;
        current = trackPayload(undefined);
        sendMusic();
        return;
    }
    subscription = Pebble.subscribeToSource({
        category: 'music',
        item: 'track',
        iconPixelSize: { w: COVER_SIZE, h: COVER_SIZE },
        onData: function(update) {
            const track = update.instances[0];
            current = trackPayload(track && track.properties);
            sendMusic();
        },
        onError: function(error) {
            console.log('[!] Music failed: ' + error.code);
        }
    });
}

export = { watchMusic: watchMusic, sendMusic: sendMusic };
