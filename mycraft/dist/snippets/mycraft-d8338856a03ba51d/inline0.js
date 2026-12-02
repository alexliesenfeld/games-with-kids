
function mctx() {
    if (!window.__mycraftCtx) {
        const AC = window.AudioContext || window.webkitAudioContext;
        const ctx = new AC();
        window.__mycraftCtx = ctx;
        window.__mycraftBuf = {};
        window.__mycraftMusic = null;
        // autoplay policy: unlock on the first user gesture
        document.addEventListener('pointerdown', () => ctx.resume());
        document.addEventListener('keydown', () => ctx.resume());
    }
    return window.__mycraftCtx;
}

export function playSound(path, volume, speed, music) {
    const ctx = mctx();
    if (ctx.state !== 'running') { ctx.resume(); }
    const url = 'assets/' + path;
    const start = (buf) => {
        const src = ctx.createBufferSource();
        src.buffer = buf;
        src.playbackRate.value = speed;
        const gain = ctx.createGain();
        gain.gain.value = volume;
        src.connect(gain);
        gain.connect(ctx.destination);
        if (music) {
            src.loop = true;
            if (window.__mycraftMusic) {
                try { window.__mycraftMusic.stop(); } catch (e) {}
            }
            window.__mycraftMusic = src;
        }
        src.start();
        if (!music) {
            src.onended = () => {
                try { src.disconnect(); gain.disconnect(); } catch (e) {}
            };
        }
    };
    if (window.__mycraftBuf[url]) { start(window.__mycraftBuf[url]); return; }
    fetch(url)
        .then(r => r.arrayBuffer())
        .then(ab => ctx.decodeAudioData(ab))
        .then(buf => { window.__mycraftBuf[url] = buf; start(buf); })
        .catch(e => console.warn('[mycraft] audio load failed:', url, e));
}
