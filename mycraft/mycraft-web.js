// Mycraft Defense — browser glue (audio + input).
// Loaded as a plain <script> BEFORE the wasm boots, defining globals the
// wasm-bindgen externs call into. (Plain scripts work everywhere — Safari
// choked on wasm-bindgen's inline ES-module imports.)

(function () {
    if (window.__mycraftGlue) return;
    window.__mycraftGlue = true;

    // ---- Web Audio backend ----
    var AC = window.AudioContext || window.webkitAudioContext;
    var ctx = new AC();
    var buffers = {};
    var music = null;

    // autoplay policy: unlock on the first user gesture
    document.addEventListener('pointerdown', function () { ctx.resume(); });
    document.addEventListener('keydown', function () { ctx.resume(); });

    window.playSound = function (path, volume, speed, isMusic) {
        if (ctx.state !== 'running') { ctx.resume(); }
        var url = 'assets/' + path;
        var start = function (buf) {
            var src = ctx.createBufferSource();
            src.buffer = buf;
            src.playbackRate.value = speed;
            var gain = ctx.createGain();
            gain.gain.value = volume;
            src.connect(gain);
            gain.connect(ctx.destination);
            if (isMusic) {
                src.loop = true;
                if (music) { try { music.stop(); } catch (e) {} }
                music = src;
            }
            src.start();
            if (!isMusic) {
                src.onended = function () {
                    try { src.disconnect(); gain.disconnect(); } catch (e) {}
                };
            }
        };
        if (buffers[url]) { start(buffers[url]); return; }
        fetch(url)
            .then(function (r) { return r.arrayBuffer(); })
            .then(function (ab) { return ctx.decodeAudioData(ab); })
            .then(function (buf) { buffers[url] = buf; start(buf); })
            .catch(function (e) { console.warn('[mycraft] audio load failed:', url, e); });
    };

    // ---- pointer capture on right-drag (camera orbit outside the window) ----
    window.setupRightDragCapture = function () {
        var install = function () {
            var c = document.querySelector('canvas');
            if (c) {
                c.addEventListener('pointerdown', function (e) {
                    if (e.button === 2) {
                        try { c.setPointerCapture(e.pointerId); } catch (err) {}
                    }
                }, true);
                return;
            }
            requestAnimationFrame(install);
        };
        install();
    };

    // ---- fullscreen (menu checkbox + F key; Safari via prefixes) ----
    window.setFullscreen = function (on) {
        var d = document;
        var active = !!(d.fullscreenElement || d.webkitFullscreenElement);
        if (on && !active) {
            var el = d.documentElement;
            (el.requestFullscreen || el.webkitRequestFullscreen).call(el);
        } else if (!on && active) {
            (d.exitFullscreen || d.webkitExitFullscreen).call(d);
        }
    };
})();
