// The creatures for a web page: the global FonsoAvatars. README.md in
// playground/browser of cortexkit/avatar describes every call. The two
// placeholders below are filled in by build.sh.
(function () {
  "use strict";
  const WORKER = "@@WORKER@@";
  const MODULE = "@@MODULE@@";
  const GENOME_LENGTH = 16384;

  async function start() {
    const url = URL.createObjectURL(new Blob([WORKER], { type: "text/javascript" }));
    const worker = new Worker(url);
    const waiting = new Map();
    let last = 0;
    const call = (name, ...args) => new Promise((resolve, reject) => {
      waiting.set(++last, { resolve, reject });
      worker.postMessage({ id: last, call: name, args });
    });
    worker.onmessage = ({ data: { id, value, error } }) => {
      const { resolve, reject } = waiting.get(id);
      waiting.delete(id);
      if (error === undefined) resolve(value); else reject(new Error(error));
    };
    worker.onerror = (event) => {
      const error = new Error(event.message || "the creatures' worker stopped");
      for (const { reject } of waiting.values()) reject(error);
      waiting.clear();
    };
    const packed = Uint8Array.from(atob(MODULE), (c) => c.charCodeAt(0));
    const unpacked = new Blob([packed]).stream().pipeThrough(new DecompressionStream("gzip"));
    const { types, why } = await call("start", await new Response(unpacked).arrayBuffer());
    URL.revokeObjectURL(url);
    const reads = new Map(types.map((t) => [t.type, t.reads]));

    return {
      types: types.map(({ type, label, in3d }) => ({ type, label, in3d })),
      webgpu: why === null,
      whyNot: why,
      roll: () => crypto.getRandomValues(new Uint8Array(GENOME_LENGTH)),
      reads: (type) => reads.get(type).slice(),
      image: (type, genome, { px = 256, mood = "neutral", shadow = true } = {}) =>
        call("image", type, genome, mood, px, shadow),
      async colours(type, genome) {
        const c = await call("colours", type, genome);
        const hex = (i) => "#" + [...c.slice(3 * i, 3 * i + 3)]
          .map((v) => v.toString(16).padStart(2, "0")).join("");
        return { identity: hex(0), identityDark: hex(1), background: hex(2), backgroundDark: hex(3) };
      },
      async prepare(type, genome, { mood = "neutral" } = {}) {
        const id = await call("prepare", type, genome, mood);
        return {
          type,
          frame(t, { width, height, square = 0.55 * Math.min(width, height),
            feet = [width / 2, 0.88 * height], yaw = 0, pitch = 0, shadow = true }) {
            return call("frame", id, t, { width, height, square, feet, yaw, pitch, shadow });
          },
          mood: (t, name) => call("mood", id, t, name),
          react: (t, name) => call("react", id, t, name),
          speak: (t, level) => call("speak", id, t, level),
          dispose: () => call("dispose", id),
        };
      },
      stop: () => worker.terminate(),
    };
  }

  globalThis.FonsoAvatars = { start };
})();
