# AvatarStageCore: the 3D stage's C boundary

`avatar-3d-ffi` is a static-library C boundary over the 3D stage
(`avatar-3d-stage`): a scene of creatures keyed by the host's strings,
their motion and a clock, drawn with wgpu on a `CAMetalLayer` or read back
as images. It draws six creature types, mixed freely in one plaza: the
small robots (`"creature.small-robots"` versions 1 and 2), the Wild
creatures (`"creature.wild"` versions 3 and 4), the Wild++ creatures
(`"creature.wild-plus"` versions 1 and 2), the Pixel critters
(`"creature.pixel-critters"` versions 1 and 2), the Sprouts
(`"creature.sprouts"` versions 1 and 2) and the Knitted toys
(`"creature.knitted-toys"` versions 1 and 2). Robot, Wild++, Pixel
critter, Sprouts and Knitted toys version 2 and Wild version 4 are the
same creatures in the colours
bit 0 of genome byte 16,002 picks: today's colours when it is 0, the TOG
colours when it is 1. Robot version 2, Wild version 4 and Sprouts version
2 also wait with the creature's resting mouth where robot version 1, Wild
version 3 and Sprouts version 1 can show a small round o. A row of
any other type or version, Wild versions 1 and 2 included,
is skipped and reported, and the app keeps
drawing that creature in 2D. It is built into the Swift package's
`AvatarStageCore` binary target, which the `AvatarStage` Swift wrapper
links.

**Only the app links it.** The notification and widget extensions link only
`AvatarKit` and its `AvatarCore`, which draws avatars in 2D; nothing they
link depends on this library, so 3D and wgpu never reach an extension.

`include/AvatarStage.h` is the contract the app builds against. Its comments
document every call; this page summarizes the rules they follow.

In the built `AvatarStageCore.xcframework`, the header and its module map sit
in `Headers/AvatarStageCore/`, one folder below where `AvatarCore` puts its
own. Xcode refuses an app that links two static xcframeworks which both keep
a module map at the top of `Headers/`, so the nesting lets the app link both.

## Threads

- **Create** (`avatar_stage_create_metal`, `avatar_stage_create_offscreen`)
  may run on any thread. It makes the GPU device and pipelines, which takes
  up to about 100 ms: on the phone, call it on the render thread before
  starting the display link, never on the main thread.
- **Commands** (`set_creatures`, `set_state`, `play`, `settle`,
  `set_speaking`, `set_view`, `orbit`, `zoom`, `set_picture`, `turn_in`,
  `resize`, `set_max_fps`, `tap`, `pause`, `resume`) and
  **reads** (`anchors`, `events`, `frame_stats`, `memory_report`,
  `picture_margins`, `layer_settings`) may be
  called from any thread at any time, also while a render call runs on
  another thread. They never wait on a frame, the GPU, a creature being
  built or a lock a frame holds, and are meant to return in well under 1 ms.
- **Render calls** (`avatar_stage_render`, `avatar_stage_render_image`) run
  on one thread at a time: the host's render thread, driven by its display
  link (on the phone, a `CADisplayLink` on a dedicated thread's run loop,
  which also handles layer resizes). A call made while another runs returns
  `AVATAR_STAGE_STATUS_BUSY` at once rather than waiting. Render calls may
  block, for a drawable, a read-back or a device recovery, so they must not
  run on the main thread. A main-thread call is not refused, but it is not
  supported.
- **Destroy** (`avatar_stage_destroy`) is called once, from any thread,
  after the host's last other call on the stage has returned. It cancels the
  creature builds still queued and waits only for the builds (and the plaza
  layout) already running, so it blocks for at most about one creature
  build.
  The Swift wrapper's `deinit` calls it, with the same bound.

## Time, positions and the layer

- `target_time` is seconds on the platform's monotonic media clock: on Apple
  platforms `CADisplayLink.targetTimestamp`, on the `CACurrentMediaTime`
  base. It is the stage's only clock. A command takes effect at the target
  time of the first frame drawn after it, and events carry that time.
- `tap` and `anchors` use view points: origin top-left, y down. The `scale`
  given with the size converts points to device pixels.
- The stage never sets a property of the `CAMetalLayer`, on any thread.
  Setting a layer property off the main thread opens an implicit Core
  Animation transaction on that thread; when the thread's run loop commits
  it, Core Animation lays out and displays the window's layer tree there,
  and a UIKit view's `draw(_:)` then runs off the main thread (on the phone,
  a main-actor check stops the app). So the host sets the layer's properties
  on the main thread, and the stage only takes drawables (`nextDrawable`)
  and presents them on the render thread:
  - before the first render call, and again whenever a render call returns
    `AVATAR_STAGE_STATUS_LAYER_SETTINGS`, the host reads
    `avatar_stage_layer_settings` and sets `device`, `pixelFormat`
    (`bgra8Unorm_srgb`), `opaque`, `framebufferOnly`,
    `maximumDrawableCount` (3), `allowsNextDrawableTimeout` (NO) and
    `colorspace` (nil) on the main thread, leaving every other property,
    `presentsWithTransaction` included, at its default;
  - on each layout it sets `drawableSize` (bounds times scale) and
    `contentsScale` on the main thread, and calls `avatar_stage_resize`
    with the same size and scale, from any thread, for the camera, anchors
    and taps. Each frame is drawn at its drawable's own size.

  Until the host has set them, render calls return `SURFACE_LOST` (no
  drawable) or `LAYER_SETTINGS`. After a lost device the stage draws with a
  new device; if it is another `MTLDevice` than the layer's, the next render
  calls return `LAYER_SETTINGS` until the host sets the new settings. Over a
  transparent background every frame clears to (0, 0, 0, 0) and stores
  premultiplied colour, and the layer is not opaque, so the host's
  background shows through and the ground shadow blends over it.
- `avatar_stage_pause` frees the GPU memory (creatures, faces, frame targets)
  as soon as no frame is in flight, with no further call. Render calls then
  return `AVATAR_STAGE_STATUS_PAUSED` until `avatar_stage_resume`, which
  rebuilds lazily: creatures reappear as they are rebuilt.
- `avatar_stage_settle` brings a creature to rest, awake or asleep, either
  easing into it or, with `instant` 1 for the system's Reduce Motion
  setting, at once; an `AVATAR_EVENT_SETTLED` event reports the first frame
  that holds the still pose. Once every creature in view has settled, the
  host may stop its display link until its next call that changes the
  scene: the frame after the gap advances no stage time and counts no
  dropped frames. A later `set_state` or `play` wakes the creature, and so
  does a speaking level above silence. A turn into the fitted view
  (`avatar_stage_turn_in`) counts as motion: no frame of it holds still,
  and a creature at rest reports `AVATAR_EVENT_SETTLED` again once the turn
  has ended, so keep the display link running until then.
- `avatar_stage_set_speaking` gives the level of the voice a creature speaks
  with, about every 100 ms while it speaks and 0 when it stops: its linear
  amplitude from 0 to 1, 1.0 at full scale (0 dBov, decibels relative to full scale), as WebRTC's
  `audioLevel` gives it, or the root mean square of samples in -1 to 1;
  clamped, with NaN read as 0. The stage reads it on a loudness scale from
  -40 dBov (silent) to -8 dBov (loudest) and smooths it; the creature opens
  its mouth to the nearest of its mood's own mouth, half open and fully
  open, nods and tilts its head a little and pulses its status lights. The
  drawn mood's talking faces are made when it first talks; until they are on
  the GPU only the head and lights move. A Wild, Wild++ or Sprouts creature
  whose face draws no mouth, or that has no face, makes no talking faces and
  speaks with the nod alone. A settle given while it talks waits
  until the speech has been 0 for half a second.

## Statuses

Every call but the free functions and destroy returns an `int32_t` status.
0 to 7 mean what they mean in `AvatarCore.h`:

| Code | Name (`AVATAR_STAGE_STATUS_…`) | Meaning |
| ---: | --- | --- |
| 0 | `OK` | Done. |
| 1–3 | `UNKNOWN_TYPE`, `UNKNOWN_VERSION`, `GENOME_LENGTH` | Not returned: a refused `set_creatures` row arrives as a skipped event with this reason. |
| 4 | `UNKNOWN_MOOD` | `set_state` named a mood the stage does not know. |
| 5 | `INVALID_ARGUMENT` | A NULL or malformed argument, an unknown reaction or status loop, an enum value outside those defined, or a value that is not finite. Nothing changed. |
| 6 | `RENDER_ERROR` | The renderer failed; from create, no GPU device could be made, the device refused the pipelines, or the layer cannot be drawn on. |
| 7 | `PANIC` | A bug in the library; the panic did not unwind into the caller. |
| 8 | `PAUSED` | The stage is paused; nothing was drawn. |
| 9 | `NOT_DUE` | The size is 0, or the call came too soon for the fps cap. |
| 10 | `SURFACE_LOST` | The layer gave no drawable (a timeout, or no device or drawable size set yet); call again next frame. |
| 11 | `BUSY` | Another render call is running. Nothing changed. |
| 12 | `DEVICE_LOST` | The GPU device was lost; the next render call recovers it and rebuilds every creature. |
| 13 | `WRONG_TARGET` | `avatar_stage_render` or `avatar_stage_layer_settings` on an offscreen stage, or `avatar_stage_render_image` on a layer's stage. |
| 14 | `LAYER_SETTINGS` | The layer's drawable is not of the device or pixel format `avatar_stage_layer_settings` gives (not set yet, or a new device after a loss); nothing was drawn. Set the settings again on the main thread and call again next frame. |

After a status other than `OK`, `avatar_stage_last_error()` on the same
thread returns a message for logs: the call, then the reason. A create call
names the step that failed (the GPU adapter, the device, the pipelines or
the layer's surface) with wgpu's own text, or the argument it refused; a
render call gives the renderer's text for `RENDER_ERROR` and names the
other statuses; a panic gives its message; anything else names its status. Every call that returns a status clears the message
as it starts; destroy and the free functions leave it alone. The message is
freed with `avatar_stage_string_free`; its wording may change, so branch on
the status.

## Values

- Moods are named as `AvatarCore`'s calls name them: `"neutral"`,
  `"working"`, `"happy"`, `"waiting"`, `"blocked"`, `"sad"`, `"sleepy"`. An
  unknown mood returns `UNKNOWN_MOOD`.
- Status loops: `"working"`, `"waiting"`, `"blocked"`, `"sleepy"`, or NULL
  for none. Reactions: `"hello"`, `"ask"`, `"done"`, `"blocked"`, `"poke"`.
  An unknown loop or reaction returns `INVALID_ARGUMENT`.
- Views, backgrounds, alpha and rests are `uint32_t` values:
  `AVATAR_VIEW_STAGE` (one creature, with its key) and `AVATAR_VIEW_PLAZA`;
  `AVATAR_BACKGROUND_OPAQUE` (with a red, green, blue sRGB colour) and
  `AVATAR_BACKGROUND_TRANSPARENT`; `AVATAR_ALPHA_PREMULTIPLIED` and
  `AVATAR_ALPHA_STRAIGHT`; `AVATAR_REST_AWAKE` and `AVATAR_REST_ASLEEP`.
  `avatar_stage_settle`'s `instant` is 0 or 1.
- `avatar_stage_set_creatures` takes an array of `AvatarCreatureSpec`
  (`key`, `genome` and `genome_len`, `type`, `version`). A malformed call (a
  NULL array with a nonzero count, a NULL key or type, a NULL genome with a
  nonzero length, a key or type that is not UTF-8) returns
  `INVALID_ARGUMENT` and leaves the cast untouched. Otherwise it returns
  `OK`, and each row refused for its type, version, genome length or a
  duplicate key arrives once as an `AVATAR_EVENT_SKIPPED` event. The
  accepted rows are type `"creature.small-robots"` versions 1 and 2, type
  `"creature.wild"` versions 3 and 4, type `"creature.wild-plus"` versions
  1 and 2, type `"creature.pixel-critters"` versions 1 and 2, type
  `"creature.sprouts"` versions 1 and 2 and type `"creature.knitted-toys"`
  versions 1 and 2, each with
  a 16,384-byte genome;
  the first
  valid row of a key wins whatever its type. A key whose new row is
  skipped is removed; one whose type or version changes keeps its old
  creature drawn until the new one is built.
- The stage camera shows a creature alone from its own type's yaw (11° for
  a small robot, a Wild++ creature, a Pixel critter, a Sprout or a Knitted
  toy, 28° for a Wild
  creature) at a pitch of 12° until the first
  `avatar_stage_orbit`, whose angles then hold for every creature. A
  creature in the plaza is built without its stage camera; staging one
  already drawn there has a worker work it out, and until it has, a few
  frames later, the frames, anchors and taps stay on the view drawn
  before.
- **Fitting to the 2D picture.** A host that first shows a creature's 2D
  picture (`avatar_render_image`) and then swaps in the stage in the same
  place makes the stage view larger than the picture, sized from the
  creature's margins, and passes where the picture's square sits in it.
  `avatar_stage_picture_margins` gives, for a key, how far the creature
  reaches beyond the square on each side (`AvatarPictureMargins`, each a
  share of the square's edge, 0 or more). It never waits: it reports
  nothing until a worker has fitted the creature, and the first call for a
  key asks for that work, which a later render call takes, so the host
  keeps drawing until the margins arrive. They hold every pose the
  creature's reach samples and its ground shadow in every view that holds
  the square grown by them, wherever the square sits and however wide the
  view is, for view heights up to four times the grown square's and beyond.
  `avatar_stage_set_picture` with an `AvatarPictureSquare` (the square's
  top-left corner and edge in view points) then fits the creature shown
  alone to its picture: from its own type's yaw and pitch 12, its neutral
  rest pose takes the height, the bottom and the horizontal centre of the
  picture's ink (everything the drawing paints but its ground shadow) in
  the square, the camera keeping its field of view and placing the square
  by a lens shift, so the creature looks the same wherever the square
  sits. Its width follows the 3D view, a few percent off the drawing's.
  While a square is set, `avatar_stage_orbit` and `avatar_stage_zoom` do not
  move the camera; they are kept for when it is cleared with NULL, which
  frames the creature exactly as a stage never given a square. Anchors and
  taps follow the fitted camera; the plaza is unaffected. A host may size
  its view smaller than some creature's margins, such as to fixed margins
  chosen before the first frame: that creature then draws a little smaller
  than its picture rather than leaving the view. When its margins need
  more room on some side than the view leaves round the square, the camera
  backs off along the same ray, at the same yaw, pitch and lens-shift
  placement, by the least that keeps its whole reach inside the view, and
  its rest pose still stands on the picture's ground line, centred on the
  ink. This holds while the picture's feet point (the ink's bottom at its
  horizontal centre) lies inside the view; with that point on or outside
  the view's edge the creature keeps its unshrunk fit. A creature whose
  margins fit keeps its fit exactly, and only in a view shorter than the
  square can a creature fail to fit at all, when it is framed as without
  a square.
- **Turning in from the picture.** The 2D picture faces straight on, while
  the fitted creature stands at its type's own yaw. Call
  `avatar_stage_turn_in` with the turn's length in seconds (above 0, at
  most 5; 0.25 for a crossfade of that length) when the crossfade from the
  picture to the stage starts: the next drawn frame shows the creature
  fitted to its picture from straight on, like the picture, and over those
  seconds it turns, eased, to its fitted view, each frame fitted to the
  picture at its own angle so the creature keeps the picture's size and
  place. Under the system's Reduce Motion setting a host may skip the
  call; the creature then shows its fitted view at once. The call needs a
  square set (`INVALID_ARGUMENT` otherwise, as for seconds out of range,
  with the reason in `avatar_stage_last_error`); a later call starts the
  turn again, and clearing or moving the square ends it.
- Events (`AvatarEvent`) are ready, skipped, command dropped, settled or
  overflow, each with the `target_time` of the frame it belongs to. A
  settled event carries its rest in `rest`, a field that sits where the
  struct had padding, so every other field keeps its place. Fields a kind
  does not use are NULL or 0.
- `AvatarFrameStats` reports the CPU, GPU, read-back and acquire times of
  the last 120 drawn frames (count, p50, p99 and largest, in microseconds
  rounded to the nearest; 0 when the count is 0), `gpu_valid` (0 without
  timestamp queries or before the first GPU time, with GPU times 0), the
  frames dropped, held face commands and late face switches since creation,
  and the stage's GPU memory estimate in bytes. CPU time is wall-clock time
  from the render call's entry to its submit, less the time the call waited
  for the layer's drawable; that wait is reported as the acquire time, and
  frames read back have none. The acquire fields come last, after the GPU
  memory estimate, so the fields before them keep their places. The header
  and the crate both assert the structs' sizes, so the two cannot drift
  apart.
- `AvatarLayerSettings` (from `avatar_stage_layer_settings`) holds the
  values the host sets on a layer stage's `CAMetalLayer`, each named after
  its property: `device` (the stage's `id<MTLDevice>`, held by the stage and
  never released by the host), `colorspace` (NULL for nil), `pixel_format`
  (an `MTLPixelFormat` raw value, 81, `bgra8Unorm_srgb`),
  `maximum_drawable_count` (3), and the flags as 1 or 0: `opaque` (1 over an
  opaque background, 0 over a transparent one), `framebuffer_only` (1) and
  `allows_next_drawable_timeout` (0).

## Ownership

Strings are NUL-terminated UTF-8 and byte arrays are a pointer and a length.
Every input is copied before the call returns, and the stage keeps no
caller pointer except the `CAMetalLayer`, which it retains until destroy.

Outputs are never caller buffers. Every output pointer is cleared first
(NULL, 0 or a zeroed struct) and written only on success, so after any
failure each output given holds NULL or 0; a NULL output pointer is refused
with `INVALID_ARGUMENT`. Returned memory belongs to the library's allocator
and is freed exactly once by its own function, never by `free()`:

| Returned by | Freed with |
| --- | --- |
| `avatar_stage_tap` (the key; NULL on a miss) | `avatar_stage_string_free` |
| `avatar_stage_last_error` (the message; NULL after success) | `avatar_stage_string_free` |
| `avatar_stage_anchors` (the array and its keys) | `avatar_stage_anchors_free`, with the count |
| `avatar_stage_events` (the array and its keys) | `avatar_stage_events_free`, with the count |
| `avatar_stage_render_image` (the pixels) | `avatar_stage_image_free`, with the length |

Anchor names (`"headTop"`, `"face"`, `"ground"`) are static strings and are
never freed. Each free function accepts NULL.

## Platforms

`avatar_stage_create_metal` exists on Apple platforms only, and
`avatar_stage_layer_settings` returns `WRONG_TARGET` on any other stage.
Everything else
builds and runs on macOS, Windows and Linux, where `avatar_stage_create_offscreen`
draws on whatever GPU adapter wgpu finds.

## Verification

The crate's tests call every exported function through the C API on stages
over the stage crate's fake renderer, which needs no GPU, and check the
header's values, statuses and declarations against the Rust side:

```sh
cargo test -p avatar-3d-ffi
```

Tests that make a real stage need a GPU adapter and are ignored by default;
run them where one exists with `-- --ignored`. The panic tests also run in
the release profile the framework build ships, with unwinding panics:

```sh
CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release -p avatar-3d-ffi panic
```

The crate refuses to build with `panic = "abort"`, which would turn every
contained panic into an abort.
