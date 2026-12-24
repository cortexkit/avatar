# Wild++ creatures on lavapipe

Reference frames of two Wild++ creatures drawn by the 3D stage on lavapipe, Mesa's software Vulkan driver, for a host's Linux tests to compare its own frames with:

- `wild-port-0005-neutral-192.png`
- `wild-port-0005-neutral-320.png`
- `wild-port-0005-working-192.png`
- `wild-port-0005-working-320.png`
- `wild-port-0005-blocked-192.png`
- `wild-port-0005-blocked-320.png`
- `wild-port-0031-neutral-192.png`
- `wild-port-0031-neutral-320.png`
- `wild-port-0031-working-192.png`
- `wild-port-0031-working-320.png`
- `wild-port-0031-blocked-192.png`
- `wild-port-0031-blocked-320.png`

Each is RGBA, 8 bits a channel, sRGB, rows top first, on a transparent background, with its colour **premultiplied** by alpha (`encode(c)·a`), as the stage stores it in a host's texture. PNG readers take PNG colour to be straight, so compare the bytes; do not composite them as a PNG.

## How each was made

The genome is the wild reference genome of the same name in `vectors/wild/`, drawn as `creature.wild-plus` version 1 (`CreatureSpec::wild_plus`) under its own name as the key, whatever version its corpus row pins, and the `blocked` frames at version 3, which draws the Blocked mood as worried waiting rather than anger. Each frame is drawn by a stage of its own, made with `WgpuRenderer::texture_with_device` for `Rgba8UnormSrgb` over `Background::Transparent` and `Stage::new` at the frame's size, scale 1, with `StageOptions { build: BuildMode::Inline, build_threads: 1 }`, then given `set_creatures` with the one creature and `set_view(StageView::Stage { key })` before any render call. The creature is drawn from the first frame, through the stage camera a creature shown alone starts with.

- `neutral`: one call, `render_to_texture(100.0, ..)`, which is stage time 0.
- `working`: `set_state(key, Mood::Working, Some(StatusLoop::Working))` before any render call, then 10 calls at target times 100.0 + 0.2·i for i = 0 to 9; the last, at stage time 1.8 s, is the frame. The loop has faded in by then.
- `blocked`: `set_state(key, Mood::Blocked, None)` before any render call, then the same 10 calls; the last, at stage time 1.8 s, is the frame. The mood has blended in by then.

The texture was then copied out.

Drawn on llvmpipe (LLVM 20.1.2, 256 bits): driver llvmpipe, Mesa 25.2.8-0ubuntu0.24.04.5 (LLVM 20.1.2).

## Tolerance

A frame drawn elsewhere matches one of these when **at most 3.25% of its pixels have any channel more than 4/255 off**; every other pixel has no channel more than 4/255 off.

Measured on these frames, as the share of a frame's pixels with a channel more than N levels off, worst frame of the twelve:

| Drawn on | N = 0 | 1 | 2 | 4 | 8 | 16 | 32 | 64 |
|---|---|---|---|---|---|---|---|---|
| lavapipe again, in another run | 0% | 0% | 0% | 0% | 0% | 0% | 0% | 0% |
| Apple Paravirtual device, Metal | 6.963% | 1.950% | 1.454% | 0.914% | 0.486% | 0.182% | 0.068% | 0.005% |

lavapipe of the same version drew every frame byte for byte the same. Most pixels a GPU draws differently are a level or two off; the tolerance allows about three and a half times the share the Apple GPU had more than 4 levels off, as the tolerance of the small robots' frames in `vectors/robots-3d-frames/` does theirs. Another GPU or driver may need more.

## Minting

The mint draws every frame on lavapipe and writes the frames and this README, so none of them is edited by hand:

    UPDATE_WILD_PLUS_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu wild_plus_frames::mint_wild_plus_reference_frames -- --exact --ignored --nocapture

`wild_plus_frames::the_wild_plus_reference_frames_match_lavapipe` draws them again offscreen and checks them against the tolerance wherever lavapipe is present, and says it skipped otherwise. It needs a GPU adapter, so it is ignored by default:

    cargo test -p cortexkit-avatar-3d-stage --test gpu wild_plus_frames::the_wild_plus_reference_frames_match_lavapipe -- --exact --ignored --nocapture
