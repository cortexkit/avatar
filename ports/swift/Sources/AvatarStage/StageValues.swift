import AvatarKit
import Foundation
#if canImport(Metal) && canImport(QuartzCore)
import Metal
import QuartzCore
#endif

/// A status other than OK from the stage library (`AvatarStage.h`), thrown
/// by every `Stage` call that gets one. Statuses 1 to 3 of the header are
/// never returned: a `setCreatures` row refused for its type, version or
/// genome length arrives as a `StageEvent.skipped` event instead.
///
/// `renderFailed` and `panic` carry the library's own account of the
/// failure (`avatar_stage_last_error`): the call, the step that failed and,
/// for a GPU failure, wgpu's text. It is for logs; its wording may change.
/// `description` and `localizedDescription` include it.
public enum StageError: Error, Equatable, Sendable {
    /// A mood the stage does not know (status 4).
    case unknownMood
    /// A malformed argument: a string holding a NUL byte, a value that is
    /// not finite, a scale not above 0 (status 5). Nothing changed.
    case invalidArgument
    /// The renderer failed; from a create call, no GPU device could be
    /// made, the device refused the pipelines, or the layer cannot be drawn
    /// on (status 6). The message names the step and gives wgpu's reason,
    /// such as "avatar_stage_create_metal: no graphics device: no GPU
    /// device: ...".
    case renderFailed(String)
    /// A bug in the library. The panic did not unwind into the app, and the
    /// stage can still be released (status 7). The message gives the
    /// panic's own message.
    case panic(String)
    /// The stage is paused; the render call drew nothing (status 8).
    case paused
    /// No frame is due: the size is 0, or the call came too soon for the
    /// frame rate cap. Nothing was drawn or advanced (status 9).
    case notDue
    /// The layer gave no drawable this time: a timeout, or a layer with no
    /// device or drawable size set yet. Render again at the next frame
    /// (status 10).
    case surfaceLost
    /// Another render call is running. Nothing changed (status 11).
    case busy
    /// The GPU device was lost. The next render call makes a new one and
    /// rebuilds every creature in its latest mood and status loop (status
    /// 12).
    case deviceLost
    /// `render` on an offscreen stage, `renderImage` on a layer's stage, or
    /// `layerSettings` on an offscreen stage (status 13). Nothing changed.
    case wrongTarget
    /// The layer's drawable does not match `Stage.layerSettings()`: its
    /// device or pixel format is another, because the app has not set the
    /// settings on the layer yet, or because the stage made a new GPU
    /// device after a lost one. Nothing was drawn or advanced. Read
    /// `layerSettings()` again, apply it to the layer on the main thread,
    /// and render again at the next frame (status 14).
    case layerSettings
    /// The library returned success with an output it cannot have meant,
    /// such as an image whose length is not width × height × 4, or a value
    /// this wrapper does not know. The library and this wrapper ship
    /// together, so this means a mismatched pair.
    case invalidResponse
    /// A status this wrapper does not know.
    case unknownStatus(Int32)
}

extension StageError: CustomStringConvertible, LocalizedError {
    /// The case, with the library's message for `renderFailed` and `panic`.
    public var description: String {
        switch self {
        case .unknownMood: return "unknown mood"
        case .invalidArgument: return "invalid argument"
        case .renderFailed(let message): return "render failed: \(message)"
        case .panic(let message): return "panic in the stage library: \(message)"
        case .paused: return "the stage is paused"
        case .notDue: return "no frame is due"
        case .surfaceLost: return "the surface was lost"
        case .busy: return "another render call is running"
        case .deviceLost: return "the GPU device was lost"
        case .wrongTarget: return "the stage renders to the other target"
        case .layerSettings: return "the layer's drawable does not match the stage's layer settings"
        case .invalidResponse: return "the stage library returned an output this wrapper cannot read"
        case .unknownStatus(let status): return "unknown status \(status)"
        }
    }

    /// The same text as `description`, so `localizedDescription` carries it.
    public var errorDescription: String? { description }
}

/// A creature the stage shows, as the host stores it: the agent record's
/// genome, type and version, under the host's own key (such as the agent's
/// id). The types drawn in 3D are `creature.small-robots` at versions 1 to
/// 4, `creature.wild` at versions 3 to 5, `creature.wild-plus` at versions
/// 1 to 3, `creature.pixel-critters` at versions 1 to 3,
/// `creature.sprouts` at versions 1 to 3 and `creature.knitted-toys` at
/// versions 1 to 3, each with a 16,384-byte genome; any other row is
/// skipped and reported.
public struct CreatureSpec: Equatable, Sendable {
    public var key: String
    public var genome: [UInt8]
    public var type: String
    public var version: UInt32

    public init(key: String, genome: [UInt8], type: String, version: UInt32) {
        self.key = key
        self.genome = genome
        self.type = type
        self.version = version
    }
}

/// A status loop a creature plays while it holds a status.
public enum StatusLoop: String, CaseIterable, Equatable, Sendable {
    case working
    case waiting
    case blocked
    case sleepy
}

/// A one-off reaction a creature plays.
public enum Reaction: String, CaseIterable, Equatable, Sendable {
    case hello
    case ask
    case done
    case blocked
    case poke
}

/// What lies behind the creatures.
public enum StageBackground: Equatable, Sendable {
    /// An opaque sRGB colour; images have alpha 255 everywhere.
    case opaque(red: UInt8, green: UInt8, blue: UInt8)
    /// Nothing: every frame clears to (0, 0, 0, 0), so the host's own
    /// background shows through and the ground shadow blends over it.
    case transparent
}

/// What the stage shows.
public enum StageView: Equatable, Sendable {
    /// One creature alone, through the stage camera that `orbit` and `zoom`
    /// move. A key not in the cast, or not built yet, shows the background
    /// only and lists no anchors. A creature already drawn in the plaza
    /// shows a few frames after the switch, once its stage camera is worked
    /// out; the view drawn before stays until then.
    case stage(key: String)
    /// Every creature of the cast, laid out side by side and seen straight
    /// ahead. The default.
    case plaza
}

/// A named point of a drawn creature, in view points: origin top-left,
/// y down.
public struct StageAnchor: Equatable, Sendable {
    /// The creature's key.
    public let key: String
    /// `"headTop"`, `"face"` or `"ground"`.
    public let name: String
    /// View points from the left edge; 0 behind the camera.
    public let x: Float
    /// View points down from the top; 0 behind the camera.
    public let y: Float
    /// In front of the camera and inside the view. There is no test for one
    /// creature hiding another's anchor.
    public let visible: Bool
}

/// Where the host shows a creature's 2D picture inside the stage view, for
/// `Stage.setPicture(_:)`: the square's top-left corner and its edge, in
/// view points (origin top-left, y down), the units of `Stage.tap(x:y:)`
/// and `Stage.anchors()`.
public struct StagePictureSquare: Equatable, Sendable {
    /// The square's left edge, in view points from the view's left edge.
    public var x: Double
    /// The square's top edge, in view points down from the view's top.
    public var y: Double
    /// The square's edge in view points; above 0.
    public var edge: Double

    /// The square with its top-left corner at (`x`, `y`) and `edge` points
    /// on a side.
    public init(x: Double, y: Double, edge: Double) {
        self.x = x
        self.y = y
        self.edge = edge
    }
}

/// How far a creature's reach extends beyond its picture's square when it
/// is fitted to it (`Stage.pictureMargins(key:)`): on each side, as a
/// share of the square's edge, 0 or more. A view that holds the square
/// grown by them, `edge * (1 + left + right)` wide and
/// `edge * (1 + top + bottom)` high, keeps the creature in view through
/// everything it does, wherever the square sits in it and however wide it
/// is.
public struct StagePictureMargins: Equatable, Sendable {
    /// Above the square.
    public let top: Double
    /// Left of the square.
    public let left: Double
    /// Right of the square.
    public let right: Double
    /// Below the square.
    public let bottom: Double
}

/// Why a `setCreatures` row was skipped. Rows are checked for their type,
/// then version, then genome length, as AvatarKit checks a stored avatar.
public enum SkipReason: Equatable, Sendable {
    /// None of `creature.small-robots`, `creature.wild`, `creature.wild-plus`,
    /// `creature.pixel-critters`, `creature.sprouts` and
    /// `creature.knitted-toys`.
    case unknownType
    /// Not version 1 to 4 of the small robots, version 1, 2 or 3 of the
    /// Wild++ creatures, the Pixel critters, the Sprouts or the Knitted
    /// toys, or version 3, 4 or 5 of the Wild creatures.
    case unknownVersion
    /// Not 16,384 bytes.
    case genomeLength
    /// An earlier valid row in the same call has the key.
    case duplicateKey
}

/// A call the stage dropped.
public enum DroppedCommand: Equatable, Sendable {
    /// `setState` for a key not in the cast.
    case setState
    /// `play` for a key not in the cast or whose robot is not built yet.
    case play
    /// `settle` for a key not in the cast.
    case settle
}

/// How a settled creature rests (`Stage.settle`).
public enum Rest: Equatable, Sendable {
    /// Still in its mood's posture, with the eyes open.
    case awake
    /// Asleep: the neutral face with its eyes shut, whatever the mood, the
    /// head dropped, the arms slack and the lights dimmed. The mood's own
    /// face comes back on waking.
    case asleep
}

/// Something the host should know, delivered once by `Stage.events()`.
/// `time` is the target time of the frame the event belongs to.
public enum StageEvent: Equatable, Sendable {
    /// The key's newly built robot was drawn for the first time: on first
    /// build, after its row changed, after `resume` and after a lost device.
    case ready(key: String, time: Double)
    /// A `setCreatures` row was skipped and is not drawn.
    case skipped(key: String, reason: SkipReason, time: Double)
    /// A `setState`, `play` or `settle` was dropped.
    case commandDropped(key: String, command: DroppedCommand, time: Double)
    /// The key's robot holds its rest: no later frame draws it otherwise
    /// until a `setState` or `play` wakes it. Once per `settle`, at the
    /// first frame that draws the still pose, and again when a robot
    /// rebuilt for the key first holds its rest. Once every creature in
    /// view has settled, the host may stop its display link until its next
    /// call that changes the scene.
    case settled(key: String, rest: Rest, time: Double)
    /// More than 256 events waited, and this many of the oldest were
    /// dropped. It comes first in the batch after the drop.
    case overflow(dropped: UInt32)
}

/// One timing series of `StageFrameStats`, in microseconds rounded to the
/// nearest, over the last 120 frames presented or read back.
public struct StageTiming: Equatable, Sendable {
    /// How many frames the series holds.
    public let count: UInt32
    /// The nearest-rank median: the ⌈0.5 × count⌉-th smallest sample.
    public let p50Us: UInt64
    /// The ⌈0.99 × count⌉-th smallest sample.
    public let p99Us: UInt64
    /// The largest sample.
    public let maxUs: UInt64
}

/// What `Stage.frameStats()` reports, as the latest drawn frame published
/// it. Wall-clock time is used here and nowhere else: motion and events take
/// their time from `render`'s target time alone.
public struct StageFrameStats: Equatable, Sendable {
    /// CPU time of each frame: wall-clock time from the render call's entry
    /// to its submit, less the time it waited for the layer's drawable
    /// (`acquire`).
    public let cpu: StageTiming
    /// GPU times of frames' scene passes, from timestamp queries, read a
    /// few frames late without any call waiting for the GPU; a frame drawn
    /// while earlier results are still on their way goes untimed. `nil`
    /// when the device has no timestamp queries (as on the iOS simulator)
    /// or no result has arrived.
    public let gpu: StageTiming?
    /// The time each read-back frame waited for its pixels, apart from its
    /// CPU time. Frames presented on a layer add no sample.
    public let readback: StageTiming
    /// Frames the host's calls skipped since creation: each frame whose
    /// target time comes more than 1.5 periods after the previous drawn
    /// frame's adds round(gap / period) − 1. The period is 1 / max fps, or
    /// 1/60 s uncapped.
    public let framesDropped: UInt64
    /// `setState` and `play` calls held until their face was ready.
    public let heldFaceCommands: UInt64
    /// Faces switched without a blink, a second after they were ready.
    public let lateFaceSwitches: UInt64
    /// The GPU memory the stage estimates it holds, in bytes: robots, faces
    /// and frame targets.
    public let gpuMemoryBytes: UInt64
    /// The time each frame presented on a layer waited for the layer's next
    /// drawable, apart from its CPU time: when every drawable is still on
    /// its way to or on the display, the render call waits here for one to
    /// come back. Frames read back add no sample.
    public let acquire: StageTiming
}

/// One figure of `StageMemoryReport`, in bytes.
public struct StageMemoryFigure: Equatable, Sendable {
    /// The figure now.
    public let bytes: UInt64
    /// The most it has been since the stage was made.
    public let peakBytes: UInt64
}

/// What `Stage.memoryReport()` reports: the memory the stage holds, each
/// figure now and at its peak since the stage was made. The GPU figures are
/// the renderer's own estimate, sampled each time a render call or a pause
/// changes what the renderer holds; a peak is the highest of those samples.
/// `layers`, `targets` and `meshes` together make the estimate
/// `StageFrameStats.gpuMemoryBytes` reports. The CPU figures count texture
/// pixels held on the CPU, which the stage gives up once they are uploaded.
public struct StageMemoryReport: Equatable, Sendable {
    /// Robot layer storage on the GPU: every robot's array texture with its
    /// mip levels, from allocation until it is freed, so a robot's old and
    /// new textures both count while its layers are packed anew.
    public let layers: StageMemoryFigure
    /// Of that storage, the layers holding robots' textures now: without the
    /// textures replaced and not freed yet, or the one transparent layer a
    /// robot with no texture still takes.
    public let residentLayers: StageMemoryFigure
    /// The frame targets, and on an offscreen stage the read-back targets:
    /// the buffer each frame is read back through and, over a transparent
    /// background, the image it is converted into. A layer's stage reads
    /// nothing back and has neither. A target held only in the GPU's tile
    /// memory, as the multisampled colour and depth are on Apple's GPUs,
    /// counts as nothing.
    public let targets: StageMemoryFigure
    /// The robots' vertex, index and per-frame buffers.
    public let meshes: StageMemoryFigure
    /// Every texture pixel held on the CPU: the three figures below
    /// together.
    public let cpuPixels: StageMemoryFigure
    /// Pixels the robots keep in their textures: 0, as the stage uploads
    /// them by taking them.
    public let cpuRobotPixels: StageMemoryFigure
    /// Pixels of textures made on the CPU since the robot was built (the
    /// faces of another mood, or every texture redrawn at a new size) that
    /// wait for the start of the next drawn frame to be uploaded.
    public let cpuStagePixels: StageMemoryFigure
    /// Pixels in finished builds the render thread has not taken yet.
    public let cpuWorkerPixels: StageMemoryFigure
}

/// A frame read back from an offscreen stage.
public struct StageImage: Equatable, Sendable {
    public let widthPx: UInt32
    public let heightPx: UInt32
    /// The alpha form chosen when the stage was made. Over an opaque
    /// background every pixel has alpha 255.
    public let alpha: AvatarImage.Alpha
    /// Exactly `widthPx × heightPx × 4` bytes of sRGB RGBA8: R, G, B, A for
    /// each pixel, rows top first, each row left to right, with no padding.
    public let pixels: [UInt8]
}

#if canImport(Metal) && canImport(QuartzCore)
/// The values the app sets on a layer stage's `CAMetalLayer`, on the main
/// thread, as `Stage.layerSettings()` reads them: before the first
/// `render`, and again whenever `render` throws `StageError.layerSettings`.
/// Each is named after the layer property it is for. Every other property
/// keeps its default (`presentsWithTransaction` stays false), except
/// `drawableSize` (the bounds times the scale) and `contentsScale`, which
/// the app sets on each layout.
///
/// The stage itself never sets a property of the layer, on any thread:
/// setting one off the main thread opens an implicit Core Animation
/// transaction on that thread, and when the thread's run loop commits it,
/// Core Animation lays out and displays the window's layers there, so a
/// view's `draw(_:)` runs off the main thread. The stage only takes the
/// layer's drawables and presents them.
public struct StageLayerSettings: @unchecked Sendable {
    // @unchecked: the device and the colour space are immutable objects
    // the stage holds, which Metal and Core Graphics let any thread use.

    /// `device`: the GPU device the stage draws with.
    public let device: any MTLDevice
    /// `pixelFormat`: `.bgra8Unorm_srgb`, so the stage's linear-light
    /// shading is encoded to sRGB on write.
    public let pixelFormat: MTLPixelFormat
    /// `isOpaque`: true over an opaque background; false over a
    /// transparent one, whose premultiplied pixels show what lies behind
    /// the layer.
    public let isOpaque: Bool
    /// `framebufferOnly`: true, as the stage only renders into the
    /// drawables.
    public let framebufferOnly: Bool
    /// `maximumDrawableCount`: 3.
    public let maximumDrawableCount: Int
    /// `allowsNextDrawableTimeout`: false, so a render call waits for a
    /// drawable to come back rather than giving up after a second.
    public let allowsNextDrawableTimeout: Bool
    /// `colorspace`: nil, the layer's default, which reads the drawables
    /// as sRGB.
    public let colorspace: CGColorSpace?

    /// Sets every value on `layer`. Call it on the main thread, and leave
    /// the layer's other properties to the app's layout.
    @MainActor
    public func apply(to layer: CAMetalLayer) {
        layer.device = device
        layer.pixelFormat = pixelFormat
        layer.isOpaque = isOpaque
        layer.framebufferOnly = framebufferOnly
        layer.maximumDrawableCount = maximumDrawableCount
        layer.allowsNextDrawableTimeout = allowsNextDrawableTimeout
        layer.colorspace = colorspace
    }
}
#endif
