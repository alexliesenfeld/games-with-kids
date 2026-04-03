var canvas = document.getElementById('gameCanvas');
var ctx = canvas.getContext('2d');
var speedText = document.getElementById('speed-text');
var distanceText = document.getElementById('distance-text');
var levelCompleteUI = document.getElementById('level-complete');
var boostButton = document.getElementById('boost-button');
var jumpButton = document.getElementById('jump-button');
var throwButton = document.getElementById('throw-button');

var requestFrame = window.requestAnimationFrame ||
    window.webkitRequestAnimationFrame ||
    window.mozRequestAnimationFrame ||
    function (callback) {
        return window.setTimeout(callback, 16);
    };

var AudioContextConstructor = window.AudioContext || window.webkitAudioContext;
var isTouchDevice = 'ontouchstart' in window ||
    (navigator.maxTouchPoints && navigator.maxTouchPoints > 0) ||
    (navigator.msMaxTouchPoints && navigator.msMaxTouchPoints > 0);
var isLegacyTablet = /iPad/i.test(navigator.userAgent || '') ||
    (isTouchDevice && Math.max(screen.width || 0, screen.height || 0) <= 1024);
var lowSpecMode = !!isLegacyTablet;
var terrainSampleStep = lowSpecMode ? 16 : 10;
var maxParticles = lowSpecMode ? 45 : 90;
var lastTouchTime = 0;

function getNow() {
    if (Date.now) {
        return Date.now();
    }
    return new Date().getTime();
}

function setText(node, text) {
    if (!node) {
        return;
    }
    if (typeof node.textContent !== 'undefined') {
        node.textContent = text;
    } else {
        node.innerText = text;
    }
}

function preventDefault(event) {
    if (event && event.preventDefault) {
        event.preventDefault();
    }
}

function markTouchInteraction() {
    lastTouchTime = getNow();
}

function shouldIgnoreMouseEvent() {
    return getNow() - lastTouchTime < 700;
}

function getViewportWidth() {
    return window.innerWidth ||
        document.documentElement.clientWidth ||
        document.body.clientWidth ||
        1024;
}

function getViewportHeight() {
    return window.innerHeight ||
        document.documentElement.clientHeight ||
        document.body.clientHeight ||
        768;
}

function drawEllipsePath(context, x, y, radiusX, radiusY) {
    context.save();
    context.translate(x, y);
    context.scale(radiusX, radiusY);
    context.beginPath();
    context.arc(0, 0, 1, 0, Math.PI * 2, false);
    context.restore();
}

function createGainNode(audioContext) {
    if (!audioContext) {
        return null;
    }
    if (audioContext.createGain) {
        return audioContext.createGain();
    }
    if (audioContext.createGainNode) {
        return audioContext.createGainNode();
    }
    return null;
}

function audioSetValue(param, value, time) {
    if (!param) {
        return;
    }
    if (typeof param.setValueAtTime === 'function') {
        param.setValueAtTime(value, time);
    } else {
        param.value = value;
    }
}

function audioRampValue(param, value, time, exponential) {
    if (!param) {
        return;
    }
    if (exponential && typeof param.exponentialRampToValueAtTime === 'function' && value > 0) {
        param.exponentialRampToValueAtTime(value, time);
    } else if (typeof param.linearRampToValueAtTime === 'function') {
        param.linearRampToValueAtTime(value, time);
    } else {
        param.value = value;
    }
}

function safeSetGain(gainNode, value, currentTime) {
    if (!gainNode || !gainNode.gain) {
        return;
    }
    if (typeof gainNode.gain.setTargetAtTime === 'function') {
        gainNode.gain.setTargetAtTime(value, currentTime, 0.1);
    } else {
        gainNode.gain.value = value;
    }
}

function startAudioNode(node, time) {
    if (!node) {
        return;
    }
    if (typeof node.start === 'function') {
        node.start(time || 0);
    } else if (typeof node.noteOn === 'function') {
        node.noteOn(time || 0);
    }
}

function stopAudioNode(node, time) {
    if (!node) {
        return;
    }
    if (typeof node.stop === 'function') {
        node.stop(time || 0);
    } else if (typeof node.noteOff === 'function') {
        node.noteOff(time || 0);
    }
}

function AudioManager() {
    this.ctx = null;
    this.nextChugTime = 0;
    this.rumbleSource = null;
    this.rumbleGain = null;
    this.noiseBuffer = null;
    this.enabled = !!AudioContextConstructor;
}

AudioManager.prototype.init = function () {
    if (!this.enabled || this.ctx) {
        return;
    }
    try {
        this.ctx = new AudioContextConstructor();
        this.createNoiseBuffer();
    } catch (error) {
        this.enabled = false;
        this.ctx = null;
    }
};

AudioManager.prototype.resume = function () {
    if (this.ctx && this.ctx.state === 'suspended' && typeof this.ctx.resume === 'function') {
        this.ctx.resume();
    }
};

AudioManager.prototype.createNoiseBuffer = function () {
    if (!this.ctx) {
        return null;
    }
    if (this.noiseBuffer) {
        return this.noiseBuffer;
    }

    var bufferSize = this.ctx.sampleRate * 2;
    var buffer = this.ctx.createBuffer(1, bufferSize, this.ctx.sampleRate);
    var data = buffer.getChannelData(0);
    var i;

    for (i = 0; i < bufferSize; i++) {
        data[i] = Math.random() * 2 - 1;
    }

    this.noiseBuffer = buffer;
    return buffer;
};

AudioManager.prototype.initRumble = function () {
    var filter;

    if (!this.ctx || this.rumbleSource || !this.noiseBuffer) {
        return;
    }

    this.rumbleSource = this.ctx.createBufferSource();
    this.rumbleSource.buffer = this.noiseBuffer;
    this.rumbleSource.loop = true;

    filter = this.ctx.createBiquadFilter();
    filter.type = 'lowpass';
    filter.frequency.value = 80;

    this.rumbleGain = createGainNode(this.ctx);
    if (!this.rumbleGain) {
        this.rumbleSource = null;
        return;
    }
    this.rumbleGain.gain.value = 0;

    this.rumbleSource.connect(filter);
    filter.connect(this.rumbleGain);
    this.rumbleGain.connect(this.ctx.destination);

    startAudioNode(this.rumbleSource, 0);
};

AudioManager.prototype.updateRumble = function (speed) {
    var targetGain;

    if (!this.ctx || !this.rumbleGain) {
        return;
    }

    targetGain = Math.min(0.04, speed * 0.003);
    safeSetGain(this.rumbleGain, targetGain, this.ctx.currentTime);
};

AudioManager.prototype.playChug = function (speed, interval) {
    var now;
    var duration;
    var hiss;
    var hissFilter;
    var hissGain;
    var thump;
    var thumpGain;

    if (!this.ctx || !this.noiseBuffer) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    duration = Math.min(0.15, (interval / 1000) * 0.8);

    hiss = this.ctx.createBufferSource();
    hiss.buffer = this.noiseBuffer;
    hissFilter = this.ctx.createBiquadFilter();
    hissFilter.type = 'bandpass';
    audioSetValue(hissFilter.frequency, 800 + speed * 40, now);
    hissFilter.Q.value = 1.5;
    hissGain = createGainNode(this.ctx);
    if (!hissGain) {
        return;
    }
    audioSetValue(hissGain.gain, 0, now);
    audioRampValue(hissGain.gain, 0.06, now + 0.01, false);
    audioRampValue(hissGain.gain, 0.001, now + duration, true);
    hiss.connect(hissFilter);
    hissFilter.connect(hissGain);
    hissGain.connect(this.ctx.destination);
    startAudioNode(hiss, now);
    stopAudioNode(hiss, now + duration);

    thump = this.ctx.createOscillator();
    thump.type = 'triangle';
    audioSetValue(thump.frequency, 50 + speed * 2, now);
    audioRampValue(thump.frequency, 30, now + duration * 0.6, true);
    thumpGain = createGainNode(this.ctx);
    if (!thumpGain) {
        return;
    }
    audioSetValue(thumpGain.gain, 0, now);
    audioRampValue(thumpGain.gain, 0.12, now + 0.005, false);
    audioRampValue(thumpGain.gain, 0.001, now + duration * 0.6, true);
    thump.connect(thumpGain);
    thumpGain.connect(this.ctx.destination);
    startAudioNode(thump, now);
    stopAudioNode(thump, now + duration * 0.6);
};

AudioManager.prototype.playThrow = function () {
    var now;
    var noise;
    var filter;
    var gain;

    if (!this.ctx || !this.noiseBuffer) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    noise = this.ctx.createBufferSource();
    noise.buffer = this.noiseBuffer;
    filter = this.ctx.createBiquadFilter();
    filter.type = 'bandpass';
    audioSetValue(filter.frequency, 1200, now);
    audioRampValue(filter.frequency, 400, now + 0.15, true);
    gain = createGainNode(this.ctx);
    if (!gain) {
        return;
    }
    audioSetValue(gain.gain, 0, now);
    audioRampValue(gain.gain, 0.06, now + 0.02, false);
    audioRampValue(gain.gain, 0.001, now + 0.15, true);
    noise.connect(filter);
    filter.connect(gain);
    gain.connect(this.ctx.destination);
    startAudioNode(noise, now);
    stopAudioNode(noise, now + 0.15);
};

AudioManager.prototype.playHit = function () {
    var now;
    var osc;
    var oscGain;
    var crunch;
    var crunchFilter;
    var crunchGain;

    if (!this.ctx || !this.noiseBuffer) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    osc = this.ctx.createOscillator();
    osc.type = 'sine';
    audioSetValue(osc.frequency, 600, now);
    audioRampValue(osc.frequency, 200, now + 0.15, true);
    oscGain = createGainNode(this.ctx);
    if (!oscGain) {
        return;
    }
    audioSetValue(oscGain.gain, 0.08, now);
    audioRampValue(oscGain.gain, 0.001, now + 0.15, true);
    osc.connect(oscGain);
    oscGain.connect(this.ctx.destination);

    crunch = this.ctx.createBufferSource();
    crunch.buffer = this.noiseBuffer;
    crunchFilter = this.ctx.createBiquadFilter();
    crunchFilter.type = 'highpass';
    crunchFilter.frequency.value = 1500;
    crunchGain = createGainNode(this.ctx);
    if (!crunchGain) {
        return;
    }
    audioSetValue(crunchGain.gain, 0.04, now);
    audioRampValue(crunchGain.gain, 0.001, now + 0.08, true);
    crunch.connect(crunchFilter);
    crunchFilter.connect(crunchGain);
    crunchGain.connect(this.ctx.destination);

    startAudioNode(osc, now);
    stopAudioNode(osc, now + 0.15);
    startAudioNode(crunch, now);
    stopAudioNode(crunch, now + 0.08);
};

AudioManager.prototype.playWhistle = function () {
    var now;
    var duration;
    var frequencies;
    var i;
    var freq;
    var osc;
    var lfo;
    var lfoGain;
    var filter;
    var gain;
    var noise;
    var nFilter;
    var nGain;

    if (!this.ctx || !this.noiseBuffer) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    duration = 0.7;
    frequencies = [587.33, 739.99, 880.00];

    for (i = 0; i < frequencies.length; i++) {
        freq = frequencies[i];
        osc = this.ctx.createOscillator();
        osc.type = 'sawtooth';
        audioSetValue(osc.frequency, freq, now);
        lfo = this.ctx.createOscillator();
        lfo.frequency.value = 6 + i;
        lfoGain = createGainNode(this.ctx);
        filter = this.ctx.createBiquadFilter();
        gain = createGainNode(this.ctx);
        if (!lfoGain || !gain) {
            continue;
        }
        lfoGain.gain.value = 2;
        lfo.connect(lfoGain);
        lfoGain.connect(osc.frequency);
        filter.type = 'lowpass';
        filter.frequency.value = freq * 1.8;
        audioSetValue(gain.gain, 0, now);
        audioRampValue(gain.gain, 0.03, now + 0.1, false);
        audioRampValue(gain.gain, 0.02, now + duration - 0.1, false);
        audioRampValue(gain.gain, 0, now + duration, false);
        osc.connect(filter);
        filter.connect(gain);
        gain.connect(this.ctx.destination);
        startAudioNode(lfo, now);
        startAudioNode(osc, now);
        stopAudioNode(osc, now + duration);
        stopAudioNode(lfo, now + duration);
    }

    noise = this.ctx.createBufferSource();
    noise.buffer = this.noiseBuffer;
    nFilter = this.ctx.createBiquadFilter();
    nFilter.type = 'bandpass';
    nFilter.frequency.value = 2500;
    nGain = createGainNode(this.ctx);
    if (!nGain) {
        return;
    }
    audioSetValue(nGain.gain, 0, now);
    audioRampValue(nGain.gain, 0.015, now + 0.1, false);
    audioRampValue(nGain.gain, 0, now + duration, false);
    noise.connect(nFilter);
    nFilter.connect(nGain);
    nGain.connect(this.ctx.destination);
    startAudioNode(noise, now);
    stopAudioNode(noise, now + duration);
};

AudioManager.prototype.playJump = function () {
    var now;
    var osc;
    var gain;

    if (!this.ctx) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    osc = this.ctx.createOscillator();
    osc.type = 'triangle';
    audioSetValue(osc.frequency, 150, now);
    audioRampValue(osc.frequency, 400, now + 0.1, true);
    audioRampValue(osc.frequency, 150, now + 0.3, true);
    gain = createGainNode(this.ctx);
    if (!gain) {
        return;
    }
    audioSetValue(gain.gain, 0.1, now);
    audioRampValue(gain.gain, 0.001, now + 0.3, true);
    osc.connect(gain);
    gain.connect(this.ctx.destination);
    startAudioNode(osc, now);
    stopAudioNode(osc, now + 0.3);
};

AudioManager.prototype.playHonk = function () {
    var now;
    var duration;
    var frequencies;
    var i;
    var freq;
    var osc;
    var lfo;
    var lfoGain;
    var gain;

    if (!this.ctx) {
        return;
    }
    this.resume();

    now = this.ctx.currentTime;
    duration = 1.2;
    frequencies = [311.13, 370.00];

    for (i = 0; i < frequencies.length; i++) {
        freq = frequencies[i];
        osc = this.ctx.createOscillator();
        osc.type = 'sawtooth';
        audioSetValue(osc.frequency, freq, now);
        lfo = this.ctx.createOscillator();
        lfo.frequency.value = 5;
        lfoGain = createGainNode(this.ctx);
        gain = createGainNode(this.ctx);
        if (!lfoGain || !gain) {
            continue;
        }
        lfoGain.gain.value = 2;
        lfo.connect(lfoGain);
        lfoGain.connect(osc.frequency);
        audioSetValue(gain.gain, 0, now);
        audioRampValue(gain.gain, 0.08, now + 0.1, false);
        audioRampValue(gain.gain, 0.08, now + duration - 0.2, false);
        audioRampValue(gain.gain, 0, now + duration, false);
        osc.connect(gain);
        gain.connect(this.ctx.destination);
        startAudioNode(lfo, now);
        startAudioNode(osc, now);
        stopAudioNode(osc, now + duration);
        stopAudioNode(lfo, now + duration);
    }
};

AudioManager.prototype.updateChug = function (speed) {
    var interval;
    var now;

    if (!this.ctx) {
        return;
    }
    this.initRumble();
    this.updateRumble(speed);

    interval = 500 / (speed * 0.5);
    if (interval < 60) {
        interval = 60;
    }

    now = getNow();
    if (now > this.nextChugTime) {
        this.playChug(speed, interval);
        this.nextChugTime = now + interval;
    }
};

var audio = new AudioManager();

var speed = 2;
var targetSpeed = 2;
var distance = 0;
var levelCompleted = false;
var MAX_DISTANCE = 100000; // 10 km (10,000 units = 1 km)
var NUM_WAGONS = 8;
var WAGON_WIDTH = 120;
var WAGON_GAP = 20;
var UNIT_SPACING = WAGON_WIDTH + WAGON_GAP;

var jumpY = 0;
var jumpVY = 0;
var trainGravity = 0.5;
var coalPieces = [];
var particles = [];
var clouds = [];
var mountains = [];
var trees = [];
var balloons = [];
var airplanes = [];
var tunnels = [];
var isKeyPressed = false;
var isButtonBoostPressed = false;
var isGamepadBoostActive = false;
var prevGamepadButtons = [];

function resize() {
    var width = getViewportWidth();
    var height = getViewportHeight();
    var changed = width !== canvas.width || height !== canvas.height;

    canvas.width = width;
    canvas.height = height;

    if (changed && (clouds.length || mountains.length || trees.length || balloons.length || airplanes.length)) {
        initEnvironment();
    }
}

window.addEventListener('resize', resize, false);
window.addEventListener('orientationchange', resize, false);
resize();

function getTrainX() {
    return canvas.width / 2 - 50;
}

function isBoostActive() {
    return isKeyPressed || isButtonBoostPressed || isGamepadBoostActive;
}

function enableAudioFromInteraction() {
    audio.init();
    audio.resume();
}

function beginBoost() {
    if (levelCompleted) {
        return;
    }
    enableAudioFromInteraction();
    if (!isBoostActive()) {
        audio.playWhistle();
        targetSpeed += 0.5;
    }
}

function getTerrainHeight(dist) {
    return Math.sin(dist * 0.002) * 50 + Math.sin(dist * 0.005) * 20;
}

function initEnvironment() {
    var cloudCount = lowSpecMode ? 5 : 8;
    var mountainCount = lowSpecMode ? 4 : 5;
    var treeCount = lowSpecMode ? 10 : 15;
    var balloonCount = lowSpecMode ? 2 : 3;
    var airplaneCount = lowSpecMode ? 1 : 2;
    var i;

    clouds = [];
    for (i = 0; i < cloudCount; i++) {
        clouds.push({
            x: Math.random() * canvas.width,
            y: Math.random() * (canvas.height * 0.4) + 20,
            speed: Math.random() * 0.5 + 0.1,
            size: Math.random() * 30 + 20
        });
    }

    mountains = [];
    for (i = 0; i < mountainCount; i++) {
        mountains.push({
            x: i * (canvas.width / 3) + Math.random() * 100,
            height: Math.random() * 150 + 100,
            width: Math.random() * 300 + 200,
            color: 'rgb(' +
                Math.floor(Math.random() * 20 + 100) + ', ' +
                Math.floor(Math.random() * 20 + 110) + ', ' +
                Math.floor(Math.random() * 20 + 120) + ')'
        });
    }

    trees = [];
    for (i = 0; i < treeCount; i++) {
        trees.push({
            x: i * (canvas.width / 10) + Math.random() * 50,
            y: canvas.height - 120,
            size: Math.random() * 20 + 30,
            hasCat: Math.random() < 0.3,
            catColor: ['#FFA500', '#333333', '#FFFFFF', '#888888'][Math.floor(Math.random() * 4)]
        });
    }

    balloons = [];
    for (i = 0; i < balloonCount; i++) {
        balloons.push({
            x: Math.random() * canvas.width,
            y: 100 + Math.random() * 150,
            size: 30 + Math.random() * 20,
            speed: 0.1 + Math.random() * 0.1,
            color: 'hsl(' + Math.floor(Math.random() * 360) + ', 70%, 60%)'
        });
    }

    airplanes = [];
    for (i = 0; i < airplaneCount; i++) {
        airplanes.push({
            x: Math.random() * canvas.width,
            y: 40 + Math.random() * 60,
            speed: 0.6 + Math.random() * 0.4
        });
    }

    tunnels = [
        { worldX: 20000, length: 4000, hasHonked: false },
        { worldX: 55000, length: 5000, hasHonked: false },
        { worldX: 85000, length: 4000, hasHonked: false }
    ];
}

initEnvironment();

function Coal(x, y) {
    this.x = x;
    this.y = y;
    this.vx = (Math.random() - 0.5) * 2 + 5;
    this.vy = -Math.random() * 10 - 5;
    this.gravity = 0.5;
    this.size = 10;
    this.reachedLocomotive = false;
}

Coal.prototype.update = function () {
    var trainX;
    var locoMidX;
    var locoWorldX;
    var locoTerrainY;
    var locoY;

    this.x += this.vx;
    this.y += this.vy;
    this.vy += this.gravity;

    trainX = getTrainX();
    locoMidX = trainX + 210;
    locoWorldX = distance + locoMidX;
    locoTerrainY = getTerrainHeight(locoWorldX);
    locoY = (canvas.height - 80) - locoTerrainY - jumpY;

    if (!this.reachedLocomotive &&
        this.x > locoMidX - 70 &&
        this.x < locoMidX + 70 &&
        this.y > locoY - 100 &&
        this.y < locoY + 20) {
        this.reachedLocomotive = true;
        targetSpeed += 0.5;
        audio.playHit();
        createSmoke(this.x, this.y);
        return false;
    }

    return this.y < canvas.height;
};

Coal.prototype.draw = function () {
    ctx.fillStyle = '#333';
    ctx.beginPath();
    ctx.arc(this.x, this.y, this.size, 0, Math.PI * 2, false);
    ctx.fill();
};

function createSmoke(x, y) {
    var smokeCount = lowSpecMode ? 3 : 5;
    var i;

    if (particles.length > maxParticles) {
        particles.splice(0, particles.length - maxParticles);
    }

    for (i = 0; i < smokeCount; i++) {
        particles.push({
            x: x,
            y: y,
            vx: (Math.random() - 0.5) * 2,
            vy: -Math.random() * 3 - 1,
            life: 1.0,
            size: Math.random() * 15 + 5
        });
    }
}

function drawGuy(ctx, x, y, speed) {
    ctx.save();
    // Guy's head
    ctx.fillStyle = '#FFCCBC'; // Skin tone
    ctx.beginPath();
    ctx.arc(x + 25, y - 17, 8, 0, Math.PI * 2);
    ctx.fill();

    // Eyes
    ctx.fillStyle = 'black';
    ctx.beginPath(); ctx.arc(x + 22, y - 19, 1.5, 0, Math.PI * 2); ctx.fill();
    ctx.beginPath(); ctx.arc(x + 28, y - 19, 1.5, 0, Math.PI * 2); ctx.fill();

    // Hands (waving when fast)
    if (speed > 4) {
        ctx.strokeStyle = '#FFCCBC';
        ctx.lineWidth = 3;
        var wave = Math.sin(getNow() / 50) * 8;
        ctx.beginPath();
        ctx.moveTo(x + 18, y - 12);
        ctx.lineTo(x + 12, y - 20 + wave);
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(x + 32, y - 12);
        ctx.lineTo(x + 38, y - 20 - wave);
        ctx.stroke();
    }

    // Mouth
    ctx.beginPath();
    ctx.strokeStyle = 'black';
    ctx.lineWidth = 1;
    var mouthOpen = Math.min(5, speed / 4);
    if (speed > 5) {
        ctx.fillStyle = 'black';
        drawEllipsePath(ctx, x + 25, y - 12, 3, mouthOpen);
        ctx.fill();
    } else {
        ctx.arc(x + 25, y - 12, mouthOpen, 0, Math.PI, false);
        ctx.stroke();
    }

    // Scream text
    if (speed > 4) {
        ctx.fillStyle = '#FFEB3B'; 
        ctx.strokeStyle = '#333';
        ctx.lineWidth = 3;
        ctx.textAlign = 'center';
        ctx.font = 'bold ' + Math.floor(16 + speed * 2) + 'px Arial';
        var text = "WOOOHOOO!!!";
        var textX = x + 25;
        var textY = y - 60 - (Math.abs(Math.sin(getNow() / 100)) * 10);
        
        ctx.strokeText(text, textX, textY);
        ctx.fillText(text, textX, textY);
    }
    ctx.restore();
}

function drawCat(ctx, x, y, color) {
    ctx.save();
    ctx.translate(x, y);
    ctx.fillStyle = color;
    
    // Body
    drawEllipsePath(ctx, 0, 0, 8, 5);
    ctx.fill();
    
    // Head
    ctx.beginPath();
    ctx.arc(6, -4, 5, 0, Math.PI * 2);
    ctx.fill();
    
    // Ears
    ctx.beginPath();
    ctx.moveTo(3, -7); ctx.lineTo(5, -12); ctx.lineTo(8, -8);
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(8, -7); ctx.lineTo(10, -12); ctx.lineTo(12, -8);
    ctx.fill();
    
    // Tail
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(-6, 0);
    ctx.quadraticCurveTo(-12, -10, -8, -15);
    ctx.stroke();
    
    ctx.restore();
}

function drawBalloon(ctx, x, y, size, color) {
    ctx.save();
    ctx.translate(x, y);
    
    // Ropes
    ctx.strokeStyle = '#555';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(-10, size);
    ctx.lineTo(-5, size + 20);
    ctx.moveTo(10, size);
    ctx.lineTo(5, size + 20);
    ctx.stroke();
    
    // Basket
    ctx.fillStyle = '#795548';
    ctx.fillRect(-8, size + 20, 16, 12);
    
    // Balloon
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(0, 0, size, 0, Math.PI * 2);
    ctx.fill();
    
    // Stripes
    ctx.fillStyle = 'rgba(255, 255, 255, 0.3)';
    drawEllipsePath(ctx, 0, 0, size * 0.4, size);
    ctx.fill();
    
    ctx.restore();
}

function drawAirplane(ctx, x, y) {
    ctx.save();
    ctx.translate(x, y);
    
    // Body
    ctx.fillStyle = '#ECEFF1';
    drawEllipsePath(ctx, 0, 0, 30, 8);
    ctx.fill();
    
    // Wings
    ctx.fillStyle = '#CFD8DC';
    ctx.beginPath();
    ctx.moveTo(-5, 0);
    ctx.lineTo(10, -20);
    ctx.lineTo(20, -20);
    ctx.lineTo(5, 0);
    ctx.fill();
    
    ctx.beginPath();
    ctx.moveTo(-5, 0);
    ctx.lineTo(10, 15);
    ctx.lineTo(20, 15);
    ctx.lineTo(5, 0);
    ctx.fill();
    
    // Tail
    ctx.beginPath();
    ctx.moveTo(-25, 0);
    ctx.lineTo(-35, -12);
    ctx.lineTo(-28, -12);
    ctx.lineTo(-20, 0);
    ctx.fill();
    
    ctx.restore();
}

function drawTunnelBack(ctx) {
    for (var tunnelIndex = 0; tunnelIndex < tunnels.length; tunnelIndex++) {
        var t = tunnels[tunnelIndex];
        var tunnelStartX = t.worldX - distance;
        var tunnelEndX = tunnelStartX + t.length;
        
        if (tunnelEndX > 0 && tunnelStartX < canvas.width) {
            ctx.fillStyle = '#1a1a1a';
            ctx.beginPath();
            // Bottom edge (following terrain)
            for (var x = Math.max(0, tunnelStartX); x <= Math.min(canvas.width, tunnelEndX); x += terrainSampleStep * 2) {
                var worldX = distance + x;
                var terrainY = getTerrainHeight(worldX);
                var ty = (canvas.height - 70) - terrainY;
                if (x === Math.max(0, tunnelStartX)) ctx.moveTo(x, ty);
                else ctx.lineTo(x, ty);
            }
            // Top edge (following terrain + height)
            for (var topX = Math.min(canvas.width, tunnelEndX); topX >= Math.max(0, tunnelStartX); topX -= terrainSampleStep * 2) {
                var topWorldX = distance + topX;
                var topTerrainY = getTerrainHeight(topWorldX);
                var topY = (canvas.height - 70) - topTerrainY - 200;
                ctx.lineTo(topX, topY);
            }
            ctx.closePath();
            ctx.fill();
        }
    }
}


function drawWagon(ctx, midX, y, angle, color, hasCoal) {
    ctx.save();
    ctx.translate(midX, y);
    ctx.rotate(angle);
    
    // Wagon body
    ctx.fillStyle = color;
    ctx.fillRect(-60, -60, 120, 60);
    // Wheels
    ctx.fillStyle = '#222';
    ctx.beginPath(); ctx.arc(-30, 0, 15, 0, Math.PI * 2); ctx.fill();
    ctx.beginPath(); ctx.arc(30, 0, 15, 0, Math.PI * 2); ctx.fill();
    
    // Coal in wagon
    if (hasCoal) {
        ctx.fillStyle = '#333';
        ctx.beginPath();
        ctx.arc(-20, -60, 15, 0, Math.PI * 2); ctx.fill();
        ctx.arc(0, -65, 18, 0, Math.PI * 2); ctx.fill();
        ctx.arc(25, -60, 15, 0, Math.PI * 2); ctx.fill();
    }
    ctx.restore();
}

function drawTrain() {
    var x = getTrainX();
    var baseGroundY = canvas.height - 70;
    var trackY = baseGroundY - 10;

    var wagonPositions = [];

    // Calculate all wagon positions first
    for (var i = 0; i < NUM_WAGONS; i++) {
        var midX = x + 60 - i * UNIT_SPACING;
        var worldX = distance + midX;
        var terrainY = getTerrainHeight(worldX);
        var y = trackY - terrainY - jumpY;
        var angle = Math.atan2(-(getTerrainHeight(worldX + 1) - terrainY), 1);
        wagonPositions.push({
            midX: midX,
            y: y,
            angle: angle
        });
    }

    // --- Locomotive ---
    var locoMidX = x + 210;
    var locoWorldX = distance + locoMidX;
    var locoTerrainY = getTerrainHeight(locoWorldX);
    var locoY = trackY - locoTerrainY - jumpY;
    var locoAngle = Math.atan2(-(getTerrainHeight(locoWorldX + 1) - locoTerrainY), 1);

    // Draw connections
    ctx.strokeStyle = '#777';
    ctx.lineWidth = 10;
    ctx.beginPath();
    // Connection between first wagon and locomotive
    ctx.moveTo(wagonPositions[0].midX + 60, wagonPositions[0].y - 20);
    ctx.lineTo(locoMidX - 70, locoY - 20);
    // Connections between wagons
    for (var i = 0; i < NUM_WAGONS - 1; i++) {
        ctx.moveTo(wagonPositions[i+1].midX + 60, wagonPositions[i+1].y - 20);
        ctx.lineTo(wagonPositions[i].midX - 60, wagonPositions[i].y - 20);
    }
    ctx.stroke();

    // Draw wagons
    var colors = ['#5D4037', '#D32F2F', '#1976D2', '#388E3C', '#FBC02D', '#7B1FA2', '#E64A19', '#455A64'];
    for (var i = 0; i < NUM_WAGONS; i++) {
        var color = colors[i % colors.length];
        drawWagon(ctx, wagonPositions[i].midX, wagonPositions[i].y, wagonPositions[i].angle, color, true);
    }

    ctx.save();
    ctx.translate(locoMidX, locoY);
    ctx.rotate(locoAngle);

    // Locomotive body
    ctx.fillStyle = '#D32F2F'; // Red
    ctx.fillRect(-70, -80, 140, 80); // Main body
    
    // Cabin
    ctx.fillStyle = '#B71C1C';
    ctx.fillRect(-70, -120, 50, 50); 
    
    // Funnel
    ctx.fillStyle = '#333';
    ctx.fillRect(20, -110, 30, 40); 
    
    // Windows
    ctx.fillStyle = '#81D4FA';
    ctx.fillRect(-60, -110, 30, 25);

    drawGuy(ctx, -70, -80, speed);

    // Wheels
    ctx.fillStyle = '#222';
    ctx.beginPath(); ctx.arc(-40, 0, 20, 0, Math.PI * 2); ctx.fill();
    ctx.beginPath(); ctx.arc(0, 0, 20, 0, Math.PI * 2); ctx.fill();
    ctx.beginPath(); ctx.arc(40, 0, 20, 0, Math.PI * 2); ctx.fill();

    ctx.restore();
    
    // Smoke from funnel (calculated with absolute position)
    if (Math.random() < speed / 20) {
        var smokeRelX = 35;
        var smokeRelY = -110;
        var cos = Math.cos(locoAngle);
        var sin = Math.sin(locoAngle);
        var absX = locoMidX + smokeRelX * cos - smokeRelY * sin;
        var absY = locoY + smokeRelX * sin + smokeRelY * cos;
        createSmoke(absX, absY);
    }
}

function drawBackground() {
    var baseGroundY = canvas.height - 70;
    var trackOffset = -10;
    var trackY = baseGroundY + trackOffset;

    // Ground with Hills
    ctx.fillStyle = '#4CAF50';
    ctx.beginPath();
    ctx.moveTo(0, canvas.height);
    for (var x = 0; x <= canvas.width; x += terrainSampleStep) {
        var worldX = distance + x;
        var terrainY = getTerrainHeight(worldX);
        ctx.lineTo(x, baseGroundY - terrainY);
    }
    ctx.lineTo(canvas.width, canvas.height);
    ctx.fill();
    
    // Tracks with Hills
    ctx.strokeStyle = '#795548';
    ctx.lineWidth = 4;
    ctx.beginPath();
    for (var trackX = 0; trackX <= canvas.width; trackX += terrainSampleStep) {
        var trackWorldX = distance + trackX;
        var trackTerrainY = getTerrainHeight(trackWorldX);
        ctx.lineTo(trackX, trackY - trackTerrainY);
    }
    ctx.stroke();
    
    // Mountains
    for (var mountainIndex = 0; mountainIndex < mountains.length; mountainIndex++) {
        var mtn = mountains[mountainIndex];
        var mtnX = (mtn.x - distance * 0.3) % (canvas.width + mtn.width);
        if (mtnX < -mtn.width) mtnX += (canvas.width + mtn.width);

        // Berge bleiben auf dem Basis-Niveau
        ctx.fillStyle = mtn.color;
        ctx.beginPath();
        ctx.moveTo(mtnX, baseGroundY);
        ctx.lineTo(mtnX + mtn.width / 2, baseGroundY - mtn.height);
        ctx.lineTo(mtnX + mtn.width, baseGroundY);
        ctx.fill();

        // Snow cap
        ctx.fillStyle = 'rgba(255, 255, 255, 0.8)';
        ctx.beginPath();
        ctx.moveTo(mtnX + mtn.width * 0.4, baseGroundY - mtn.height * 0.8);
        ctx.lineTo(mtnX + mtn.width / 2, baseGroundY - mtn.height);
        ctx.lineTo(mtnX + mtn.width * 0.6, baseGroundY - mtn.height * 0.8);
        ctx.fill();
    }

    // Sleeper synchronization with Hills
    var sleeperSpacing = 60;
    var sleeperOffset = distance % sleeperSpacing;
    for (var x = -sleeperSpacing; x < canvas.width + sleeperSpacing; x += sleeperSpacing) {
        var drawX = x - sleeperOffset;
        var worldX = distance + drawX;
        var terrainY = getTerrainHeight(worldX);
        var sy = trackY - terrainY;

        ctx.save();
        ctx.translate(drawX, sy);
        // Angle of the hill
        var angle = Math.atan2(-(getTerrainHeight(worldX + 1) - terrainY), 1);
        ctx.rotate(angle);
        ctx.fillStyle = '#A1887F';
        ctx.fillRect(-7, 0, 15, 20);
        ctx.restore();
    }

    // Clouds
    ctx.fillStyle = 'white';
    for (var cloudIndex = 0; cloudIndex < clouds.length; cloudIndex++) {
        var cloud = clouds[cloudIndex];
        var cloudX = (cloud.x - distance * cloud.speed) % (canvas.width + 200);
        if (cloudX < -100) cloudX += (canvas.width + 200);
        
        ctx.beginPath();
        ctx.arc(cloudX, cloud.y, cloud.size, 0, Math.PI * 2);
        ctx.arc(cloudX + cloud.size * 0.6, cloud.y - cloud.size * 0.3, cloud.size * 0.8, 0, Math.PI * 2);
        ctx.arc(cloudX + cloud.size * 1.2, cloud.y, cloud.size * 0.7, 0, Math.PI * 2);
        ctx.fill();
    }

    // Hot Air Balloons
    for (var balloonIndex = 0; balloonIndex < balloons.length; balloonIndex++) {
        var balloon = balloons[balloonIndex];
        var bx = (balloon.x - distance * balloon.speed) % (canvas.width + 400);
        if (bx < -200) bx += (canvas.width + 400);
        // Add a slight bobbing effect
        var by = balloon.y + Math.sin(getNow() / 1000 + balloon.x) * 10;
        drawBalloon(ctx, bx, by, balloon.size, balloon.color);
    }

    // Airplanes
    for (var airplaneIndex = 0; airplaneIndex < airplanes.length; airplaneIndex++) {
        var plane = airplanes[airplaneIndex];
        var px = (plane.x - distance * plane.speed) % (canvas.width + 400);
        if (px < -200) px += (canvas.width + 400);
        drawAirplane(ctx, px, plane.y);
    }

    // Trees on Hills
    for (var treeIndex = 0; treeIndex < trees.length; treeIndex++) {
        var tree = trees[treeIndex];
        var treeX = (tree.x - distance) % (canvas.width + 200);
        if (treeX < -100) treeX += (canvas.width + 200);
        
        var worldX = distance + treeX + 20;
        var terrainY = getTerrainHeight(worldX);
        var ty = baseGroundY - terrainY;

        ctx.fillStyle = '#3E2723';
        ctx.fillRect(treeX + 15, ty - 50, 10, 50);
        ctx.fillStyle = '#2E7D32';
        ctx.beginPath();
        ctx.moveTo(treeX - 10, ty - 40);
        ctx.lineTo(treeX + 20, ty - 90);
        ctx.lineTo(treeX + 50, ty - 40);
        ctx.fill();

        if (tree.hasCat) {
            drawCat(ctx, treeX + 20, ty - 70, tree.catColor);
        }
    }

    drawTunnelBack(ctx);
}

function handleGamepad() {
    var getGamepads = navigator.getGamepads || navigator.webkitGetGamepads;
    var gamepads = getGamepads ? getGamepads.call(navigator) : [];
    var currentBoostActive = false;
    var i;
    var b;
    var gp;
    var button;
    var wasPressed;

    for (i = 0; i < gamepads.length; i++) {
        gp = gamepads[i];
        if (!gp) {
            continue;
        }

        if (!prevGamepadButtons[i]) {
            prevGamepadButtons[i] = [];
        }

        for (b = 0; b < gp.buttons.length; b++) {
            button = gp.buttons[b];
            wasPressed = prevGamepadButtons[i][b];

            if (button.pressed) {
                if (!wasPressed) {
                    enableAudioFromInteraction();
                    if (!isBoostActive() && !currentBoostActive) {
                        audio.playWhistle();
                        targetSpeed += 0.5;
                    }
                    if (b === 0) {
                        throwCoalFromWagon(0);
                    }
                    if (b === 1 || b === 2) {
                        startJump();
                    }
                }
                currentBoostActive = true;
            }
            prevGamepadButtons[i][b] = button.pressed;
        }
    }

    isGamepadBoostActive = currentBoostActive;
}

function startJump() {
    if (jumpY === 0) {
        jumpVY = 12;
        audio.playJump();
    }
}

function throwCoalFromWagon(wagonIndex) {
    var x;
    var wagonMidX;
    var worldX;
    var wagonY;

    if (typeof wagonIndex === 'undefined') {
        wagonIndex = 0;
    }

    x = getTrainX();
    wagonMidX = x + 60 - wagonIndex * UNIT_SPACING;
    worldX = distance + wagonMidX;
    wagonY = (canvas.height - 80) - getTerrainHeight(worldX) - jumpY;

    coalPieces.push(new Coal(wagonMidX, wagonY - 30));
    audio.playThrow();
}

function findTouchedWagon(localX, localY) {
    var x = getTrainX();
    var i;
    var wagonMidX;
    var worldX;
    var wagonY;

    for (i = 0; i < NUM_WAGONS; i++) {
        wagonMidX = x + 60 - i * UNIT_SPACING;
        worldX = distance + wagonMidX;
        wagonY = (canvas.height - 80) - getTerrainHeight(worldX) - jumpY;

        if (localX > wagonMidX - 60 &&
            localX < wagonMidX + 60 &&
            localY > wagonY - 60 &&
            localY < wagonY + 20) {
            return i;
        }
    }

    return -1;
}

function handleCanvasPress(clientX, clientY) {
    var rect;
    var localX;
    var localY;
    var wagonIndex;

    if (levelCompleted) {
        return false;
    }

    enableAudioFromInteraction();
    rect = canvas.getBoundingClientRect();
    localX = clientX - rect.left;
    localY = clientY - rect.top;
    wagonIndex = findTouchedWagon(localX, localY);

    if (wagonIndex >= 0) {
        throwCoalFromWagon(wagonIndex);
        return true;
    }

    return false;
}

function isJumpKey(event) {
    var keyCode = event.keyCode || event.which;
    return keyCode === 38 || event.code === 'ArrowUp' || event.key === 'ArrowUp';
}

function shouldPreventKeyScroll(event) {
    var keyCode = event.keyCode || event.which;
    return keyCode === 32 || keyCode === 38 || keyCode === 40;
}

function bindHoldButton(button, onStart, onEnd) {
    if (!button) {
        return;
    }

    button.addEventListener('touchstart', function (event) {
        markTouchInteraction();
        preventDefault(event);
        onStart();
    }, false);
    button.addEventListener('touchend', function (event) {
        markTouchInteraction();
        preventDefault(event);
        onEnd();
    }, false);
    button.addEventListener('touchcancel', function (event) {
        preventDefault(event);
        onEnd();
    }, false);
    button.addEventListener('mousedown', function (event) {
        if (shouldIgnoreMouseEvent()) {
            return;
        }
        preventDefault(event);
        onStart();
    }, false);
    button.addEventListener('mouseup', function (event) {
        if (shouldIgnoreMouseEvent()) {
            return;
        }
        preventDefault(event);
        onEnd();
    }, false);
    button.addEventListener('mouseleave', function () {
        onEnd();
    }, false);
}

function bindTapButton(button, handler) {
    if (!button) {
        return;
    }

    button.addEventListener('touchstart', function (event) {
        markTouchInteraction();
        preventDefault(event);
        handler();
    }, false);
    button.addEventListener('mousedown', function (event) {
        if (shouldIgnoreMouseEvent()) {
            return;
        }
        preventDefault(event);
        handler();
    }, false);
}

function update() {
    var deceleration;
    var lerpFactor;
    var locoMidX_h;
    var locoWorldX_h;
    var tunnelIndex;
    var tunnel;
    var coalIndex;
    var coal;
    var particleIndex;
    var particle;

    if (!levelCompleted) {
        handleGamepad();
    }
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    
    if (jumpY > 0 || jumpVY !== 0) {
        jumpY += jumpVY;
        jumpVY -= trainGravity;
        if (jumpY <= 0) {
            jumpY = 0;
            jumpVY = 0;
        }
    }
    
    if (!levelCompleted && isBoostActive()) {
        targetSpeed += 0.05;
        if (targetSpeed > 25) {
            targetSpeed = 25;
        }
    }

    deceleration = isBoostActive() ? 0.005 : 0.1;
    if (targetSpeed > 2 && !levelCompleted) {
        targetSpeed -= deceleration;
        if (targetSpeed < 2) {
            targetSpeed = 2;
        }
    }
    
    if (levelCompleted) {
        targetSpeed = 0;
        speed *= 0.98;
        if (speed < 0.1) {
            speed = 0;
        }
    }

    lerpFactor = isBoostActive() ? 0.15 : 0.1;
    speed += (targetSpeed - speed) * lerpFactor;
    distance += speed;

    if (!levelCompleted && distance >= MAX_DISTANCE) {
        levelCompleted = true;
        levelCompleteUI.style.display = 'block';
    }
    
    audio.updateChug(speed);

    setText(speedText, 'Speed: ' + Math.round(speed * 10));
    setText(distanceText, 'Distance: ' + (distance / 10000).toFixed(1) + ' km');

    drawBackground();
    drawTrain();

    locoMidX_h = getTrainX() + 210;
    locoWorldX_h = distance + locoMidX_h;
    for (tunnelIndex = 0; tunnelIndex < tunnels.length; tunnelIndex++) {
        tunnel = tunnels[tunnelIndex];
        if (!tunnel.hasHonked && locoWorldX_h > tunnel.worldX && locoWorldX_h < tunnel.worldX + tunnel.length) {
            audio.playHonk();
            tunnel.hasHonked = true;
        }
    }

    for (coalIndex = coalPieces.length - 1; coalIndex >= 0; coalIndex--) {
        coal = coalPieces[coalIndex];
        if (coal.update()) {
            coal.draw();
        } else {
            coalPieces.splice(coalIndex, 1);
        }
    }

    for (particleIndex = particles.length - 1; particleIndex >= 0; particleIndex--) {
        particle = particles[particleIndex];
        particle.x -= speed * 0.5;
        particle.x += particle.vx;
        particle.y += particle.vy;
        particle.life -= 0.02;
        ctx.fillStyle = 'rgba(150, 150, 150, ' + particle.life + ')';
        ctx.beginPath();
        ctx.arc(particle.x, particle.y, particle.size * (1 + (1 - particle.life)), 0, Math.PI * 2, false);
        ctx.fill();
        if (particle.life <= 0) {
            particles.splice(particleIndex, 1);
        }
    }

    requestFrame(update);
}

canvas.addEventListener('mousedown', function (event) {
    if (shouldIgnoreMouseEvent()) {
        return;
    }
    handleCanvasPress(event.clientX, event.clientY);
}, false);

canvas.addEventListener('touchstart', function (event) {
    var touch = event.changedTouches && event.changedTouches[0];
    markTouchInteraction();
    preventDefault(event);
    if (touch) {
        handleCanvasPress(touch.clientX, touch.clientY);
    }
}, false);

window.addEventListener('keydown', function (event) {
    if (levelCompleted) {
        return;
    }

    if (!isKeyPressed) {
        beginBoost();
    }
    if (isJumpKey(event)) {
        enableAudioFromInteraction();
        startJump();
    }

    isKeyPressed = true;
    if (shouldPreventKeyScroll(event)) {
        preventDefault(event);
    }
}, false);

window.addEventListener('keyup', function () {
    isKeyPressed = false;
}, false);

window.addEventListener('mouseup', function () {
    isButtonBoostPressed = false;
}, false);

document.addEventListener('touchmove', function (event) {
    preventDefault(event);
}, false);

bindHoldButton(boostButton, function () {
    beginBoost();
    isButtonBoostPressed = true;
}, function () {
    isButtonBoostPressed = false;
});

bindTapButton(jumpButton, function () {
    if (levelCompleted) {
        return;
    }
    enableAudioFromInteraction();
    startJump();
});

bindTapButton(throwButton, function () {
    if (levelCompleted) {
        return;
    }
    enableAudioFromInteraction();
    throwCoalFromWagon(0);
});

update();
