#ifndef AVATAR_STAGE_H
#define AVATAR_STAGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * The 3D stage: a scene of creatures keyed by the host's strings (an
 * agent's id, say), their motion and a clock, drawn with the GPU onto a
 * CAMetalLayer or read back as images. It draws six creature types, mixed
 * freely in one plaza: the small robots ("creature.small-robots" versions 1
 * and 2), the Wild creatures ("creature.wild" versions 3 and 4), the Wild++
 * creatures ("creature.wild-plus" versions 1 and 2), the Pixel critters
 * ("creature.pixel-critters" versions 1 and 2), the Sprouts
 * ("creature.sprouts" versions 1 and 2) and the Knitted toys
 * ("creature.knitted-toys" versions 1 and 2); version 2 of the robots, the
 * Wild++ creatures, the Pixel critters, the Sprouts and the Knitted toys
 * and version 4 of the Wild
 * creatures are the same creature in the colours bit 0 of genome byte
 * 16,002 picks: today's colours when it is 0, the TOG colours when it is
 * 1. Rows of any other
 * type or version are skipped and reported, so the host keeps drawing
 * those creatures in 2D. Only the app links this library;
 * extensions (notification and widget extensions) link only AvatarKit and
 * its AvatarCore, which draws avatars in 2D.
 *
 * THREADS
 *
 * - Create (avatar_stage_create_metal, avatar_stage_create_offscreen) may
 *   run on any thread. It makes the GPU device and pipelines, which takes
 *   up to about 100 ms, so call it on the render thread before starting
 *   the display link, never on the main thread.
 * - Commands (set_creatures, set_state, play, settle, set_view, orbit,
 *   zoom, set_picture, turn_in, resize, set_max_fps, tap, pause, resume)
 *   and reads
 *   (anchors, events, frame_stats, memory_report, picture_margins,
 *   layer_settings) may be called from any thread at any time, also while a
 *   render call runs on another thread. They never wait on a frame, the
 *   GPU, a creature being built or a lock a frame holds; each is meant to
 *   return in well under 1 ms.
 * - Render calls (avatar_stage_render, avatar_stage_render_image) run on
 *   one thread at a time, the host's render thread, driven by its display
 *   link (on the phone, a CADisplayLink on a dedicated thread's run loop,
 *   which also handles layer resizes). A render call made while another
 *   runs returns AVATAR_STAGE_STATUS_BUSY at once instead of waiting.
 *   Render calls may block: for a drawable, a read-back, a device
 *   recovery. Make them off the main thread; a call on the main thread is
 *   not refused, but it is not supported.
 * - avatar_stage_destroy is called once, from any thread, after the host's
 *   last other call on the stage has returned. It cancels creature builds
 *   still queued and waits only for the builds (and the plaza layout)
 *   already running, so it blocks for at most about one creature build.
 *
 * TIME
 *
 * A render call's target_time is seconds on the platform's monotonic
 * media clock: on Apple platforms CADisplayLink.targetTimestamp, on the
 * CACurrentMediaTime base. It is the stage's only clock: motion and events
 * take time from it alone, so motion keeps step with presentation. The
 * first frame after create or resume sets the origin; each later frame
 * advances the stage by its target_time less the previous drawn frame's,
 * clamped to 0..max(0.25, 1.5 / max fps) seconds (0..0.25 s uncapped), so
 * a gap in the host's calls does not jump. A command takes effect at the
 * target time of the first frame drawn after it, and the events it causes
 * carry that time.
 *
 * POSITIONS
 *
 * tap() and anchors() use view points: origin top-left, y down. The scale
 * given with the size is device pixels per point.
 *
 * THE LAYER
 *
 * The stage never sets a property of the CAMetalLayer, on any thread.
 * Setting a layer property off the main thread opens an implicit Core
 * Animation transaction on that thread; when the thread's run loop
 * commits it, Core Animation lays out and displays the window's layer
 * tree there, and a view's drawing then runs off the main thread. So the
 * host sets the layer's properties on the main thread, and the stage only
 * takes drawables (nextDrawable) and presents them, on the render thread:
 *
 * - Before the first render call, and again whenever a render call
 *   returns AVATAR_STAGE_STATUS_LAYER_SETTINGS, the host reads
 *   avatar_stage_layer_settings and sets each of its values on the layer
 *   on the main thread: device, pixelFormat (bgra8Unorm_srgb), opaque,
 *   framebufferOnly, maximumDrawableCount, allowsNextDrawableTimeout and
 *   colorspace. Every other property keeps its default, and
 *   presentsWithTransaction stays NO.
 * - On each layout the host sets drawableSize (the bounds times the
 *   scale) and contentsScale on the main thread, and calls
 *   avatar_stage_resize with the same size and scale, from any thread, for
 *   the camera, anchors and taps. Each frame is drawn at its drawable's
 *   own size, so a resize on its way never draws at a mismatched size.
 *
 * Until the host has set them, render calls return SURFACE_LOST (the
 * layer gives no drawable without a device and a drawable size) or
 * LAYER_SETTINGS. Shading runs in linear light and is encoded to sRGB on
 * write. Over AVATAR_BACKGROUND_TRANSPARENT every frame clears to
 * (0, 0, 0, 0) and stores premultiplied colour, and the layer is not
 * opaque, so the host's own background shows through and the ground
 * shadow blends over it. Over AVATAR_BACKGROUND_OPAQUE the layer is
 * opaque.
 *
 * PAUSE
 *
 * avatar_stage_pause frees the stage's GPU memory (creatures, faces, frame
 * targets) as soon as no frame is in flight: at once, or at the end of the
 * render call running on another thread. The host makes no further call
 * for it. Until avatar_stage_resume, render calls return
 * AVATAR_STAGE_STATUS_PAUSED at once without drawing, anchors are empty
 * and tap hits nothing; commands still queue. Resume rebuilds lazily: the
 * next frames upload what the scene needs, and each creature reappears
 * once rebuilt, in its latest mood.
 *
 * REST
 *
 * avatar_stage_settle brings a creature to a pose that no later frame
 * changes, awake or asleep, and an AVATAR_EVENT_SETTLED event reports the
 * first frame that holds it. Once every creature in view has settled
 * (each of the cast in the plaza, the staged one alone otherwise), the
 * host may stop its display link until its next call that changes the
 * scene: the frame after the gap advances no stage time and counts no
 * dropped frames. A later set_state or play wakes the creature, easing
 * back from the still pose, and so does a speaking level above silence;
 * a settle given while the creature talks waits until the speech has been
 * 0 for half a second. A creature rebuilt for a key at rest shows the
 * rest at once and reports it again. A turn into the fitted view
 * (avatar_stage_turn_in) counts as motion: no frame of it holds still,
 * and a creature at rest reports AVATAR_EVENT_SETTLED again once the
 * turn has ended.
 *
 * INPUTS AND OUTPUTS
 *
 * Strings are NUL-terminated UTF-8. Byte arrays are a pointer and a
 * length. Every input is copied before the call returns; the stage keeps
 * no pointer the caller passed, except the CAMetalLayer, which it retains
 * until avatar_stage_destroy. A NULL input where one is required, or an
 * enum value outside those defined here, returns
 * AVATAR_STAGE_STATUS_INVALID_ARGUMENT; an invalid non-NULL pointer is the
 * caller's error.
 *
 * Every output pointer is cleared first (to NULL or 0, or a zeroed struct)
 * before anything can fail, so after any failure each output given holds
 * NULL or 0. A NULL output pointer is refused with
 * AVATAR_STAGE_STATUS_INVALID_ARGUMENT, and the others given are still
 * cleared. Arrays, strings and pixels returned are allocations of this
 * library, owned by the caller until freed, exactly once, with the
 * matching free function, never with free() or another allocator. No
 * later call changes or frees them. An empty array is returned as NULL
 * and a count of 0.
 *
 * VALUES
 *
 * - Moods, as AvatarCore's calls name them: "neutral", "working",
 *   "happy", "waiting", "blocked", "sad", "sleepy". Any other name returns
 *   AVATAR_STAGE_STATUS_UNKNOWN_MOOD.
 * - Status loops: "working", "waiting", "blocked", "sleepy"; NULL for
 *   none. Any other name returns AVATAR_STAGE_STATUS_INVALID_ARGUMENT.
 * - Reactions: "hello", "ask", "done", "blocked", "poke". Any other name
 *   returns AVATAR_STAGE_STATUS_INVALID_ARGUMENT.
 * - Views, backgrounds, alpha and rests: the uint32_t values defined
 *   below.
 *
 * PANICS
 *
 * A panic inside the library is a bug in it. It never unwinds into the
 * caller: the call returns AVATAR_STAGE_STATUS_PANIC with its outputs
 * cleared, and the stage can still be destroyed.
 *
 * ERRORS
 *
 * After a call returns a status other than OK, avatar_stage_last_error on
 * the same thread says why, in words for a log: which step failed and, for
 * a GPU failure, wgpu's own text.
 */

/* Statuses. 0 to 7 mean what they mean in AvatarCore.h. The comments on
 * the calls below name them without the AVATAR_STAGE_STATUS_ prefix. */
#define AVATAR_STAGE_STATUS_OK 0
/* 1 to 3 are not returned by any call here: a row of set_creatures with an
 * unknown type or version or a wrong genome length is reported as an
 * AVATAR_EVENT_SKIPPED event instead, with the matching reason. */
#define AVATAR_STAGE_STATUS_UNKNOWN_TYPE 1
#define AVATAR_STAGE_STATUS_UNKNOWN_VERSION 2
#define AVATAR_STAGE_STATUS_GENOME_LENGTH 3
#define AVATAR_STAGE_STATUS_UNKNOWN_MOOD 4
#define AVATAR_STAGE_STATUS_INVALID_ARGUMENT 5
/* The renderer failed; or, from create, no GPU device could be made, the
 * device refused the pipelines, or the layer cannot be drawn on.
 * avatar_stage_last_error says which. */
#define AVATAR_STAGE_STATUS_RENDER_ERROR 6
#define AVATAR_STAGE_STATUS_PANIC 7
/* The stage is paused; the render call drew nothing. */
#define AVATAR_STAGE_STATUS_PAUSED 8
/* No frame is due: the size is 0, or the call came too soon for the fps
 * cap. Nothing was drawn or advanced, and no frame counts as dropped. */
#define AVATAR_STAGE_STATUS_NOT_DUE 9
/* The layer gave no drawable this time: a timeout, or a layer with no
 * device or drawable size set yet. Call again at the next frame. */
#define AVATAR_STAGE_STATUS_SURFACE_LOST 10
/* Another render call is running. Nothing changed. */
#define AVATAR_STAGE_STATUS_BUSY 11
/* The GPU device was lost. The next render call makes a new one and
 * rebuilds every creature in its latest mood and status loop; queued
 * commands are kept. */
#define AVATAR_STAGE_STATUS_DEVICE_LOST 12
/* avatar_stage_render on an offscreen stage, avatar_stage_render_image
 * on a layer's stage, or avatar_stage_layer_settings on an offscreen
 * stage. Nothing changed. */
#define AVATAR_STAGE_STATUS_WRONG_TARGET 13
/* The layer's drawable does not match avatar_stage_layer_settings: its
 * device or pixel format is another, because the host has not set the
 * settings on the layer yet, or because the stage made a new GPU device
 * after a lost one. Nothing was drawn or advanced. Read
 * avatar_stage_layer_settings again, set its values on the layer on the
 * main thread (see THE LAYER), and call again at the next frame. */
#define AVATAR_STAGE_STATUS_LAYER_SETTINGS 14

/* What a stage view shows (avatar_stage_set_view). */
#define AVATAR_VIEW_STAGE 0u /* one creature alone, through the stage camera */
#define AVATAR_VIEW_PLAZA 1u /* every creature of the cast; the default */

/* What lies behind the creatures. */
#define AVATAR_BACKGROUND_OPAQUE 0u      /* the red, green, blue sRGB colour */
#define AVATAR_BACKGROUND_TRANSPARENT 1u /* nothing: alpha 0 */

/* How an offscreen stage's images carry alpha under a transparent
 * background; an opaque background gives alpha 255 either way. */
#define AVATAR_ALPHA_PREMULTIPLIED 0u /* sRGB colour times alpha */
#define AVATAR_ALPHA_STRAIGHT 1u      /* sRGB colour; RGB 0 where alpha is 0 */

/* How a settled creature rests (avatar_stage_settle, AvatarEvent.rest). */
#define AVATAR_REST_AWAKE 1u  /* still in its mood's posture, eyes open */
#define AVATAR_REST_ASLEEP 2u /* neutral face, eyes shut, head dropped,
                               * lights dimmed */

/* AvatarEvent.kind. */
#define AVATAR_EVENT_READY 1u           /* key's newly built creature first
                                         * drawn */
#define AVATAR_EVENT_SKIPPED 2u         /* a set_creatures row was skipped */
#define AVATAR_EVENT_COMMAND_DROPPED 3u /* a set_state, play or settle was
                                         * dropped */
#define AVATAR_EVENT_OVERFLOW 4u        /* events were dropped: queue full */
#define AVATAR_EVENT_SETTLED 5u         /* key's creature holds its rest
                                         * still */

/* AvatarEvent.reason, for AVATAR_EVENT_SKIPPED. Rows are checked for their
 * type, then version, then genome length, as AvatarCore checks a stored
 * avatar. */
#define AVATAR_SKIP_UNKNOWN_TYPE 1u    /* none of "creature.small-robots",
                                        * "creature.wild",
                                        * "creature.wild-plus",
                                        * "creature.pixel-critters",
                                        * "creature.sprouts" and
                                        * "creature.knitted-toys" */
#define AVATAR_SKIP_UNKNOWN_VERSION 2u /* not version 1 or 2 of the small
                                        * robots, the Wild++ creatures,
                                        * the Pixel critters, the Sprouts
                                        * or the Knitted toys, or version
                                        * 3 or 4 of the Wild creatures */
#define AVATAR_SKIP_GENOME_LENGTH 3u   /* not 16,384 bytes */
#define AVATAR_SKIP_DUPLICATE_KEY 4u   /* an earlier valid row has the key */

/* AvatarEvent.command, for AVATAR_EVENT_COMMAND_DROPPED. */
#define AVATAR_COMMAND_SET_STATE 1u
#define AVATAR_COMMAND_PLAY 2u
#define AVATAR_COMMAND_SETTLE 3u

/* A stage. Opaque; made by a create call, ended by avatar_stage_destroy. */
typedef struct AvatarStageHandle AvatarStageHandle;

/* One creature for avatar_stage_set_creatures, as the host stores it. */
typedef struct AvatarCreatureSpec {
    const char *key;      /* the host's name for it, such as an agent id */
    const uint8_t *genome; /* genome_len bytes; NULL only when 0 */
    size_t genome_len;
    const char *type;     /* the stored creature type */
    uint32_t version;     /* the stored version of that type */
} AvatarCreatureSpec;

/* A named point of a drawn creature, on screen. */
typedef struct AvatarAnchor {
    char *key;        /* the creature's key; freed by avatar_stage_anchors_free */
    const char *name; /* "headTop", "face" or "ground"; static, never freed */
    float x;          /* view points from the left edge; 0 behind the camera */
    float y;          /* view points down from the top; 0 behind the camera */
    uint8_t visible;  /* 1 in front of the camera and inside the view, else 0 */
} AvatarAnchor;

/* Something the host should know, delivered once by avatar_stage_events.
 * Fields a kind does not use are NULL or 0. */
typedef struct AvatarEvent {
    uint32_t kind;     /* AVATAR_EVENT_* */
    char *key;         /* the creature's key; NULL for an overflow. Freed by
                        * avatar_stage_events_free */
    uint32_t reason;   /* AVATAR_SKIP_*, for a skipped row */
    uint32_t command;  /* AVATAR_COMMAND_*, for a dropped command */
    uint32_t dropped;  /* for an overflow: how many events were dropped,
                        * at most UINT32_MAX */
    uint32_t rest;     /* AVATAR_REST_*, for a settled robot */
    double time;       /* the target_time of the frame the event belongs to:
                        * the frame that first drew the robot (ready) or
                        * its still pose (settled), or whose start applied
                        * the command (skipped, dropped); 0 for an
                        * overflow */
} AvatarEvent;

/* What avatar_stage_frame_stats reports. Each timing series covers the
 * last 120 frames presented or read back, in microseconds rounded to the
 * nearest: its sample count, then nearest-rank p50 and p99 (the
 * ceil(p * n)-th smallest sample) and the largest; all 0 when the count
 * is 0. The counters run from the stage's creation. */
typedef struct AvatarFrameStats {
    /* CPU time of each frame: wall-clock time from the render call's entry
     * to its submit, less the time it waited for the layer's drawable
     * (acquire_*, below). */
    uint32_t cpu_count;
    uint64_t cpu_p50_us;
    uint64_t cpu_p99_us;
    uint64_t cpu_max_us;
    /* 1 when GPU times are reported: the device has timestamp queries and
     * at least one result has arrived. Each frame's time is its scene
     * pass on the GPU, read a few frames later without any call waiting
     * for the GPU; a frame drawn while earlier results are still on their
     * way goes untimed. Otherwise 0, with gpu_count and the GPU times 0. */
    uint8_t gpu_valid;
    uint32_t gpu_count;
    uint64_t gpu_p50_us;
    uint64_t gpu_p99_us;
    uint64_t gpu_max_us;
    /* The time each read-back frame waited for its pixels, apart from its
     * CPU time. Frames presented on a layer add no sample. */
    uint32_t readback_count;
    uint64_t readback_p50_us;
    uint64_t readback_p99_us;
    uint64_t readback_max_us;
    /* Frames the host's calls skipped: each frame whose target_time comes
     * more than 1.5 periods after the previous drawn frame's adds
     * round(gap / period) - 1. The period is 1 / max fps, or 1/60 s
     * uncapped. */
    uint64_t frames_dropped;
    /* set_state and play calls held until their face set was ready. */
    uint64_t held_face_commands;
    /* Faces switched without a blink, a second after they were ready. */
    uint64_t late_face_switches;
    /* The GPU memory the stage estimates it holds, in bytes: robots,
     * faces and frame targets. */
    uint64_t gpu_memory_bytes;
    /* The time each frame presented on a layer waited for the layer's next
     * drawable, apart from its CPU time: when every drawable is still on
     * its way to or on the display, the render call waits here for one to
     * come back. Frames read back add no sample. */
    uint32_t acquire_count;
    uint64_t acquire_p50_us;
    uint64_t acquire_p99_us;
    uint64_t acquire_max_us;
} AvatarFrameStats;

/* What avatar_stage_memory_report reports: the memory the stage holds,
 * in bytes, each figure as its value now (_bytes) and the most it has been
 * since the stage was made (_peak_bytes). The GPU figures are the
 * renderer's own estimate, sampled each time a render call or a pause
 * changes what the renderer holds (robots uploaded, their layers changed,
 * robots given back, a frame submitted, everything released); a peak is
 * the highest of those samples. Layers, targets and meshes together make
 * the estimate AvatarFrameStats.gpu_memory_bytes reports. The CPU figures
 * count texture pixels held on the CPU, which the stage gives up once
 * they are uploaded. */
typedef struct AvatarMemoryReport {
    /* Robot layer storage on the GPU: every robot's array texture with
     * its mip levels, from allocation until it is freed, so a robot's old
     * and new textures both count while its layers are packed anew. */
    uint64_t layers_bytes;
    uint64_t layers_peak_bytes;
    /* Of that storage, the layers holding robots' textures now: without
     * the textures replaced and not freed yet, or the one transparent
     * layer a robot with no texture still takes. */
    uint64_t resident_layers_bytes;
    uint64_t resident_layers_peak_bytes;
    /* The frame targets, and on an offscreen stage the read-back targets:
     * the buffer each frame is read back through and, over a transparent
     * background, the image it is converted into. A layer's stage reads
     * nothing back and has neither. A target held only in the GPU's tile
     * memory, as the multisampled colour and depth are on Apple's GPUs,
     * counts as nothing. */
    uint64_t targets_bytes;
    uint64_t targets_peak_bytes;
    /* The robots' vertex, index and per-frame buffers. */
    uint64_t meshes_bytes;
    uint64_t meshes_peak_bytes;
    /* Every texture pixel held on the CPU: the three figures below
     * together. */
    uint64_t cpu_pixels_bytes;
    uint64_t cpu_pixels_peak_bytes;
    /* Pixels the robots keep in their textures: 0, as the stage uploads
     * them by taking them. */
    uint64_t cpu_robot_pixels_bytes;
    uint64_t cpu_robot_pixels_peak_bytes;
    /* Pixels of textures made on the CPU since the robot was built (the
     * faces of another mood, or every texture redrawn at a new size) that
     * wait for the start of the next drawn frame to be uploaded. */
    uint64_t cpu_stage_pixels_bytes;
    uint64_t cpu_stage_pixels_peak_bytes;
    /* Pixels in finished builds the render thread has not taken yet. */
    uint64_t cpu_worker_pixels_bytes;
    uint64_t cpu_worker_pixels_peak_bytes;
} AvatarMemoryReport;

/* Where the host shows a creature's 2D picture inside the stage view, for
 * avatar_stage_set_picture: the square's top-left corner and its edge, in
 * view points (origin top-left, y down), the units of avatar_stage_tap and
 * avatar_stage_anchors. */
typedef struct AvatarPictureSquare {
    double x;    /* the square's left edge, from the view's left edge */
    double y;    /* the square's top edge, down from the view's top */
    double edge; /* the square's edge; above 0 */
} AvatarPictureSquare;

/* How far a creature's reach extends beyond its picture's square when it
 * is fitted to it (avatar_stage_picture_margins): on each side, as a share
 * of the square's edge, 0 or more. A view that holds the square grown by
 * them, edge * (1 + left + right) wide and edge * (1 + top + bottom)
 * high, keeps the creature in view through everything it does. */
typedef struct AvatarPictureMargins {
    double top;
    double left;
    double right;
    double bottom;
} AvatarPictureMargins;

/* What avatar_stage_layer_settings reports: the values the host sets on a
 * layer stage's CAMetalLayer on the main thread (see THE LAYER), each
 * named after its property. */
typedef struct AvatarLayerSettings {
    /* layer.device: the stage's id<MTLDevice>, such as
     * (__bridge id<MTLDevice>)device or Unmanaged.fromOpaque(device)
     * .takeUnretainedValue(). The stage holds it, so the host never
     * releases it; the layer retains it when set. It stays valid while the
     * stage lives and draws with that device. */
    void *device;
    /* layer.colorspace: a CGColorSpaceRef the stage holds, or NULL to set
     * nil, the layer's default, which reads the drawables as sRGB. NULL
     * for the bgra8Unorm_srgb format. */
    void *colorspace;
    /* layer.pixelFormat: an MTLPixelFormat raw value,
     * MTLPixelFormatBGRA8Unorm_sRGB (81). */
    uint64_t pixel_format;
    /* layer.maximumDrawableCount: 3. */
    uint64_t maximum_drawable_count;
    /* layer.opaque: 1 over an opaque background, 0 over a transparent
     * one. */
    uint8_t opaque;
    /* layer.framebufferOnly: 1. */
    uint8_t framebuffer_only;
    /* layer.allowsNextDrawableTimeout: 0, so a render call waits for a
     * drawable rather than giving up after a second. */
    uint8_t allows_next_drawable_timeout;
} AvatarLayerSettings;

/* The layouts above, on the 64-bit targets the library ships for. The Rust
 * side asserts the same sizes, so a change to either side fails to build. */
#if UINTPTR_MAX == UINT64_MAX
#ifdef __cplusplus
#define AVATAR_STAGE_LAYOUT(test, message) static_assert(test, message)
#else
#define AVATAR_STAGE_LAYOUT(test, message) _Static_assert(test, message)
#endif
AVATAR_STAGE_LAYOUT(sizeof(AvatarCreatureSpec) == 40, "AvatarCreatureSpec is 40 bytes");
AVATAR_STAGE_LAYOUT(sizeof(AvatarAnchor) == 32, "AvatarAnchor is 32 bytes");
AVATAR_STAGE_LAYOUT(sizeof(AvatarEvent) == 40, "AvatarEvent is 40 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarEvent, rest) == 28, "AvatarEvent.rest at 28");
AVATAR_STAGE_LAYOUT(offsetof(AvatarEvent, time) == 32, "AvatarEvent.time at 32");
AVATAR_STAGE_LAYOUT(sizeof(AvatarFrameStats) == 160, "AvatarFrameStats is 160 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarFrameStats, gpu_memory_bytes) == 120,
                    "AvatarFrameStats.gpu_memory_bytes at 120");
AVATAR_STAGE_LAYOUT(offsetof(AvatarFrameStats, acquire_count) == 128,
                    "AvatarFrameStats.acquire_count at 128");
AVATAR_STAGE_LAYOUT(offsetof(AvatarFrameStats, acquire_max_us) == 152,
                    "AvatarFrameStats.acquire_max_us at 152");
AVATAR_STAGE_LAYOUT(sizeof(AvatarMemoryReport) == 128, "AvatarMemoryReport is 128 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarMemoryReport, cpu_worker_pixels_peak_bytes) == 120,
                    "AvatarMemoryReport.cpu_worker_pixels_peak_bytes at 120");
AVATAR_STAGE_LAYOUT(sizeof(AvatarPictureSquare) == 24, "AvatarPictureSquare is 24 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarPictureSquare, edge) == 16,
                    "AvatarPictureSquare.edge at 16");
AVATAR_STAGE_LAYOUT(sizeof(AvatarPictureMargins) == 32, "AvatarPictureMargins is 32 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarPictureMargins, bottom) == 24,
                    "AvatarPictureMargins.bottom at 24");
AVATAR_STAGE_LAYOUT(sizeof(AvatarLayerSettings) == 40, "AvatarLayerSettings is 40 bytes");
AVATAR_STAGE_LAYOUT(offsetof(AvatarLayerSettings, pixel_format) == 16,
                    "AvatarLayerSettings.pixel_format at 16");
AVATAR_STAGE_LAYOUT(offsetof(AvatarLayerSettings, opaque) == 32,
                    "AvatarLayerSettings.opaque at 32");
AVATAR_STAGE_LAYOUT(offsetof(AvatarLayerSettings, allows_next_drawable_timeout) == 34,
                    "AvatarLayerSettings.allows_next_drawable_timeout at 34");
#undef AVATAR_STAGE_LAYOUT
#endif

/* Makes a stage drawing on a CAMetalLayer, which is retained until
 * avatar_stage_destroy. The stage never sets a property of the layer: the
 * host sets them on the main thread from avatar_stage_layer_settings (see
 * THE LAYER). Available on Apple platforms only. layer is the
 * CAMetalLayer as a pointer, such as (__bridge void *)layer or
 * Unmanaged.passUnretained(layer).toOpaque(). width_px and height_px are
 * the drawable's size in device pixels (0 draws nothing until resized)
 * and scale its device pixels per point. background is
 * AVATAR_BACKGROUND_OPAQUE, drawn in the sRGB colour red, green, blue, or
 * AVATAR_BACKGROUND_TRANSPARENT, which ignores them. On success
 * *out_stage receives the stage. Returns INVALID_ARGUMENT for a NULL
 * layer or out_stage, another background value, or a scale that is not
 * finite and above 0; RENDER_ERROR when no GPU device can be made, the
 * device refuses the pipelines, or the layer cannot be drawn on (it is
 * not a CAMetalLayer, or the device is not a Metal one), and
 * avatar_stage_last_error then names the step. See THREADS: make it on
 * the render thread, not the main thread. */
#if defined(__APPLE__)
int32_t avatar_stage_create_metal(void *layer, uint32_t width_px,
                                  uint32_t height_px, double scale,
                                  uint32_t background, uint8_t red,
                                  uint8_t green, uint8_t blue,
                                  AvatarStageHandle **out_stage);
#endif

/* Makes a stage whose frames are read back as images
 * (avatar_stage_render_image), on a GPU device of its own; for headless
 * hosts and tests. As avatar_stage_create_metal otherwise; alpha is
 * AVATAR_ALPHA_PREMULTIPLIED or AVATAR_ALPHA_STRAIGHT, and any other value
 * returns INVALID_ARGUMENT. */
int32_t avatar_stage_create_offscreen(uint32_t width_px, uint32_t height_px,
                                      double scale, uint32_t background,
                                      uint8_t red, uint8_t green,
                                      uint8_t blue, uint32_t alpha,
                                      AvatarStageHandle **out_stage);

/* Ends a stage: cancels queued robot builds, waits only for those already
 * running (at most about one build), and frees everything the stage holds,
 * releasing its CAMetalLayer. Call it once, from any thread, after the last
 * other call on the stage has returned; the stage pointer is invalid after
 * it. NULL is a no-op. Outputs already returned stay valid until freed. */
void avatar_stage_destroy(AvatarStageHandle *stage);

/* Why the last call on the calling thread that returns a status failed: a
 * message naming the call and the reason, such as
 * "avatar_stage_create_metal: no graphics device: no GPU adapter: " and
 * wgpu's text. Returns NULL when that call returned OK, and before any
 * such call on the thread. The message is for logs and its wording may
 * change; branch on the status instead.
 *
 * - Create names the step that failed, with wgpu's own text: the GPU
 *   adapter ("no GPU adapter"), the device ("no GPU device"), the
 *   pipelines ("the GPU pipelines could not be made") or the layer's
 *   surface ("the surface"); for INVALID_ARGUMENT, the argument refused.
 * - A render call gives the renderer's own text for RENDER_ERROR and names
 *   the other statuses.
 * - PANIC gives the panic's message.
 * - Any other failure names its status.
 *
 * Every call that returns a status clears the message as it starts and
 * sets it if it fails. Destroy, the free functions and this call leave it
 * as it is, so freeing a call's outputs before reading it is fine. Each
 * thread has its own; any thread may call this. The returned string is
 * NUL-terminated UTF-8, owned by the caller and freed with
 * avatar_stage_string_free. */
char *avatar_stage_last_error(void);

/* Replaces the cast with count rows. Rows are checked in order for their
 * type, then version, then genome length; the accepted creatures are type
 * "creature.small-robots" versions 1 and 2, type "creature.wild" versions
 * 3 and 4, type "creature.wild-plus" versions 1 and 2, type
 * "creature.pixel-critters" versions 1 and 2, type "creature.sprouts"
 * versions 1 and 2 and type "creature.knitted-toys" versions 1 and 2,
 * each with a 16,384-byte
 * genome. Wild versions 1 and 2 are skipped as unknown versions. A
 * row failing a check is skipped with that reason, and a valid row whose
 * key already has a valid row earlier in the call is skipped as a
 * duplicate, whatever its type. The new cast is the first valid row of
 * each key, in the order
 * given; a key with no valid row is removed and vanishes from the next
 * frame. Each skipped row is reported once as an AVATAR_EVENT_SKIPPED
 * event and never drawn as a default. A key whose row is unchanged keeps
 * its creature and motion; a changed row, a new type or version included,
 * keeps the old creature drawn until the new one is built. Creatures build
 * off the frame thread, and an
 * AVATAR_EVENT_READY event reports each one first drawn.
 *
 * Returns INVALID_ARGUMENT, leaving the cast untouched, for a NULL stage,
 * NULL specs with a nonzero count, a NULL key or type, a NULL genome with
 * a nonzero length, or a key or type that is not UTF-8. Otherwise returns
 * OK, also when rows are skipped. count 0 empties the cast. */
int32_t avatar_stage_set_creatures(AvatarStageHandle *stage,
                                   const AvatarCreatureSpec *specs,
                                   size_t count);

/* Sets a creature's mood and status loop (NULL for none). A mood whose
 * face is not on the GPU yet is held until it is, for at most half a
 * second; a face changes only under a blink. For a key in the cast whose
 * robot is not built yet, the latest call is kept and the robot starts in
 * it. For a key not in the cast the call is dropped and reported as an
 * AVATAR_EVENT_COMMAND_DROPPED event. Returns UNKNOWN_MOOD for an unknown
 * mood; INVALID_ARGUMENT for a NULL stage, key or mood, a key that is not
 * UTF-8, or an unknown status loop. The mood is checked before the loop. */
int32_t avatar_stage_set_state(AvatarStageHandle *stage, const char *key,
                               const char *mood, const char *status_loop);

/* Plays a reaction. One showing a face not on the GPU yet is held as
 * set_state's mood is. For a key whose robot is not built yet, or not in
 * the cast, the call is dropped and reported as an
 * AVATAR_EVENT_COMMAND_DROPPED event. Returns INVALID_ARGUMENT for a NULL
 * stage, key or reaction, a key that is not UTF-8, or an unknown
 * reaction. */
int32_t avatar_stage_play(AvatarStageHandle *stage, const char *key,
                          const char *reaction);

/* Settles a creature into rest, AVATAR_REST_AWAKE or AVATAR_REST_ASLEEP
 * (see REST). With instant 0 a reaction playing finishes first, then the
 * status loop and idle motion fade out and the robot eases into its rest.
 * With instant 1, for hosts under the system's Reduce Motion setting, the
 * next frame draws the still pose of the creature's latest mood without a
 * status loop at once: no blend, no fade, and the face switched without a
 * blink; typically after set_state(key, mood, NULL). When the face it
 * rests with (the mood's awake, the neutral face asleep) is not on the GPU
 * yet, the settle is held as set_state's mood is. Either
 * way an AVATAR_EVENT_SETTLED event follows once the pose is still. Waits
 * behind a held set_state or play of the key. For a key in the cast whose
 * robot is not built yet, the robot starts in the rest; for a key not in
 * the cast the call is dropped and reported as an
 * AVATAR_EVENT_COMMAND_DROPPED event. Returns INVALID_ARGUMENT for a NULL
 * stage or key, a key that is not UTF-8, another rest value, or an instant
 * other than 0 or 1. */
int32_t avatar_stage_settle(AvatarStageHandle *stage, const char *key,
                            uint32_t rest, uint8_t instant);

/* Gives the level of the voice a creature speaks with: its linear amplitude
 * from 0 to 1, where 1.0 is full scale (0 dBov, decibels relative to full
 * scale), the scale WebRTC's
 * audioLevel uses; without WebRTC, the root mean square of the samples in -1
 * to 1. Call it about every 100 ms while the creature speaks, and with 0
 * when the speech stops. The level is clamped to 0..1, and NaN counts as 0.
 * The stage reads it on a loudness scale (-40 dBov silent, -8 dBov the
 * loudest), smooths it, and from that opens the mouth, nods and tilts the
 * head a little and pulses the status lights, over idle motion and any
 * status loop and under any reaction. The mouth shows the opening nearest
 * the smoothed level: the mood's own, half open or fully open. The drawn
 * mood's talking faces are made when the creature first talks, at its
 * current texture size, and until they are on the GPU only the head and the
 * lights move. A Wild, Wild++ or Sprouts creature whose face draws no
 * mouth, or that
 * has no face, makes no talking faces and speaks with the nod alone. A level
 * above silence wakes a creature at rest (see REST).
 * Never held behind other commands. A level for a key whose robot is not
 * built yet, or not in the cast, is dropped without an event. Returns
 * INVALID_ARGUMENT for a NULL stage or key, or a key that is not UTF-8. */
int32_t avatar_stage_set_speaking(AvatarStageHandle *stage, const char *key,
                                  float level);

/* Shows one creature alone (AVATAR_VIEW_STAGE, with its key), or the whole
 * cast (AVATAR_VIEW_PLAZA, which ignores key). A stage view whose key is
 * not in the cast, or not built yet, draws the background only and lists
 * no anchors. A creature in the plaza is built without its stage camera,
 * which takes tens of milliseconds to work out, so a switch from the plaza
 * to a creature already drawn there can take a few frames: a worker works
 * the camera out, and until it has, the frames, anchors and taps stay on
 * the view drawn before. A creature first built while its key is staged
 * comes with its camera. Orbit and zoom are kept across views. Returns
 * INVALID_ARGUMENT for a NULL stage, another view value, or a NULL or
 * non-UTF-8 key for AVATAR_VIEW_STAGE. */
int32_t avatar_stage_set_view(AvatarStageHandle *stage, uint32_t view,
                              const char *key);

/* Turns the stage camera round the creature shown alone: yaw_deg degrees
 * from its front toward the viewer's right, and pitch_deg degrees above the
 * floor, clamped to 0..60. Absolute, and kept for every creature shown
 * alone from then on. Until the first call each creature is seen from its
 * own type's yaw, 11 for a small robot, a Wild++ creature, a Pixel
 * critter, a Sprout or a Knitted toy and 28 for a Wild creature, at pitch
 * 12. The
 * plaza is always seen straight ahead. While a picture square is set
 * (avatar_stage_set_picture) the camera does not move: the fit holds only
 * at the drawing's own view, so the orbit is kept and takes effect once the
 * square is cleared. Returns INVALID_ARGUMENT, changing
 * nothing, for a NULL stage or an angle that is not finite. */
int32_t avatar_stage_orbit(AvatarStageHandle *stage, double yaw_deg,
                           double pitch_deg);

/* Sets the stage camera's distance from the creature shown alone, as a
 * multiple of the distance that frames its whole reach, clamped to 1..4;
 * 1 is the default. Absolute, and for the stage view only. While a picture
 * square is set (avatar_stage_set_picture) the camera does not move: the
 * zoom is kept and takes effect once the square is cleared. Returns
 * INVALID_ARGUMENT, changing nothing, for a NULL stage or a zoom that is
 * not finite. */
int32_t avatar_stage_zoom(AvatarStageHandle *stage, double zoom);

/* Fits the creature shown alone (AVATAR_VIEW_STAGE) to its own 2D picture,
 * which the host shows in *square of the view, or with NULL frames it as
 * before, through the orbit and zoom, exactly as a stage never given a
 * square. The picture is the square avatar_render_image draws for the
 * creature's row in the neutral mood, taken as drawn at the square's edge
 * in device pixels, rounded. With a square, the camera stands on the ray
 * from the middle of the creature's rest pose at its own type's yaw (11
 * degrees, 28 for a Wild creature) and pitch 12, looking back along it, at
 * the stage's field of view, at the distance where the neutral rest pose
 * (its vertices, no shadow) takes the height of the drawing's ink box
 * (everything the neutral drawing paints but its ground shadow) mapped
 * into the square; a lens shift then moves the image so the rest pose takes
 * the box's bottom and horizontal centre. So the creature looks the same
 * wherever the square sits; its width follows the 3D view, a few percent
 * off the drawing's. While the square is set, avatar_stage_orbit and
 * avatar_stage_zoom do not move the camera; they are kept for when it is
 * cleared. Anchors and taps follow the fitted camera, shrunk or not; the
 * plaza is unaffected. A host may size its view smaller than some
 * creature's margins (avatar_stage_picture_margins), such as to fixed
 * margins chosen before the first frame. That creature then draws a
 * little smaller than its picture rather than leaving the view: when its
 * margins need more room on some side than the view leaves round the
 * square, the camera backs off along the same ray, at the same yaw and
 * pitch and placed by the same lens shift, by the least that keeps its
 * whole reach (every pose its reach box samples and its ground shadow)
 * inside the view, its rest pose still standing on the picture's ground
 * line, centred on the ink box. This holds while the picture's feet point,
 * the ink box's bottom at its horizontal centre, lies inside the view;
 * with that point on or outside the view's edge, as with the square partly
 * outside the view, the creature keeps its unshrunk fit. A creature whose
 * margins fit the view keeps its fit exactly. Only in a view shorter than
 * the square can a creature fail to fit at all; it is then framed as
 * without a square. The square holds for every creature shown alone from
 * the next drawn frame on. Returns INVALID_ARGUMENT, changing nothing, for
 * a NULL stage, or a square with a value that is not finite or an edge of
 * 0 or less. */
int32_t avatar_stage_set_picture(AvatarStageHandle *stage,
                                 const AvatarPictureSquare *square);

/* Turns the creature fitted to its picture (avatar_stage_set_picture) in
 * from straight on, as its 2D picture faces, to its fitted view, so a host
 * crossfading from the picture to the stage shows no jump in the
 * creature's angle. Call it when the crossfade from the picture starts;
 * under the system's Reduce Motion setting a host may skip it, and the
 * creature then appears at its fitted view at once. The next drawn frame
 * shows the creature shown alone fitted to its picture from yaw 0 at its
 * type's own pitch (12 degrees); from that frame on the yaw eases to its
 * type's own (11 degrees, 28 for a Wild creature) over the given seconds
 * of stage time, by 3s^2 - 2s^3 of the share s of those seconds gone.
 * Each frame of the turn is a whole fit at its yaw, placed in the square
 * by the same rules as the fit at rest (lens shift, shrink into a small
 * view, the picture's ground point, and framing as without a square where
 * it cannot fit), so the creature keeps its picture's size and place as
 * it turns; from the first frame at or after the end, the view is the
 * fitted view itself, exactly. Anchors and taps follow each frame's
 * camera. The turn counts as motion (see REST): stage time runs through it
 * and no AVATAR_EVENT_SETTLED goes out until it has ended, after which a
 * creature at rest reports it again, so keep the display link running
 * until then. A later call starts the turn again from straight on;
 * clearing the square, or setting another, ends a running turn at once,
 * and setting the same square again does not. The plaza ignores the turn,
 * as it ignores the square. Never waits. Returns INVALID_ARGUMENT,
 * changing nothing, for a NULL stage, when the latest
 * avatar_stage_set_picture set no square, or for seconds that are not
 * finite, above 0 and at most 5; the message (avatar_stage_last_error)
 * says which. */
int32_t avatar_stage_turn_in(AvatarStageHandle *stage, double seconds);

/* How far the creature of key reaches beyond its picture's square when it
 * is fitted to it (see AvatarPictureMargins), for sizing the stage view
 * round the picture. Never waits. When they are known, *out_margins
 * receives them and *out_ready 1; until then *out_margins is all 0 and
 * *out_ready 0, and the first call for a key asks a worker to work them
 * out, as showing the creature alone does, from the next drawn frame. The
 * result arrives in a later render call, so a host waiting for it keeps
 * drawing frames even while every creature is settled. They take about as
 * long as the creature's stage camera.
 *
 * They hold every pose the creature's reach samples (every reaction, loop
 * and mood blend, its reach box's corners standing in for its vertices)
 * and its ground shadow, in every view that holds the square grown by
 * them, wherever the square sits in it and however wide it is: the fitted
 * camera places the square by its lens shift, which leaves the creature's
 * image unchanged. Only the view's height against the square's edge
 * changes the perspective, a little, so they are the most each side needs
 * from the grown square's height to four times it and in the far limit.
 * A key not in the cast, and every key while the stage is paused, has
 * none; a key dropped from the cast forgets the request. Returns
 * INVALID_ARGUMENT for a NULL stage, out_margins or out_ready, or a NULL
 * or non-UTF-8 key. */
int32_t avatar_stage_picture_margins(AvatarStageHandle *stage,
                                     const char *key,
                                     AvatarPictureMargins *out_margins,
                                     uint8_t *out_ready);

/* Sets the frame's size in device pixels and the device pixels per point,
 * for the camera, anchors and taps. Call it whenever the host's layout
 * changes, from any thread; it never waits. A layer's stage sets nothing
 * on the layer: the host sets its drawableSize to the same size itself,
 * on the main thread (see THE LAYER). An offscreen stage reads its next
 * image back at this size. A size of 0 draws nothing
 * (AVATAR_STAGE_STATUS_NOT_DUE) until resized. Returns INVALID_ARGUMENT,
 * changing nothing, for a NULL stage or a scale that is not finite and
 * above 0. */
int32_t avatar_stage_resize(AvatarStageHandle *stage, uint32_t width_px,
                            uint32_t height_px, double scale);

/* Caps the frame rate: a render call less than 1 / fps seconds, less 2 ms,
 * after the previous drawn frame returns AVATAR_STAGE_STATUS_NOT_DUE. 0
 * means uncapped, the default. Returns INVALID_ARGUMENT for a NULL stage. */
int32_t avatar_stage_set_max_fps(AvatarStageHandle *stage, uint32_t fps);

/* Pauses the stage and frees its GPU memory as soon as no frame is in
 * flight (see PAUSE). Never waits. Returns INVALID_ARGUMENT for a NULL
 * stage. */
int32_t avatar_stage_pause(AvatarStageHandle *stage);

/* Resumes a paused stage; the next frames rebuild the creatures (see
 * PAUSE). Returns INVALID_ARGUMENT for a NULL stage. */
int32_t avatar_stage_resume(AvatarStageHandle *stage);

/* Finds the creature at (x, y) in view points in the latest drawn frame,
 * using that frame's size and camera, and queues a "poke" reaction for it.
 * Each part of a drawn small robot, Wild++ creature, Pixel critter, Sprout
 * or Knitted toy is hit
 * within the outline of its bounding box as posed in that frame; a Wild
 * creature's body and limbs
 * are hit within the outlines of the boxes round small groups of their
 * triangles as posed. Where outlines overlap, the part nearest the
 * camera wins, and the ground shadow is never hit. On a hit, *out_key
 * receives the creature's key, freed with avatar_stage_string_free; on a
 * miss, before the first frame and while paused it stays NULL, and the
 * call returns OK. Returns INVALID_ARGUMENT for a NULL stage or out_key,
 * or a coordinate that is not finite. */
int32_t avatar_stage_tap(AvatarStageHandle *stage, double x, double y,
                         char **out_key);

/* Frees a key returned by avatar_stage_tap or a message returned by
 * avatar_stage_last_error. NULL is a no-op. */
void avatar_stage_string_free(char *key);

/* Each drawn creature's "headTop", "face" and "ground" anchors in the
 * latest drawn frame, at that frame's pose, projected through its camera,
 * in view points. There is no test for one robot hiding another's anchor;
 * the stage view lists only the creature shown. Empty before the first
 * frame and while paused. *out_anchors receives *out_count anchors, freed
 * with avatar_stage_anchors_free. Returns INVALID_ARGUMENT for a NULL
 * stage, out_anchors or out_count. */
int32_t avatar_stage_anchors(AvatarStageHandle *stage,
                             AvatarAnchor **out_anchors, size_t *out_count);

/* Frees anchors returned by avatar_stage_anchors, with the count returned
 * with them, keys included. NULL is a no-op. */
void avatar_stage_anchors_free(AvatarAnchor *anchors, size_t count);

/* Takes every event waiting, oldest first. Each event goes to exactly one
 * caller, whichever threads call. At most 256 wait; when more come, the
 * oldest are dropped, and their number comes first in the next batch as an
 * AVATAR_EVENT_OVERFLOW event. *out_events receives *out_count events,
 * freed with avatar_stage_events_free. Returns INVALID_ARGUMENT for a NULL
 * stage, out_events or out_count. */
int32_t avatar_stage_events(AvatarStageHandle *stage,
                            AvatarEvent **out_events, size_t *out_count);

/* Frees events returned by avatar_stage_events, with the count returned
 * with them, keys included. NULL is a no-op. */
void avatar_stage_events_free(AvatarEvent *events, size_t count);

/* Fills *out_stats with the statistics the latest drawn frame published.
 * Wall-clock times are used here and nowhere else. Returns
 * INVALID_ARGUMENT for a NULL stage or out_stats. */
int32_t avatar_stage_frame_stats(AvatarStageHandle *stage,
                                 AvatarFrameStats *out_stats);

/* Fills *out_report with the memory the stage holds now and at its peaks
 * (see AvatarMemoryReport). Returns INVALID_ARGUMENT for a NULL stage or
 * out_report. */
int32_t avatar_stage_memory_report(AvatarStageHandle *stage,
                                   AvatarMemoryReport *out_report);

/* Fills *out_settings with the values the host sets on a layer stage's
 * CAMetalLayer, on the main thread: before the first render call, and
 * again whenever a render call returns LAYER_SETTINGS, as after a lost
 * device, when the stage draws with a new device (see THE LAYER). A read:
 * it never waits, so the host can call it on the main thread just before
 * setting the values. Returns WRONG_TARGET on an offscreen stage, and
 * INVALID_ARGUMENT for a NULL stage or out_settings; on any status but OK
 * *out_settings is zeroed. */
int32_t avatar_stage_layer_settings(AvatarStageHandle *stage,
                                    AvatarLayerSettings *out_settings);

/* Draws a frame at target_time and presents it on the layer. Statuses:
 * OK (presented), PAUSED, NOT_DUE, SURFACE_LOST, LAYER_SETTINGS,
 * DEVICE_LOST and RENDER_ERROR as defined above; BUSY when another render
 * call runs; WRONG_TARGET on an offscreen stage; INVALID_ARGUMENT for a
 * NULL stage or a target_time that is not finite. BUSY, WRONG_TARGET and
 * INVALID_ARGUMENT change nothing and take no command. Once a frame has
 * started, its commands and time stand even if presenting it fails, so a
 * retry at the same target_time advances nothing. See THREADS: one render
 * thread, not the main thread. */
int32_t avatar_stage_render(AvatarStageHandle *stage, double target_time);

/* Draws a frame at target_time and reads it back: *out_width x *out_height
 * pixels of sRGB RGBA8, rows top first, tightly packed, *out_len =
 * width * height * 4 bytes, in the alpha chosen at creation. The pixels are
 * freed with avatar_stage_image_free and the length returned with them.
 * Statuses as avatar_stage_render, with WRONG_TARGET on a layer's stage,
 * and INVALID_ARGUMENT also for a NULL output; on any status but OK the
 * outputs are NULL and 0. */
int32_t avatar_stage_render_image(AvatarStageHandle *stage,
                                  double target_time, uint8_t **out_pixels,
                                  size_t *out_len, uint32_t *out_width,
                                  uint32_t *out_height);

/* Frees pixels returned by avatar_stage_render_image, with exactly the
 * length returned with them. NULL is a no-op. */
void avatar_stage_image_free(uint8_t *pixels, size_t len);

#ifdef __cplusplus
}
#endif

#endif
