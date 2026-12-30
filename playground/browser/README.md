# The creatures in a web page

`build.sh` compiles the shipped generators and the 3D renderer to WebAssembly
and writes `dist/fonso-avatars.js`: one classic script, about 3 MB, that a page
loads with `<script src>` or carries inline. It fetches nothing, so it works in
a page opened from disk. `dist/example.html` uses every call. Nothing here is
published or shipped with the libraries.

A page draws exactly what the apps draw, because it runs their code. The work
runs in a worker of its own, so building a creature never stops the page.

```js
const avatars = await FonsoAvatars.start();

avatars.types            // [{type, label, in3d}], in the order to show them
avatars.webgpu           // false: only image() draws; avatars.whyNot says why
avatars.roll()           // a new random genome, a Uint8Array of 16,384 bytes
avatars.reads(type)      // for each genome byte, 1 when this type reads it
await avatars.image(type, genome, {px, mood, shadow})  // the drawing, an ImageBitmap
await avatars.colours(type, genome)
                         // {identity, identityDark, background, backgroundDark}

const creature = await avatars.prepare(type, genome, {mood});
creature.mood(t, "working");
creature.react(t, "hello");
creature.speak(t, 0.4);
const frame = await creature.frame(t, {width, height, square, feet: [x, y], yaw, pitch, shadow});
frame.bitmap             // the creature over nothing, a transparent ImageBitmap
frame.feet               // where the point on the floor between its feet is drawn
frame.box                // left, top, right, bottom of the figure
creature.dispose();
avatars.stop();
```

- **Moods** are `neutral`, `working`, `happy`, `waiting`, `blocked`, `sad` and
  `sleepy`; **reactions** are `hello`, `ask`, `done`, `blocked` and `poke`.
- **The page is the clock.** Nothing runs by itself: `frame` draws the moment
  `t`, in seconds. Times never go back; an earlier one counts as the latest
  one given.
- **`square` sets the size:** the edge in pixels of the creature's flat picture
  at the same size. It isn't the creature's height, because a small creature
  is meant to stay small beside a tall one. Leave 0.75 of `square` free above
  the picture and 0.5 of it on each side, which holds every jump and wave of
  every type.
- **`feet` is where it stands** in the bitmap. The point stays on the floor
  while the creature jumps; `box` follows the jump. `box` leaves out the dark
  line and the shadow.
- **3D needs WebGPU.** Drawn heads, Folded paper and Abstract exist only as drawings: their `in3d` is false.
- **A headless Chrome** needs `--enable-unsafe-webgpu`, and on macOS
  `--use-angle=metal` too: without it the canvas has no graphics memory and
  every frame comes back empty.

Building needs the `wasm32-unknown-unknown` Rust target, `python3` and the
`wasm-bindgen` command of the version `Cargo.toml` pins. When a type's newest
version changes, `src/creature.rs` names the new one, and
`cargo run --release --example reads` writes `src/reads.bin` again.
