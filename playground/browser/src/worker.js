// Runs in the worker that page.js starts, after wasm-bindgen's own script.
// Each message is one call, {id, call, args}; the answer is {id, value} or
// {id, error}. Calls run one after the other in the order they were sent.
let drawer = null;
const canvas = new OffscreenCanvas(1, 1);
const creatures = new Map();
let lastCreature = 0;

const calls = {
  async start(module) {
    await wasm_bindgen({ module_or_path: module });
    let why = "this browser has no WebGPU";
    if (self.navigator.gpu) {
      try {
        drawer = await wasm_bindgen.start(canvas);
        why = null;
      } catch (error) {
        why = String(error);
      }
    }
    const types = wasm_bindgen.types().trimEnd().split("\n").map((line) => {
      const [type, label, kind] = line.split("\t");
      return { type, label, in3d: kind === "3d", reads: wasm_bindgen.reads(type) };
    });
    return { types, why };
  },
  async image(type, genome, mood, px, shadow) {
    const pixels = wasm_bindgen.image(type, genome, mood, px, shadow);
    const data = new ImageData(new Uint8ClampedArray(pixels.buffer), px, px);
    return createImageBitmap(data);
  },
  colours: (type, genome) => wasm_bindgen.colours(type, genome),
  prepare(type, genome, mood) {
    if (!drawer) throw new Error("no creature can be drawn in 3D here");
    creatures.set(++lastCreature, drawer.prepare(type, genome, mood));
    return lastCreature;
  },
  frame(creature, t, o) {
    const places = drawer.frame(
      find(creature), t, o.width, o.height, o.square, o.feet[0], o.feet[1], o.yaw, o.pitch, o.shadow);
    return {
      bitmap: canvas.transferToImageBitmap(),
      feet: [places[0], places[1]],
      box: [places[2], places[3], places[4], places[5]],
    };
  },
  mood: (creature, t, name) => drawer.mood(find(creature), t, name),
  react: (creature, t, name) => drawer.react(find(creature), t, name),
  speak: (creature, t, level) => drawer.speak(find(creature), t, level),
  dispose(creature) {
    creatures.get(creature)?.free();
    creatures.delete(creature);
  },
};

function find(creature) {
  const found = creatures.get(creature);
  if (!found) throw new Error("this creature was disposed of");
  return found;
}

let queue = Promise.resolve();
self.onmessage = ({ data: { id, call, args } }) => {
  queue = queue.then(async () => {
    try {
      const value = await calls[call](...args);
      const moved = [value, value?.bitmap].filter((v) => v instanceof ImageBitmap);
      self.postMessage({ id, value }, moved);
    } catch (error) {
      self.postMessage({ id, error: String(error?.message ?? error) });
    }
  });
};
