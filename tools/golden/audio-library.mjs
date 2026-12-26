// Works out every sound with the original code and writes down what each one is like, for crates/audio/tests/library.rs.
// Run: node tools/golden/audio-library.mjs
import { writeFileSync } from 'node:fs';

const ORIGINAL = process.env.ORIGINAL ?? '/Users/sarang/4x4 multiplayer';
const { bakeAll } = await import(`${ORIGINAL}/apps/client/src/audio/bank.ts`);

const SIZE = 4096;
/** Power in ten octaves, the lowest from 22 to 44 Hz, by adding up the spectra of short windows. */
function octaves(samples, rate) {
  const bands = new Float64Array(10);
  const [re, im] = [new Float64Array(SIZE), new Float64Array(SIZE)];
  for (let from = 0; from < samples.length; from += SIZE) {
    for (let i = 0; i < SIZE; i++) {
      re[i] = (samples[from + i] ?? 0) * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / SIZE));
      im[i] = 0;
    }
    fft(re, im);
    for (let k = 1; k < SIZE / 2; k++) {
      const band = Math.floor(Math.log2((k * rate) / SIZE / 22.1));
      if (band >= 0 && band < 10) bands[band] += re[k] ** 2 + im[k] ** 2;
    }
  }
  const all = bands.reduce((a, b) => a + b, 0);
  return [...bands].map((v) => Number(Math.max(-90, 10 * Math.log10(v / all + 1e-12)).toFixed(2)));
}
function fft(re, im) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; }
  }
  for (let len = 2; len <= n; len <<= 1) {
    for (let i = 0; i < n; i += len) {
      for (let k = 0; k < len / 2; k++) {
        const w = (-2 * Math.PI * k) / len;
        const [c, s] = [Math.cos(w), Math.sin(w)];
        const [a, b] = [i + k, i + k + len / 2];
        const [x, y] = [re[b] * c - im[b] * s, re[b] * s + im[b] * c];
        re[b] = re[a] - x; im[b] = im[a] - y;
        re[a] += x; im[a] += y;
      }
    }
  }
}

const began = performance.now();
const sounds = [...bakeAll(true)];
const took = performance.now() - began;
const PROBES = 24;
const lines = sounds.map(({ name, rate, channels, rpm }) => {
  const parts = channels.map((samples) => {
    let [sum, peak] = [0, 0];
    for (const v of samples) { sum += v * v; peak = Math.max(peak, Math.abs(v)); }
    return {
      rms: Number(Math.sqrt(sum / samples.length).toPrecision(8)), peak: Number(peak.toPrecision(8)), octaves: octaves(samples, rate),
      probes: Array.from({ length: PROBES }, (_, i) => Number(samples[Math.floor(((i + 0.5) * samples.length) / PROBES)].toPrecision(6))),
    };
  });
  return JSON.stringify({ name, rate, length: channels[0].length, ...(rpm ? { rpm } : {}), channels: parts });
});
writeFileSync(new URL('../../crates/audio/tests/golden/library.json', import.meta.url), `[\n${lines.join(',\n')}\n]\n`);
console.log(`${sounds.length} sounds in ${took.toFixed(0)} ms`);
