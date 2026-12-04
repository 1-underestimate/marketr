/* points.js: coloured points on a WebGL canvas, drawn two ways from the same
   data. As a dot matrix: every point is a cell of a grid with a disc in it,
   and a wave lets the discs appear and then swell until the cells are full.
   As particles: every point leaves its place in one picture, strays, and
   lands on its place in another. Exposes Site.Points and Site.sample. */
(function () {
  'use strict';
  var S = window.Site;

  var VERT = [
    'attribute vec2 aFrom; attribute vec2 aTo; attribute vec3 aCol0; attribute vec3 aCol1; attribute vec4 aRnd;',
    'uniform float uMode; uniform float uT; uniform float uSize; uniform float uScatter; uniform float uTime;',
    'uniform float uWave; uniform float uGround; uniform vec4 uLens; uniform vec2 uScale; uniform float uRatio; uniform float uSeed; uniform vec4 uSweep;',
    'varying vec3 vCol; varying float vRho; varying float vGround; varying float vAlpha;',
    'void main() {',
    '  vec2 p; float size = uSize;',
    '  if (uMode < .5) {',
    /*   particles: each one starts a little later than the one to its left, and all take the same time */
    '    float t = clamp((uT - aRnd.x * uSweep.z) / uSweep.w, 0., 1.);',
    '    float e = t * t * t * (t * (t * 6. - 15.) + 10.);',
    '    float mid = sin(3.14159265 * e);',
    /*   neighbours stray the same way (a slow field over the picture), each as far as its own luck: streams, not noise */
    '    vec2 q = aFrom * vec2(5., 3.2);',
    '    float field = sin(q.x * 1.3 + q.y * .7 + uSeed) * 1.9 + cos(q.y * 1.7 - q.x * .5 + uSeed * 1.3) * 1.6;',
    /*   it lifts off with the flock (the picture bends but can be read), and only then goes its own way */
    '    float loose = mid * mid * mid;',
    '    float ang = field + e * 2.2 + uTime * .12 + (aRnd.y - .5) * 5. * loose;',
    '    p = mix(aFrom, aTo, e);',
    '    p += vec2(cos(ang), sin(ang) * uRatio) * uScatter * (mid * .5 + loose * aRnd.z * 1.5);',
    /*   some of them glow orange on the way */
    '    vCol = mix(mix(aCol0, aCol1, e), vec3(.976, .451, .086), loose * .5 * step(.72, aRnd.w));',
    '    vRho = mix(.8, .44, smoothstep(.25, .8, mid));',
    /*   only the band in flight is drawn: ahead of it and behind it the photographs themselves show (landing.js cuts them to the same lines) */
    '    float k0 = aFrom.x * uSweep.x + aFrom.y * uSweep.y;',
    '    vGround = 0.; vAlpha = 1. - smoothstep(.012, .04, max(k0 - uT / uSweep.z, (uT - uSweep.w) / uSweep.z - .1 - k0));',
    '    size = uSize * (1. + loose * (aRnd.z * 1.6 - .4));',
    '  } else {',
    /*   the dot matrix: first front, a dot pops into its cell; second front, it swells until the cell is full */
    '    p = aFrom;',
    '    float g1 = clamp((uWave - aRnd.x) / .09, 0., 1.);',
    '    float g2 = clamp((uWave - aRnd.x - .42) / .28, 0., 1.);',
    '    float pop = g1 * (1. + (1. - g1) * 1.7);',
    '    float rho = .3 * pop + .5 * g2 * g2 * (3. - 2. * g2);',
    /*   the lens: under the pointer the picture is a dot matrix again */
    '    float d = distance(vec2(p.x, p.y / uRatio), vec2(uLens.x, uLens.y / uRatio));',
    '    float f = (1. - smoothstep(uLens.z * .45, uLens.z, d)) * uLens.w;',
    '    vRho = mix(rho, .31 + .1 * (1. - f) + .03 * sin(uTime * 3. + aRnd.y * 6.28), f);',
    '    vGround = max(uGround, f);',
    '    vAlpha = uLens.w > 0. && uGround < .5 ? f : 1.;',
    '    vCol = aCol0;',
    '  }',
    '  gl_Position = vec4((p.x - .5) * 2. * uScale.x, (.5 - p.y) * 2. * uScale.y, 0., 1.);',
    '  gl_PointSize = vAlpha < .004 ? 0. : size;',
    '}'
  ].join('\n');
  var FRAG = [
    'precision mediump float;',
    'uniform vec3 uInk; uniform float uAlpha;',
    'varying vec3 vCol; varying float vRho; varying float vGround; varying float vAlpha;',
    'void main() {',
    '  float r = length(gl_PointCoord - .5);',
    '  float disc = 1. - smoothstep(vRho - .07, vRho, r);',
    '  float a = (disc + vGround * (1. - disc)) * vAlpha * uAlpha;',
    '  vec3 col = mix(uInk, vCol, disc);',
    '  if (a < .004) discard;',
    '  gl_FragColor = vec4(col * a, a);',
    '}'
  ].join('\n');

  function Points(canvas) {
    var gl = null;
    try { gl = canvas.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: 'low-power' }); } catch (e) { gl = null; }
    if (!gl) return null;
    function shader(type, src) {
      var s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) || 'shader');
      return s;
    }
    var prog;
    try {
      prog = gl.createProgram();
      gl.attachShader(prog, shader(gl.VERTEX_SHADER, VERT));
      gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, FRAG));
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog) || 'link');
    } catch (err) { if (window.console) console.error(err); return null; }
    gl.useProgram(prog);
    var ATTR = { aFrom: 2, aTo: 2, aCol0: 3, aCol1: 3, aRnd: 4 }, buf = {}, loc = {}, uni = {};
    Object.keys(ATTR).forEach(function (name) { buf[name] = gl.createBuffer(); loc[name] = gl.getAttribLocation(prog, name); });
    ['uMode', 'uT', 'uSize', 'uScatter', 'uTime', 'uWave', 'uGround', 'uLens', 'uScale', 'uRatio', 'uSeed', 'uSweep', 'uInk', 'uAlpha'].forEach(function (name) { uni[name] = gl.getUniformLocation(prog, name); });
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.clearColor(0, 0, 0, 0);
    var self = { ok: true, count: 0, data: null, dpr: 1 };
    canvas.addEventListener('webglcontextlost', function (e) { e.preventDefault(); self.ok = false; });
    /* data: { from, to, col0, col1, rnd } as Float32Arrays, n points each. */
    self.set = function (data) {
      if (!self.ok || self.data === data) return;
      self.data = data; self.count = data.from.length / 2;
      Object.keys(ATTR).forEach(function (name) {
        var key = name.charAt(1).toLowerCase() + name.slice(2);
        gl.bindBuffer(gl.ARRAY_BUFFER, buf[name]);
        gl.bufferData(gl.ARRAY_BUFFER, data[key], gl.STATIC_DRAW);
        gl.enableVertexAttribArray(loc[name]);
        gl.vertexAttribPointer(loc[name], ATTR[name], gl.FLOAT, false, 0, 0);
      });
    };
    /* The canvas takes the size its box has on screen. */
    self.fit = function () {
      var dpr = Math.min(window.devicePixelRatio || 1, 2), w = Math.max(2, Math.round(canvas.clientWidth * dpr)), h = Math.max(2, Math.round(canvas.clientHeight * dpr));
      self.dpr = dpr;
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      if (self.ok) gl.viewport(0, 0, w, h);
    };
    self.clear = function () { if (self.ok) gl.clear(gl.COLOR_BUFFER_BIT); };
    /* u: mode 0 particles (t, scatter, seed, sweep [how a particle's turn depends on x, on y; the share of t before the last one
       starts; the share one flight takes]) or 1 dots (wave, ground, lens [x, y, radius, strength]);
       size: a cell's width in CSS px; scale: the picture's share of the canvas [x, y]; ratio: its width / height. */
    self.draw = function (u) {
      if (!self.ok || !self.count) return;
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.uniform1f(uni.uMode, u.mode || 0);
      gl.uniform1f(uni.uT, u.t || 0);
      gl.uniform1f(uni.uSize, (u.size || 4) * self.dpr);
      gl.uniform1f(uni.uScatter, u.scatter == null ? .1 : u.scatter);
      gl.uniform1f(uni.uTime, u.time || 0);
      gl.uniform1f(uni.uWave, u.wave == null ? 2 : u.wave);
      gl.uniform1f(uni.uGround, u.ground || 0);
      var l = u.lens || [0, 0, .1, 0];
      gl.uniform4f(uni.uLens, l[0], l[1], l[2], l[3]);
      gl.uniform2f(uni.uScale, u.scale[0], u.scale[1]);
      gl.uniform1f(uni.uRatio, u.ratio || 1.6);
      gl.uniform1f(uni.uSeed, u.seed || 0);
      var sw = u.sweep || [.84, .06, .74, .26];
      gl.uniform4f(uni.uSweep, sw[0], sw[1], sw[2], sw[3]);
      var ink = u.ink || [.08, .04, .02];
      gl.uniform3f(uni.uInk, ink[0], ink[1], ink[2]);
      gl.uniform1f(uni.uAlpha, u.alpha == null ? 1 : u.alpha);
      gl.drawArrays(gl.POINTS, 0, self.count);
    };
    return self;
  }

  /* The colours of a picture on a grid of cols x rows: done(Uint8ClampedArray rgba) or done(null).
     src is a data: address (SHOTS.samples), so the pixels may be read wherever the page is opened from. */
  function sample(src, cols, rows, done) {
    var img = new Image();
    img.onload = function () {
      try {
        var c = document.createElement('canvas');
        c.width = cols; c.height = rows;
        var x = c.getContext('2d', { willReadFrequently: true });
        x.imageSmoothingQuality = 'high';
        x.drawImage(img, 0, 0, cols, rows);
        done(x.getImageData(0, 0, cols, rows).data);
      } catch (e) { done(null); }
    };
    img.onerror = function () { done(null); };
    img.src = src;
  }

  /* Two pictures (rgba on the same grid of cols x rows) as one set of particles: each leaves its
     place in the first and lands on the same place in the second. kx and ky say how a particle's
     turn depends on where it is (the same numbers go to draw() as `sweep`). */
  function morph(a, b, cols, rows, kx, ky, seed) {
    var n = cols * rows, s = seed || 7;
    function r() { s = (s * 16807) % 2147483647; return s / 2147483647; }
    var d = { from: new Float32Array(n * 2), to: new Float32Array(n * 2), col0: new Float32Array(n * 3), col1: new Float32Array(n * 3), rnd: new Float32Array(n * 4) };
    for (var i = 0; i < n; i++) {
      var x = (i % cols + .5) / cols, y = (Math.floor(i / cols) + .5) / rows;
      d.from[i * 2] = d.to[i * 2] = x; d.from[i * 2 + 1] = d.to[i * 2 + 1] = y;
      for (var k = 0; k < 3; k++) { d.col0[i * 3 + k] = a[i * 4 + k] / 255; d.col1[i * 3 + k] = b[i * 4 + k] / 255; }
      d.rnd[i * 4] = x * kx + y * ky + r() * .1; d.rnd[i * 4 + 1] = r(); d.rnd[i * 4 + 2] = r(); d.rnd[i * 4 + 3] = r();
    }
    return d;
  }

  S.Points = Points;
  S.morph = morph;
  S.sample = sample;
})();
