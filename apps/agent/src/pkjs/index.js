// Phone side: collects the audio the watch streams, and uploads it as a WAV
// file when the watch says to send it.

var UPLOAD_TIMEOUT_MS = 30000;
var WAV_HEADER_BYTES = 44;
// Results the watch understands (see src/watch/message.rs).
var RESULT_SENT = 1;
var RESULT_FAILED = 2;

var chunks = [];
var sampleRate = 16000;
var streaming = false;
// The watch asked to send, but the end of the audio has not arrived yet.
var sendWhenStopped = false;

function setting(name, fallback) {
    return localStorage.getItem(name) || fallback;
}

function writeText(view, offset, text) {
    for (var i = 0; i < text.length; i++) {
        view.setUint8(offset + i, text.charCodeAt(i));
    }
}

/**
 * Wrap 16-bit mono PCM chunks in a WAV file.
 *
 * @param {ArrayBuffer[]} parts PCM chunks in order.
 * @param {number} rate Samples per second.
 * @returns {ArrayBuffer} The file.
 */
function toWav(parts, rate) {
    var size = parts.reduce(function(total, part) {
        return total + part.byteLength;
    }, 0);
    var bytes = new Uint8Array(WAV_HEADER_BYTES + size);
    var view = new DataView(bytes.buffer);
    writeText(view, 0, 'RIFF');
    view.setUint32(4, WAV_HEADER_BYTES - 8 + size, true);
    writeText(view, 8, 'WAVEfmt ');
    view.setUint32(16, 16, true);  // Length of this section
    view.setUint16(20, 1, true);  // PCM
    view.setUint16(22, 1, true);  // Channels
    view.setUint32(24, rate, true);
    view.setUint32(28, rate * 2, true);  // Bytes per second
    view.setUint16(32, 2, true);  // Bytes per sample
    view.setUint16(34, 16, true);  // Bits per sample
    writeText(view, 36, 'data');
    view.setUint32(40, size, true);

    var offset = WAV_HEADER_BYTES;
    parts.forEach(function(part) {
        bytes.set(new Uint8Array(part), offset);
        offset += part.byteLength;
    });
    return bytes.buffer;
}

function report(result, text) {
    console.log('Result ' + result + ': ' + text);
    // The watch shows about this much on one screen.
    Pebble.sendAppMessage({ RESULT: result, TEXT: text.slice(0, 200) });
}

function upload() {
    var url = localStorage.getItem('url');
    if (!url) {
        report(RESULT_FAILED, 'Set the server address in the Pebble app.');
        return;
    }
    if (chunks.length === 0) {
        report(RESULT_FAILED, 'No audio reached the phone.');
        return;
    }

    var wav = toWav(chunks, sampleRate);
    chunks = [];
    console.log('Uploading ' + wav.byteLength + ' bytes');

    var xhr = new XMLHttpRequest();
    xhr.open('POST', url);
    xhr.timeout = UPLOAD_TIMEOUT_MS;
    xhr.setRequestHeader('Content-Type', 'audio/wav');
    xhr.setRequestHeader('Authorization', 'Bearer ' + localStorage.getItem('token'));
    xhr.onload = function() {
        if (xhr.status === 401) {
            report(RESULT_FAILED, 'The server did not accept the token.');
            return;
        }
        if (xhr.status < 200 || xhr.status >= 300) {
            report(RESULT_FAILED, 'Server error ' + xhr.status + '.');
            return;
        }
        report(RESULT_SENT, '');
    };
    // The phone also refuses a server it has not been allowed to reach yet, and
    // then asks about it in the Pebble app.
    xhr.onerror = function() {
        report(RESULT_FAILED, 'Could not reach the server. Check for a request in the Pebble app.');
    };
    xhr.ontimeout = function() {
        report(RESULT_FAILED, 'The server took too long.');
    };
    xhr.send(wav);
}

Pebble.addEventListener('ready', function() {
    // The microphone can only stream once this code is running.
    Pebble.sendAppMessage({ READY: 1, BUZZ: Number(setting('buzz', '0')) });
});

Pebble.addEventListener('audiostreamstart', function(e) {
    chunks = [];
    sampleRate = e.sampleRate;
    streaming = true;
    sendWhenStopped = false;
});

Pebble.addEventListener('audiostream', function(e) {
    chunks.push(e.data);
});

Pebble.addEventListener('audiostreamstop', function() {
    streaming = false;
    if (sendWhenStopped) {
        sendWhenStopped = false;
        upload();
    }
});

Pebble.addEventListener('appmessage', function(e) {
    if (!e.payload.SEND) {
        return;
    }
    if (streaming) {
        sendWhenStopped = true;
    }
    else {
        upload();
    }
});

// Messages from the settings page (config.html).
Pebble.addEventListener('configmessage', function(e) {
    if (e.data.url !== undefined) {
        localStorage.setItem('url', e.data.url);
        localStorage.setItem('token', e.data.token);
        localStorage.setItem('buzz', e.data.buzz);
    }
    e.respond({ url: setting('url', ''), token: setting('token', ''), buzz: setting('buzz', '0') });
});
