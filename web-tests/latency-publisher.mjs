// Publishes the latency time code over WHIP with FFmpeg, for checking the tool without OBS.
// Usage: node latency-publisher.mjs BASE_URL STREAM_KEY [ENCODER] [SECONDS]
import { spawn } from 'node:child_process';
import { BAND_HEIGHT, BAND_TOP, COLUMNS, encodeCells } from '../web/assets/latency-code.js';

const [base, key, encoder = 'libx264', duration = '300'] = process.argv.slice(2);
const [width, height, fps] = [1280, 720, 30];
const encoderArgs = encoder === 'h264_nvenc'
  ? ['-c:v', 'h264_nvenc', '-preset', 'p1', '-tune', 'ull', '-rc', 'cbr', '-profile:v', 'baseline']
  : ['-c:v', 'libx264', '-preset', 'ultrafast', '-tune', 'zerolatency', '-profile:v', 'baseline'];
const ffmpeg = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'warning', '-fflags', 'nobuffer', '-f', 'rawvideo', '-pix_fmt', 'gray', '-s', `${width}x${height}`, '-r', String(fps), '-i', 'pipe:0',
  '-re', '-f', 'lavfi', '-i', 'sine=frequency=330:sample_rate=48000', ...encoderArgs, '-b:v', '3M', '-bf', '0', '-g', String(fps), '-pix_fmt', 'yuv420p',
  '-c:a', 'libopus', '-b:a', '64k', '-ac', '2', '-t', duration, '-f', 'whip', '-authorization', key, `${base}/whip`], { stdio: ['pipe', 'inherit', 'inherit'] });

const frame = Buffer.alloc(width * height, 24);
const top = Math.round(height * BAND_TOP);
const bottom = top + Math.round(height * BAND_HEIGHT);
let next = Date.now();
const timer = setInterval(() => {
  const now = Date.now();
  if (now < next) return;
  next += 1000 / fps;
  const cells = encodeCells(now);
  for (let column = 0; column < COLUMNS; column += 1) {
    const left = Math.round((column * width) / COLUMNS);
    const right = Math.round(((column + 1) * width) / COLUMNS);
    for (let y = top; y < bottom; y += 1) frame.fill(cells[column] ? 240 : 0, y * width + left, y * width + right);
  }
  if (ffmpeg.stdin.writable) ffmpeg.stdin.write(Buffer.from(frame));
}, 2);
ffmpeg.on('exit', (code) => { clearInterval(timer); process.exit(code ?? 0); });
