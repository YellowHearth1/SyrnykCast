// Sharper enlargement of a recording on the viewer's own graphics card (requirement В-734). A
// recording kept at 480p to save space is drawn at the size of the screen in two passes: an
// edge-aware enlargement, then a light sharpening. It looks cleaner than the browser's plain
// stretching, but it adds no real detail: what the recording does not hold cannot appear, and the
// player says so. Without WebGL 2, on a weak device, or when the picture is not being enlarged,
// the browser's own scaling stays.
//
// The approach follows AMD FidelityFX Super Resolution 1, https://github.com/GPUOpen-Effects/FidelityFX-FSR
// (MIT, ffx-fsr/ffx_fsr1.h v1.20210629): EASU (Edge Adaptive Spatial Upsampling) — twelve
// samples, the direction and strength of the local edge, an approximated Lanczos 2 kernel
// stretched along the edge, and a clamp to the nearest four samples against ringing — and RCAS
// (Robust Contrast Adaptive Sharpening) — a five-sample cross whose sharpening is limited so it
// never clips. The shaders below are written anew in GLSL ES 3.0 for WebGL 2, with the reference's
// constants; the original notice:
//
//   Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
//
//   Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//   and associated documentation files (the "Software"), to deal in the Software without
//   restriction, including without limitation the rights to use, copy, modify, merge, publish,
//   distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//   Software is furnished to do so, subject to the following conditions:
//
//   The above copyright notice and this permission notice shall be included in all copies or
//   substantial portions of the Software.
//
//   THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//   BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//   NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//   DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//   OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

const VERTEX = `#version 300 es
in vec2 corner;
void main() { gl_Position = vec4(corner, 0.0, 1.0); }`;

// EASU: one output pixel from the twelve input samples around it,
//     b c
//   e f g h
//   i j k l
//     n o
const EASU = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 inSize;
uniform vec2 outSize;
out vec4 color;

vec3 at(ivec2 p) { return texelFetch(picture, clamp(p, ivec2(0), ivec2(inSize) - 1), 0).rgb; }
float luma(vec3 c) { return c.b * 0.5 + (c.r * 0.5 + c.g); }

// Direction and length of the edge from one '+' of samples, weighted for one of the four corners.
void edge(inout vec2 dir, inout float len, float w, float la, float lb, float lc, float ld, float le) {
  float dc = ld - lc, cb = lc - lb;
  float lenX = max(abs(dc), abs(cb));
  lenX = lenX > 0.0 ? 1.0 / lenX : 0.0;
  float dirX = ld - lb;
  dir.x += dirX * w;
  lenX = clamp(abs(dirX) * lenX, 0.0, 1.0);
  len += lenX * lenX * w;
  float ec = le - lc, ca = lc - la;
  float lenY = max(abs(ec), abs(ca));
  lenY = lenY > 0.0 ? 1.0 / lenY : 0.0;
  float dirY = le - la;
  dir.y += dirY * w;
  lenY = clamp(abs(dirY) * lenY, 0.0, 1.0);
  len += lenY * lenY * w;
}

void tap(inout vec3 sum, inout float total, vec2 off, vec2 dir, vec2 len2, float lob, float clp, vec3 c) {
  vec2 v = vec2(off.x * dir.x + off.y * dir.y, off.x * -dir.y + off.y * dir.x) * len2;
  float d2 = min(dot(v, v), clp);
  // An approximation of Lanczos 2: (25/16 * (2/5 * x^2 - 1)^2 - (25/16 - 1)) * (lob * x^2 - 1)^2.
  float wB = 0.4 * d2 - 1.0;
  float wA = lob * d2 - 1.0;
  wB *= wB;
  wA *= wA;
  wB = 1.5625 * wB - 0.5625;
  float w = wB * wA;
  sum += c * w;
  total += w;
}

void main() {
  vec2 out_px = vec2(gl_FragCoord.x, outSize.y - gl_FragCoord.y);
  vec2 pp = out_px * (inSize / outSize) - 0.5;
  vec2 fp = floor(pp);
  vec2 f = pp - fp;
  ivec2 o = ivec2(fp);
  vec3 b = at(o + ivec2(0, -1)), c = at(o + ivec2(1, -1));
  vec3 e = at(o + ivec2(-1, 0)), fC = at(o), g = at(o + ivec2(1, 0)), h = at(o + ivec2(2, 0));
  vec3 i = at(o + ivec2(-1, 1)), j = at(o + ivec2(0, 1)), k = at(o + ivec2(1, 1)), l = at(o + ivec2(2, 1));
  vec3 n = at(o + ivec2(0, 2)), oC = at(o + ivec2(1, 2));
  float bL = luma(b), cL = luma(c), eL = luma(e), fL = luma(fC), gL = luma(g), hL = luma(h);
  float iL = luma(i), jL = luma(j), kL = luma(k), lL = luma(l), nL = luma(n), oL = luma(oC);
  vec2 dir = vec2(0.0);
  float len = 0.0;
  edge(dir, len, (1.0 - f.x) * (1.0 - f.y), bL, eL, fL, gL, jL);
  edge(dir, len, f.x * (1.0 - f.y), cL, fL, gL, hL, kL);
  edge(dir, len, (1.0 - f.x) * f.y, fL, iL, jL, kL, nL);
  edge(dir, len, f.x * f.y, gL, jL, kL, lL, oL);
  float dir2 = dot(dir, dir);
  // No edge at all: any direction will do.
  bool noEdge = dir2 < 1.0 / 32768.0;
  dir = noEdge ? vec2(1.0, 0.0) : dir * inversesqrt(dir2);
  len = len * 0.5;
  len *= len;
  // Diagonal edges stretch the kernel further.
  float stretch = dot(dir, dir) / max(abs(dir.x), abs(dir.y));
  vec2 len2 = vec2(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
  float lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
  float clp = 1.0 / lob;
  vec3 sum = vec3(0.0);
  float total = 0.0;
  tap(sum, total, vec2(0.0, -1.0) - f, dir, len2, lob, clp, b);
  tap(sum, total, vec2(1.0, -1.0) - f, dir, len2, lob, clp, c);
  tap(sum, total, vec2(-1.0, 1.0) - f, dir, len2, lob, clp, i);
  tap(sum, total, vec2(0.0, 1.0) - f, dir, len2, lob, clp, j);
  tap(sum, total, vec2(0.0, 0.0) - f, dir, len2, lob, clp, fC);
  tap(sum, total, vec2(-1.0, 0.0) - f, dir, len2, lob, clp, e);
  tap(sum, total, vec2(1.0, 1.0) - f, dir, len2, lob, clp, k);
  tap(sum, total, vec2(2.0, 1.0) - f, dir, len2, lob, clp, l);
  tap(sum, total, vec2(2.0, 0.0) - f, dir, len2, lob, clp, h);
  tap(sum, total, vec2(1.0, 0.0) - f, dir, len2, lob, clp, g);
  tap(sum, total, vec2(1.0, 2.0) - f, dir, len2, lob, clp, oC);
  tap(sum, total, vec2(0.0, 2.0) - f, dir, len2, lob, clp, n);
  // No ringing: never beyond the four nearest samples.
  vec3 lo = min(min(fC, g), min(j, k));
  vec3 hi = max(max(fC, g), max(j, k));
  color = vec4(clamp(sum / max(total, 1e-4), lo, hi), 1.0);
}`;

// RCAS: sharpening from a cross of five samples, limited so it never clips,
//     b
//   d e f
//     h
const RCAS = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 size;
uniform float sharpness;
out vec4 color;

vec3 at(ivec2 p) { return texelFetch(picture, clamp(p, ivec2(0), ivec2(size) - 1), 0).rgb; }

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  vec3 b = at(p + ivec2(0, 1)), d = at(p + ivec2(-1, 0)), e = at(p), f = at(p + ivec2(1, 0)), h = at(p + ivec2(0, -1));
  vec3 mn4 = min(min(b, d), min(f, h));
  vec3 mx4 = max(max(b, d), max(f, h));
  // How far the lobe may go before the result would leave the 0..1 range.
  vec3 hitMin = min(mn4, e) / (4.0 * max(mx4, vec3(1.0 / 1024.0)));
  vec3 hitMax = (1.0 - max(mx4, e)) / min(4.0 * mn4 - 4.0, vec3(-1.0 / 1024.0));
  vec3 lobeRGB = max(-hitMin, hitMax);
  float lobe = max(-(0.25 - 1.0 / 16.0), min(max(lobeRGB.r, max(lobeRGB.g, lobeRGB.b)), 0.0)) * sharpness;
  color = vec4(clamp((lobe * (b + d + h + f) + e) / (4.0 * lobe + 1.0), 0.0, 1.0), 1.0);
}`;

// Sharpening in the reference's stops: 0 is the strongest, each stop halves it; 0.2 is light.
const SHARPNESS = Math.pow(2, -0.2);
// The largest picture drawn: 4K, so a huge screen never costs more than that.
const MAX_PIXELS = 3840 * 2160;

function compile(gl, vertex, fragment) {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) || 'shader');
    gl.attachShader(program, shader);
  }
  gl.bindAttribLocation(program, 0, 'corner');
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) || 'program');
  return program;
}

function texture(gl) {
  const made = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, made);
  for (const [name, value] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) {
    gl.texParameteri(gl.TEXTURE_2D, name, value);
  }
  return made;
}

/** A device too weak to spend its graphics card on this: few cores or little memory. */
export function weakDevice() {
  return (navigator.hardwareConcurrency || 4) <= 2 || (navigator.deviceMemory || 4) <= 2 || Boolean(navigator.connection?.saveData);
}

/**
 * Draws `video` enlarged into a canvas laid over it, while `enabled` and while the picture on
 * screen is bigger than the recording. `canvas.dataset.active` says whether it draws now.
 */
export class Upscaler {
  constructor(video, canvas) {
    this.video = video;
    this.canvas = canvas;
    this.enabled = false;
    this.frames = 0;
    this.gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, premultipliedAlpha: false });
    this.ready = false;
    if (!this.gl) return;
    try {
      const gl = this.gl;
      this.easu = compile(gl, VERTEX, EASU);
      this.rcas = compile(gl, VERTEX, RCAS);
      this.source = texture(gl);
      this.middle = texture(gl);
      this.framebuffer = gl.createFramebuffer();
      const corners = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, corners);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      this.ready = true;
    } catch {
      this.ready = false;
    }
    this.draw = this.draw.bind(this);
    if ('ResizeObserver' in window) new ResizeObserver(() => this.layout()).observe(video);
    video.addEventListener('loadedmetadata', () => this.layout());
    video.addEventListener('play', () => this.schedule());
    // A paused picture is drawn again after a jump.
    video.addEventListener('seeked', () => this.redraw());
    video.addEventListener('loadeddata', () => this.redraw());
  }

  /** Whether this browser can draw it at all. */
  get supported() {
    return this.ready;
  }

  setEnabled(enabled) {
    this.enabled = enabled && this.ready;
    this.layout();
    this.schedule();
  }

  /** Places the canvas over the picture as the browser shows it (letterboxed, `contain`). */
  layout() {
    const { video, canvas } = this;
    const boxW = video.clientWidth;
    const boxH = video.clientHeight;
    const inW = video.videoWidth;
    const inH = video.videoHeight;
    let active = this.enabled && !video.hidden && boxW > 0 && boxH > 0 && inW > 0 && inH > 0;
    if (active) {
      const scale = Math.min(boxW / inW, boxH / inH);
      const w = inW * scale;
      const h = inH * scale;
      let dpr = window.devicePixelRatio || 1;
      if (w * h * dpr * dpr > MAX_PIXELS) dpr = Math.sqrt(MAX_PIXELS / (w * h));
      const outW = Math.round(w * dpr);
      const outH = Math.round(h * dpr);
      // Only an enlargement is worth it; a smaller picture is the browser's job.
      active = outW > inW * 1.05 && outH > inH * 1.05;
      if (active) {
        Object.assign(canvas.style, { width: `${w}px`, height: `${h}px`, left: `${(boxW - w) / 2 + video.offsetLeft}px`, top: `${(boxH - h) / 2 + video.offsetTop}px` });
        if (canvas.width !== outW || canvas.height !== outH) {
          canvas.width = outW;
          canvas.height = outH;
          this.sized = false;
        }
      }
    }
    this.active = active;
    canvas.hidden = !active;
    canvas.dataset.active = active ? '1' : '';
    this.redraw();
  }

  /** One frame now, for a paused picture or a new size. */
  redraw() {
    if (!this.active || this.pending) return;
    this.pending = true;
    requestAnimationFrame(this.draw);
  }

  schedule() {
    if (!this.active || this.pending) return;
    this.pending = true;
    if ('requestVideoFrameCallback' in this.video && !this.video.paused) this.video.requestVideoFrameCallback(this.draw);
    else requestAnimationFrame(this.draw);
  }

  draw() {
    this.pending = false;
    if (!this.active) return;
    const { gl, video, canvas } = this;
    if (video.readyState >= 2) {
      const inW = video.videoWidth;
      const inH = video.videoHeight;
      gl.bindTexture(gl.TEXTURE_2D, this.source);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, video);
      if (!this.sized) {
        gl.bindTexture(gl.TEXTURE_2D, this.middle);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, canvas.width, canvas.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        this.sized = true;
      }
      // Pass 1: the enlargement, into a picture of the canvas's size.
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.framebuffer);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.middle, 0);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(this.easu);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.source);
      gl.uniform1i(gl.getUniformLocation(this.easu, 'picture'), 0);
      gl.uniform2f(gl.getUniformLocation(this.easu, 'inSize'), inW, inH);
      gl.uniform2f(gl.getUniformLocation(this.easu, 'outSize'), canvas.width, canvas.height);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      // Pass 2: the sharpening, onto the canvas.
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.useProgram(this.rcas);
      gl.bindTexture(gl.TEXTURE_2D, this.middle);
      gl.uniform1i(gl.getUniformLocation(this.rcas, 'picture'), 0);
      gl.uniform2f(gl.getUniformLocation(this.rcas, 'size'), canvas.width, canvas.height);
      gl.uniform1f(gl.getUniformLocation(this.rcas, 'sharpness'), SHARPNESS);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      this.frames += 1;
      canvas.dataset.frames = String(this.frames);
    }
    if (!video.paused) this.schedule();
  }
}
