# cortexkit-avatar-3d-stage

The 3D stage: the runtime a host drives to show creatures in motion (the small robots, Wild creatures, Wild++ creatures, Pixel critters, Sprouts and Knitted toys), keyed by the host's own strings, drawn with wgpu onto a window's surface, into a texture the host owns, or read back as images. The module documentation in `src/lib.rs` (`cargo doc -p cortexkit-avatar-3d-stage --open`) states the API and the rules every host follows; `ARCHITECTURE.md` places the stage among the other crates.

## Costs

What a frame of one robot costs drawn into a host's texture (`Stage::render_to_texture`) against the same frame read back as an image (`Stage::render_to_image`). These are one machine's measurements, not guarantees: another GPU, driver, size or load gives other numbers.

Measured on 2 December 2026 at commit `4bb923ae`, on an Apple M5 Max (Metal, macOS 27.2), offscreen, with nothing else drawing on the GPU but other programs running on the machine. One robot (genome 14 of seed 501) is shown alone over a transparent background, at scale 1, on a device the example makes as a host makes its own; the texture is `Rgba8UnormSrgb` and the image is read back premultiplied. After the robot is ready and 60 frames have settled, 240 frames are drawn 1/60 s apart on the host's clock and the wall clock, as a 60 Hz display drives a host. A texture frame then waits for nothing, as a host that composites the texture into its own frame does not wait. To reproduce:

    cargo run --release -p cortexkit-avatar-3d-stage --example texture_costs

Medians in milliseconds, as the lowest and highest of three runs. The call is the render call's wall time from entry to return. CPU, GPU and read-back are `Stage::frame_stats` over the last 120 frames: CPU is the call up to its submit, GPU is the scene pass from timestamp queries (the copy into the texture or the image is not in it), and read-back is the wait for an image's pixels.

| Path | Size (px) | Call | CPU | GPU | Read-back |
|---|---|---|---|---|---|
| `render_to_texture` | 192 | 0.29 to 0.47 | 0.28 to 0.42 | 0.09 to 0.10 | none |
| `render_to_image` | 192 | 1.05 to 2.33 | 0.29 to 0.49 | 0.10 | 0.71 to 0.89 |
| `render_to_texture` | 320 | 0.30 to 0.32 | 0.30 to 0.31 | 0.08 | none |
| `render_to_image` | 320 | 1.09 to 1.73 | 0.32 to 0.43 | 0.08 | 0.75 to 1.00 |

The 99th percentiles moved with the machine's other load: from under 1 ms to about 11 ms for a texture call, and from about 3 ms to 57 ms for a call reading back an image.

GPU memory from `Stage::memory_report`, in MB (10^6 bytes), the same in every run. The multisampled colour and depth live in tile memory on this GPU and count as nothing, so the frame targets are the resolved frame, and for an image the read-back buffer and the image the frame is converted into. The host's own texture (0.15 MB at 192 px, 0.41 MB at 320 px) is the host's memory and is not counted. Robot layers depend on the frame size, which picks the texture edge the robot is drawn at.

| Path | Size (px) | Frame targets | Robot layers | Meshes | Total |
|---|---|---|---|---|---|
| `render_to_texture` | 192 | 0.15 | 0.07 | 0.47 | 0.69 |
| `render_to_image` | 192 | 0.44 | 0.07 | 0.47 | 0.98 |
| `render_to_texture` | 320 | 0.41 | 0.26 | 0.47 | 1.15 |
| `render_to_image` | 320 | 1.23 | 0.26 | 0.47 | 1.96 |

### Renderers per process

Each `WgpuRenderer` on a device with timestamp queries, which Apple's GPUs have, holds one Metal counter sample buffer for as long as it lives, and Metal lets a process hold at most 32 of them, counting any the host made itself. Measured on 3 December 2026 on the same Apple M5 Max: 32 renderers started and lived at once, and the 33rd was refused. A stage holds one renderer, and two for a moment while it replaces a lost device, so a process can show up to about 30 stages at once. A renderer started beyond the limit fails: `Stage::offscreen` and the surface constructors return `StageError::NoGraphicsDevice` saying the device was lost while the renderer started, and a stage on a host's device leaves that device lost, which the host's own device-lost callback reports.
