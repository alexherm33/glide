/** Short tones made by the browser, so no sound files are needed. */
const SOUNDS = {
  request: [523, 659],
  connect: [587, 880],
  done: [659, 784, 1047],
};

let context: AudioContext | undefined;

export function playSound(name: keyof typeof SOUNDS): void {
  context ??= new AudioContext();
  const start = context.currentTime + 0.02;
  SOUNDS[name].forEach((frequency, index) => {
    if (!context) return;
    const oscillator = context.createOscillator();
    const volume = context.createGain();
    const at = start + index * 0.09;
    oscillator.frequency.value = frequency;
    volume.gain.setValueAtTime(0, at);
    volume.gain.linearRampToValueAtTime(0.06, at + 0.01);
    volume.gain.exponentialRampToValueAtTime(0.0001, at + 0.22);
    oscillator.connect(volume).connect(context.destination);
    oscillator.start(at);
    oscillator.stop(at + 0.25);
  });
}
