#if canImport(AvatarStageCore)
import AvatarKit
import AvatarStageCore
#if canImport(QuartzCore)
import QuartzCore
#endif
#if canImport(Metal)
import Metal
#endif

/// The 3D stage: a scene of creatures keyed by the host's strings (an
/// agent's id, say), their motion and a clock, drawn with the GPU onto a
/// `CAMetalLayer` or read back as images. It draws six creature types,
/// mixed freely in one plaza: the small robots (`creature.small-robots`
/// versions 1 and 2), the Wild creatures (`creature.wild` versions 3 and
/// 4), the Wild++ creatures (`creature.wild-plus` versions 1 and 2), the
/// Pixel critters (`creature.pixel-critters` versions 1 and 2), the Sprouts
/// (`creature.sprouts` versions 1 and 2) and the Knitted toys
/// (`creature.knitted-toys` versions 1 and 2). Version 2 of the robots, the
/// Wild++ creatures, the Pixel critters, the Sprouts and the Knitted toys
/// and version 4 of the Wild creatures draw the same creature as the
/// version before it, in the colours bit 0 of genome byte 16,002 picks
/// (today's colours when it is 0, the TOG colours when it is 1). Rows of
/// any other type or version are skipped and reported, so the app keeps
/// drawing those creatures in 2D.
///
/// Only the app links this library (the `AvatarStage` product). Extensions,
/// such as notification and widget extensions, link only `AvatarKit`, which
/// draws avatars in 2D and never depends on this one.
///
/// Each call wraps one function of the C header `AvatarStage.h`, whose
/// comments and `crates/avatar-3d-ffi/README.md` give the full contract.
/// Every call that gets a status other than OK throws it as a `StageError`;
/// nothing a call refuses changes the stage.
///
/// ## Threads
///
/// - Making a stage may run on any thread. It makes the GPU device and
///   pipelines, which takes up to about 100 ms, so on the phone make it on
///   the render thread before starting the display link, never on the main
///   thread.
/// - Commands (`setCreatures`, `setState`, `play`, `settle`, `setSpeaking`,
///   `setView`, `orbit`, `zoom`, `setPicture`, `turnIn`, `resize`,
///   `setMaxFps`, `tap`, `pause`, `resume`) and
///   reads (`anchors`, `events`, `frameStats`, `memoryReport`,
///   `pictureMargins`, `layerSettings`) may be
///   called from any thread at any time, also while a render call runs on
///   another thread. They never wait on a frame, the GPU, a robot being
///   built or a lock a frame holds; each is meant to return in well under
///   1 ms.
/// - Render calls (`render`, `renderImage`) run on one thread at a time:
///   the host's render thread, driven by its display link (on the phone, a
///   `CADisplayLink` on a dedicated thread's run loop, which also handles
///   layer resizes). A render call made while another runs throws
///   `StageError.busy` at once instead of waiting. Render calls may block,
///   for a drawable, a read-back or a device recovery, so make them off the
///   main thread; a call on the main thread is not refused, but it is not
///   supported.
/// - Releasing the last reference ends the stage: `deinit` calls
///   `avatar_stage_destroy`, which cancels the robot builds still queued and
///   waits only for the builds (and the plaza layout) already running, so it
///   blocks for at most about one robot build. It may run on any thread;
///   release the last reference off the main thread if that wait matters.
///   A call in progress holds its own reference, so the stage is never
///   destroyed under one.
///
/// ## Time
///
/// A render call's `targetTime` is seconds on the platform's monotonic
/// media clock: `CADisplayLink.targetTimestamp`, on the `CACurrentMediaTime`
/// base. It is the stage's only clock: motion and events take their time
/// from it alone, so motion keeps step with presentation. The first frame
/// after the stage is made or resumed sets the origin; each later frame
/// advances the stage by its target time less the previous drawn frame's,
/// clamped to 0...max(0.25, 1.5 / max fps) seconds (0...0.25 s uncapped),
/// so a gap in the host's calls does not jump. A command takes effect at the
/// target time of the first frame drawn after it, and the events it causes
/// carry that time.
///
/// ## Positions
///
/// `tap` and `anchors` use view points: origin top-left, y down. The
/// `scale` given with the size is device pixels per point.
///
/// ## The layer
///
/// The stage never sets a property of the `CAMetalLayer`, on any thread.
/// Setting a layer property off the main thread opens an implicit Core
/// Animation transaction on that thread; when the thread's run loop
/// commits it, Core Animation lays out and displays the window's layers
/// there, and a view's `draw(_:)` runs off the main thread. So the app sets
/// the layer's properties on the main thread, and the stage only takes
/// drawables and presents them, on the render thread:
///
/// - Before the first `render`, and again whenever `render` throws
///   `StageError.layerSettings`, the app reads `layerSettings()` and
///   applies it to the layer on the main thread
///   (`StageLayerSettings.apply(to:)`): the stage's device, pixel format
///   `bgra8Unorm_srgb`, opacity, `framebufferOnly`, three drawables, no
///   drawable timeout and a nil colour space.
/// - On each layout the app sets the layer's `drawableSize` (its bounds
///   times the scale) and `contentsScale` on the main thread, and calls
///   `resize` with the same size and scale, from any thread, for the
///   camera, anchors and taps. Each frame is drawn at its drawable's own
///   size, so a resize on its way never draws at a mismatched size.
///
/// Until the app has set them, `render` throws `surfaceLost` (the layer
/// gives no drawable without a device and a drawable size) or
/// `layerSettings`. Shading runs in linear light and is encoded to sRGB on
/// write. Over `.transparent` every frame clears to (0, 0, 0, 0) and stores
/// premultiplied colour, and the layer is not opaque, so the host's own
/// background shows through and the ground shadow blends over it. Over
/// `.opaque` the layer is opaque.
///
/// ## Pause
///
/// `pause()` frees the stage's GPU memory (robots, faces, frame targets) as
/// soon as no frame is in flight: at once, or at the end of the render call
/// running on another thread. The host makes no further call for it. Until
/// `resume()`, render calls throw `StageError.paused` at once without
/// drawing, `anchors()` is empty and `tap` hits nothing; commands still
/// queue. `resume()` rebuilds lazily: the next frames upload what the scene
/// needs, and each creature reappears once rebuilt, in its latest mood.
public final class Stage: @unchecked Sendable {
    // @unchecked: the stage is a handle to the library, which takes
    // commands and reads from any thread and refuses a second concurrent
    // render call with a status; this class adds no state of its own beyond
    // two constants.
    private let handle: OpaquePointer
    private let imageAlpha: AvatarImage.Alpha

    #if canImport(QuartzCore)
    /// Makes a stage drawing on `metalLayer`, which the stage retains until
    /// it ends and never sets a property of: the app sets them on the main
    /// thread from `layerSettings()` (see The layer). `widthPx` and
    /// `heightPx` are the drawable's size in device pixels (0 draws nothing
    /// until resized), and `scale` its device pixels per point. Throws
    /// `invalidArgument` for a scale that is not finite and above 0, and
    /// `renderFailed`, with the step that failed, when no GPU device can be
    /// made, the device refuses the pipelines, or the layer cannot be drawn
    /// on. Make it on the render thread, not the main thread.
    public init(
        metalLayer: CAMetalLayer, widthPx: UInt32, heightPx: UInt32, scale: Double,
        background: StageBackground
    ) throws {
        let (kind, red, green, blue) = Self.cBackground(background)
        var stage: OpaquePointer?
        try checkStageStatus(
            avatar_stage_create_metal(
                Unmanaged.passUnretained(metalLayer).toOpaque(), widthPx, heightPx, scale, kind,
                red, green, blue, &stage))
        guard let stage else { throw StageError.invalidResponse }
        handle = stage
        imageAlpha = .premultiplied
    }
    #endif

    /// Makes a stage whose frames are read back as images (`renderImage`),
    /// on a GPU device of its own; for headless hosts and tests. `alpha` is
    /// the form the images take over a transparent background: premultiplied
    /// sRGB colour, or straight sRGB colour with RGB 0 where alpha is 0.
    /// Otherwise as `init(metalLayer:...)`.
    public init(
        offscreenWidthPx widthPx: UInt32, heightPx: UInt32, scale: Double,
        background: StageBackground, alpha: AvatarImage.Alpha
    ) throws {
        let (kind, red, green, blue) = Self.cBackground(background)
        let cAlpha: UInt32
        switch alpha {
        case .premultiplied: cAlpha = UInt32(AVATAR_ALPHA_PREMULTIPLIED)
        case .straight: cAlpha = UInt32(AVATAR_ALPHA_STRAIGHT)
        }
        var stage: OpaquePointer?
        try checkStageStatus(
            avatar_stage_create_offscreen(
                widthPx, heightPx, scale, kind, red, green, blue, cAlpha, &stage))
        guard let stage else { throw StageError.invalidResponse }
        handle = stage
        imageAlpha = alpha
    }

    /// Ends the stage with `avatar_stage_destroy`: blocks for at most about
    /// one robot build (see Threads).
    deinit {
        avatar_stage_destroy(handle)
    }

    /// Replaces the cast. Rows are checked in order for their type, then
    /// version, then genome length; the accepted creatures are
    /// `creature.small-robots` versions 1 and 2, `creature.wild` versions
    /// 3 and 4, `creature.wild-plus` versions 1 and 2,
    /// `creature.pixel-critters` versions 1 and 2, `creature.sprouts`
    /// versions 1 and 2 and `creature.knitted-toys` versions 1 and 2, each
    /// with a 16,384-byte genome (Wild versions 1 and 2 are skipped as
    /// unknown versions). A row
    /// failing a check, or a valid row whose key an earlier valid row
    /// already has, whatever its type, is skipped, reported once as
    /// `StageEvent.skipped` and
    /// never drawn as a default. The new cast is the first valid row of each
    /// key, in the order given; a key with no valid row is removed and
    /// vanishes from the next frame. A key whose row is unchanged keeps its
    /// creature and motion; a changed row, a new type or version included,
    /// keeps the old creature drawn until the new one is built. Creatures
    /// build off the frame thread, and
    /// `StageEvent.ready` reports each one first drawn. An empty array
    /// empties the cast. Throws `invalidArgument`, leaving the cast
    /// untouched, when a key or type holds a NUL byte.
    public func setCreatures(_ creatures: [CreatureSpec]) throws {
        // The rows point at copies that live until the call returns; the
        // library copies them in turn before it returns.
        var copies: [UnsafeMutableRawPointer] = []
        defer { copies.forEach { $0.deallocate() } }
        func copy(_ string: String) throws -> UnsafePointer<CChar> {
            try refuseNul(string)
            let utf8 = string.utf8CString
            let buffer = UnsafeMutablePointer<CChar>.allocate(capacity: utf8.count)
            copies.append(UnsafeMutableRawPointer(buffer))
            utf8.withUnsafeBufferPointer { buffer.initialize(from: $0.baseAddress!, count: $0.count) }
            return UnsafePointer(buffer)
        }
        func copy(_ bytes: [UInt8]) -> UnsafePointer<UInt8>? {
            guard !bytes.isEmpty else { return nil }
            let buffer = UnsafeMutablePointer<UInt8>.allocate(capacity: bytes.count)
            copies.append(UnsafeMutableRawPointer(buffer))
            bytes.withUnsafeBufferPointer { buffer.initialize(from: $0.baseAddress!, count: $0.count) }
            return UnsafePointer(buffer)
        }
        let rows = try creatures.map { creature in
            AvatarCreatureSpec(
                key: try copy(creature.key), genome: copy(creature.genome),
                genome_len: creature.genome.count, type: try copy(creature.type),
                version: creature.version)
        }
        try checkStageStatus(
            rows.withUnsafeBufferPointer { avatar_stage_set_creatures(handle, $0.baseAddress, $0.count) })
    }

    /// Sets a creature's mood and status loop (`nil` for none). A mood whose
    /// face is not on the GPU yet is held until it is, for at most half a
    /// second, and a face changes only under a blink. For a key in the cast
    /// whose robot is not built yet, the latest call is kept and the robot
    /// starts in it. For a key not in the cast the call is dropped and
    /// reported as `StageEvent.commandDropped`. Throws `invalidArgument` for
    /// a key holding a NUL byte.
    public func setState(key: String, mood: Mood, statusLoop: StatusLoop?) throws {
        try refuseNul(key)
        let status: Int32
        if let statusLoop {
            status = avatar_stage_set_state(handle, key, mood.rawValue, statusLoop.rawValue)
        } else {
            status = avatar_stage_set_state(handle, key, mood.rawValue, nil)
        }
        try checkStageStatus(status)
    }

    /// Plays a reaction. One showing a face not on the GPU yet is held as
    /// `setState`'s mood is. For a key whose robot is not built yet, or not
    /// in the cast, the call is dropped and reported as
    /// `StageEvent.commandDropped`. Throws `invalidArgument` for a key
    /// holding a NUL byte.
    public func play(key: String, reaction: Reaction) throws {
        try refuseNul(key)
        try checkStageStatus(avatar_stage_play(handle, key, reaction.rawValue))
    }

    /// Settles a creature into `rest`, so it comes to hold a pose that no
    /// later frame changes and the host can stop drawing it. A reaction
    /// playing finishes first; then the status loop and the idle motion
    /// fade out and the robot eases into its rest. With `instantly`, for
    /// the system's Reduce Motion setting, the next frame draws the still
    /// pose of the creature's latest mood without a status loop at once: no
    /// blend, no fade, and the face switched without a blink; typically
    /// after `setState(key:mood:statusLoop: nil)`. When the face it rests
    /// with (the mood's awake, the neutral face asleep) is not on the GPU
    /// yet, the settle is held as `setState`'s mood is.
    /// `StageEvent.settled` follows once the pose is still. A later
    /// `setState` or `play` wakes the creature, easing back from the still
    /// pose, and so does a `setSpeaking` level above silence. For a key in
    /// the cast whose robot is not built yet, the robot starts in the
    /// rest; for a key not in the cast the call is dropped
    /// and reported as `StageEvent.commandDropped`. Throws
    /// `invalidArgument` for a key holding a NUL byte.
    public func settle(_ key: String, rest: Rest, instantly: Bool = false) throws {
        try refuseNul(key)
        let cRest: UInt32
        switch rest {
        case .awake: cRest = UInt32(AVATAR_REST_AWAKE)
        case .asleep: cRest = UInt32(AVATAR_REST_ASLEEP)
        }
        try checkStageStatus(avatar_stage_settle(handle, key, cRest, instantly ? 1 : 0))
    }

    /// Gives the level of the voice a creature speaks with: its linear
    /// amplitude from 0 to 1, where 1 is full scale (0 dBov, decibels relative to full scale), the scale
    /// WebRTC's `audioLevel` uses; without WebRTC, the root mean square of
    /// the samples in -1 to 1. Call it about every 100 ms while the
    /// creature speaks, and with 0 when the speech stops. The level is clamped to 0...1, and
    /// NaN counts as 0. The stage reads it on a loudness scale (-40 dBov
    /// silent, -8 dBov the loudest), smooths it, and from that opens the
    /// mouth, nods and tilts the head a little and pulses the status
    /// lights, over idle motion and any status loop and under any reaction.
    /// The mouth shows the opening nearest the smoothed level: the mood's
    /// own, half open or fully open. The drawn mood's talking faces are
    /// made when the creature first talks, and until they are on the GPU
    /// only the head and the lights move. A level above silence wakes a
    /// creature at rest; a `settle` given while it talks waits until the
    /// speech has been 0 for half a second. Never held behind other
    /// commands. A level for a key whose robot is not built yet, or not in
    /// the cast, is dropped without an event. Throws `invalidArgument` for a
    /// key holding a NUL byte.
    public func setSpeaking(_ key: String, level: Float) throws {
        try refuseNul(key)
        try checkStageStatus(avatar_stage_set_speaking(handle, key, level))
    }

    /// Shows one creature alone or the whole cast (see `StageView`). Orbit
    /// and zoom are kept across views. Staging a creature already drawn in
    /// the plaza can take a few frames, while a worker works out its stage
    /// camera; until then the frames, anchors and taps stay on the view
    /// drawn before. Throws `invalidArgument` for a key
    /// holding a NUL byte.
    public func setView(_ view: StageView) throws {
        switch view {
        case .plaza:
            try checkStageStatus(avatar_stage_set_view(handle, UInt32(AVATAR_VIEW_PLAZA), nil))
        case .stage(let key):
            try refuseNul(key)
            try checkStageStatus(avatar_stage_set_view(handle, UInt32(AVATAR_VIEW_STAGE), key))
        }
    }

    /// Turns the stage camera round the creature shown alone: `yawDeg`
    /// degrees from its front toward the viewer's right, and `pitchDeg`
    /// degrees above the floor, clamped to 0...60. Absolute, and kept for
    /// every creature shown alone from then on; until the first call each
    /// creature is seen from its own type's yaw, 11 for a small robot, a
    /// Wild++ creature, a Pixel critter, a Sprout or a Knitted toy and 28
    /// for a Wild creature, at
    /// pitch 12. The plaza is always seen
    /// straight ahead. While a picture square is set (`setPicture(_:)`) the
    /// camera does not move: the fit holds only at the drawing's own view,
    /// so the orbit is kept and takes effect once the square is cleared.
    /// Throws `invalidArgument`, changing nothing, for an angle that is not
    /// finite.
    public func orbit(yawDeg: Double, pitchDeg: Double) throws {
        try checkStageStatus(avatar_stage_orbit(handle, yawDeg, pitchDeg))
    }

    /// Sets the stage camera's distance from the creature shown alone, as a
    /// multiple of the distance that frames its whole reach, clamped to
    /// 1...4; 1 is the default. Absolute, and for the stage view only.
    /// While a picture square is set (`setPicture(_:)`) the camera does not
    /// move: the zoom is kept and takes effect once the square is cleared.
    /// Throws `invalidArgument`, changing nothing, for a zoom that is not
    /// finite.
    public func zoom(_ zoom: Double) throws {
        try checkStageStatus(avatar_stage_zoom(handle, zoom))
    }

    /// Fits the creature shown alone (`StageView.stage`) to its own 2D
    /// picture, which the host shows in `square` of the view, or with `nil`
    /// frames it as before, through the orbit and zoom, exactly as a stage
    /// never given a square.
    ///
    /// The picture is the square `renderImageViaCore` draws for the
    /// creature's row in the neutral mood, taken as drawn at the square's
    /// edge in device pixels, rounded. With a square, the camera stands on
    /// the ray from the middle of the creature's rest pose at its own type's
    /// yaw (11 degrees, 28 for a Wild creature) and pitch 12, looking back
    /// along it, at the stage's field of view, at the distance where the
    /// neutral rest pose (its vertices, no shadow) takes the height of the
    /// drawing's ink box (everything the neutral drawing paints but its
    /// ground shadow) mapped into the square; a lens shift then moves the
    /// image so the rest pose takes the box's bottom and horizontal centre.
    /// So the creature looks the same wherever the square sits; its width
    /// follows the 3D view, a few percent off the drawing's. While the
    /// square is set, `orbit(yawDeg:pitchDeg:)` and `zoom(_:)` do not move
    /// the camera; they are kept for when it is cleared. Anchors and taps
    /// follow the fitted camera; the plaza is unaffected.
    ///
    /// A host may size its view smaller than some creature's margins
    /// (`pictureMargins(key:)`), such as to fixed margins chosen before the
    /// first frame. That creature then draws a little smaller than its
    /// picture rather than leaving the view: when its margins need more
    /// room on some side than the view leaves round the square, the camera
    /// backs off along the same ray, at the same yaw and pitch and placed
    /// by the same lens shift, by the least that keeps its whole reach
    /// (every pose its reach box samples and its ground shadow) inside the
    /// view, and its rest pose still stands on the picture's ground line,
    /// centred on the ink box. This holds while the picture's feet point,
    /// the ink box's bottom at its horizontal centre, lies inside the view;
    /// with that point on or outside the view's edge, as with the square
    /// partly outside the view, the creature keeps its unshrunk fit. A
    /// creature whose margins fit the view keeps its fit exactly. Only in a
    /// view shorter than the square can a creature fail to fit at all; it
    /// is then framed as without a square.
    ///
    /// The square holds for every creature shown alone from the next drawn
    /// frame on. Throws `invalidArgument`, changing nothing, for a square
    /// with a value that is not finite or an edge of 0 or less.
    public func setPicture(_ square: StagePictureSquare?) throws {
        guard let square = square else {
            try checkStageStatus(avatar_stage_set_picture(handle, nil))
            return
        }
        var cSquare = AvatarPictureSquare(x: square.x, y: square.y, edge: square.edge)
        try checkStageStatus(avatar_stage_set_picture(handle, &cSquare))
    }

    /// Turns the creature fitted to its picture (`setPicture(_:)`) in from
    /// straight on, as its 2D picture faces, to its fitted view, so the
    /// crossfade from the picture to the stage shows no jump in the
    /// creature's angle. Call it when that crossfade starts; under the
    /// system's Reduce Motion setting the host may skip it, and the
    /// creature then shows its fitted view at once.
    ///
    /// The next drawn frame shows the creature shown alone fitted to its
    /// picture from yaw 0 at its type's own pitch (12 degrees); from that
    /// frame on the yaw eases to its type's own (11 degrees, 28 for a Wild
    /// creature) over `seconds` of stage time, by 3s² − 2s³ of the share s
    /// of `seconds` gone. Each frame of the turn is a whole fit at its yaw,
    /// placed in the square by the same rules as the fit at rest, so the
    /// creature keeps its picture's size and place as it turns; from the
    /// first frame at or after the end, the view is the fitted view itself,
    /// exactly. Anchors and taps follow each frame's camera.
    ///
    /// The turn counts as motion: stage time runs through it, and no
    /// `StageEvent.settled` goes out until it has ended, after which a
    /// creature at rest reports it again, so keep the display link
    /// running until then. A later call starts the turn again from straight
    /// on; clearing the square, or setting another, ends a running turn at
    /// once, and setting the same square again does not. The plaza ignores
    /// the turn, as it ignores the square. Never waits.
    ///
    /// Throws `invalidArgument`, changing nothing, when the latest
    /// `setPicture(_:)` set no square, or for `seconds` that are not
    /// finite, above 0 and at most 5.
    public func turnIn(seconds: TimeInterval) throws {
        try checkStageStatus(avatar_stage_turn_in(handle, seconds))
    }

    /// How far the creature of `key` reaches beyond its picture's square
    /// when it is fitted to it (`setPicture(_:)`), for sizing the stage
    /// view round the picture; `nil` until they are known.
    ///
    /// Never waits. The first call for a key asks a worker to work them
    /// out, as showing the creature alone does, from the next drawn frame;
    /// the result arrives in a later render call, so a host waiting for it
    /// keeps drawing frames even while every creature is settled. They
    /// take about as long as the creature's stage camera.
    ///
    /// They hold every pose the creature's reach samples (every reaction,
    /// loop and mood blend, its reach box's corners standing in for its
    /// vertices) and its ground shadow, in every view that holds the square
    /// grown by them, wherever the square sits in it and however wide it
    /// is: the fitted camera places the square by its lens shift, which
    /// leaves the creature's image unchanged. Only the view's height against
    /// the square's edge changes the perspective, a little, so they are the
    /// most each side needs from the grown square's height to four times it
    /// and in the far limit. A key not in the cast, and every key while the
    /// stage is paused, has none; a key dropped from the cast forgets the
    /// request. Throws `invalidArgument` for a key holding a NUL byte.
    public func pictureMargins(key: String) throws -> StagePictureMargins? {
        try refuseNul(key)
        var margins = AvatarPictureMargins()
        var ready: UInt8 = 0
        try checkStageStatus(avatar_stage_picture_margins(handle, key, &margins, &ready))
        guard ready != 0 else { return nil }
        return StagePictureMargins(
            top: margins.top, left: margins.left, right: margins.right, bottom: margins.bottom)
    }

    /// Sets the frame's size in device pixels and the device pixels per
    /// point, for the camera, anchors and taps. Call it whenever the host's
    /// layout changes, from any thread; it never waits. A layer's stage sets
    /// nothing on the layer: the app sets its `drawableSize` to the same
    /// size itself, on the main thread (see The layer). An offscreen stage
    /// reads its next image back at this size. A size of 0 draws nothing
    /// (`StageError.notDue`) until resized. Throws `invalidArgument`,
    /// changing nothing, for a scale that is not finite and above 0.
    public func resize(widthPx: UInt32, heightPx: UInt32, scale: Double) throws {
        try checkStageStatus(avatar_stage_resize(handle, widthPx, heightPx, scale))
    }

    /// Caps the frame rate: a render call less than 1 / `fps` seconds, less
    /// 2 ms, after the previous drawn frame throws `StageError.notDue`. 0
    /// means uncapped, the default.
    public func setMaxFps(_ fps: UInt32) throws {
        try checkStageStatus(avatar_stage_set_max_fps(handle, fps))
    }

    /// Pauses the stage and frees its GPU memory as soon as no frame is in
    /// flight (see Pause). Never waits.
    public func pause() throws {
        try checkStageStatus(avatar_stage_pause(handle))
    }

    /// Resumes a paused stage; the next frames rebuild the creatures (see
    /// Pause).
    public func resume() throws {
        try checkStageStatus(avatar_stage_resume(handle))
    }

    /// The key of the creature at (`x`, `y`) in view points in the latest
    /// drawn frame, using that frame's size and camera, which also queues a
    /// "poke" reaction for it. Each part of a drawn creature is hit within
    /// the outline of its bounding box as posed in that frame; where outlines
    /// overlap, the part nearest the camera wins, and the ground shadow is
    /// never hit. `nil` on a miss, before the first frame and while paused.
    /// Throws `invalidArgument` for a coordinate that is not finite.
    public func tap(x: Double, y: Double) throws -> String? {
        var key: UnsafeMutablePointer<CChar>?
        defer { avatar_stage_string_free(key) }
        try checkStageStatus(avatar_stage_tap(handle, x, y, &key))
        return key.map { String(cString: $0) }
    }

    /// Each drawn creature's `"headTop"`, `"face"` and `"ground"` anchors in
    /// the latest drawn frame, at that frame's pose, projected through its
    /// camera, in view points. The stage view lists only the creature shown.
    /// Empty before the first frame and while paused.
    public func anchors() throws -> [StageAnchor] {
        var anchors: UnsafeMutablePointer<AvatarAnchor>?
        var count = 0
        defer { avatar_stage_anchors_free(anchors, count) }
        try checkStageStatus(avatar_stage_anchors(handle, &anchors, &count))
        guard count == 0 || anchors != nil else { throw StageError.invalidResponse }
        return try UnsafeBufferPointer(start: anchors, count: count).map { anchor in
            guard let key = anchor.key, let name = anchor.name else {
                throw StageError.invalidResponse
            }
            return StageAnchor(
                key: String(cString: key), name: String(cString: name), x: anchor.x, y: anchor.y,
                visible: anchor.visible != 0)
        }
    }

    /// Takes every event waiting, oldest first. Each event goes to exactly
    /// one caller, whichever threads call. At most 256 wait; when more come,
    /// the oldest are dropped, and their number comes first in the next
    /// batch as `StageEvent.overflow`.
    public func events() throws -> [StageEvent] {
        var events: UnsafeMutablePointer<AvatarEvent>?
        var count = 0
        defer { avatar_stage_events_free(events, count) }
        try checkStageStatus(avatar_stage_events(handle, &events, &count))
        guard count == 0 || events != nil else { throw StageError.invalidResponse }
        return try UnsafeBufferPointer(start: events, count: count).map(Self.event)
    }

    /// The statistics the latest drawn frame published (see
    /// `StageFrameStats`).
    public func frameStats() throws -> StageFrameStats {
        var stats = AvatarFrameStats()
        try checkStageStatus(avatar_stage_frame_stats(handle, &stats))
        return StageFrameStats(
            cpu: StageTiming(
                count: stats.cpu_count, p50Us: stats.cpu_p50_us, p99Us: stats.cpu_p99_us,
                maxUs: stats.cpu_max_us),
            gpu: stats.gpu_valid == 0
                ? nil
                : StageTiming(
                    count: stats.gpu_count, p50Us: stats.gpu_p50_us, p99Us: stats.gpu_p99_us,
                    maxUs: stats.gpu_max_us),
            readback: StageTiming(
                count: stats.readback_count, p50Us: stats.readback_p50_us,
                p99Us: stats.readback_p99_us, maxUs: stats.readback_max_us),
            framesDropped: stats.frames_dropped, heldFaceCommands: stats.held_face_commands,
            lateFaceSwitches: stats.late_face_switches, gpuMemoryBytes: stats.gpu_memory_bytes,
            acquire: StageTiming(
                count: stats.acquire_count, p50Us: stats.acquire_p50_us,
                p99Us: stats.acquire_p99_us, maxUs: stats.acquire_max_us))
    }

    /// The memory the stage holds now and the most it has held since it was
    /// made (see `StageMemoryReport`).
    public func memoryReport() throws -> StageMemoryReport {
        var report = AvatarMemoryReport()
        try checkStageStatus(avatar_stage_memory_report(handle, &report))
        return StageMemoryReport(
            layers: StageMemoryFigure(
                bytes: report.layers_bytes, peakBytes: report.layers_peak_bytes),
            residentLayers: StageMemoryFigure(
                bytes: report.resident_layers_bytes, peakBytes: report.resident_layers_peak_bytes),
            targets: StageMemoryFigure(
                bytes: report.targets_bytes, peakBytes: report.targets_peak_bytes),
            meshes: StageMemoryFigure(
                bytes: report.meshes_bytes, peakBytes: report.meshes_peak_bytes),
            cpuPixels: StageMemoryFigure(
                bytes: report.cpu_pixels_bytes, peakBytes: report.cpu_pixels_peak_bytes),
            cpuRobotPixels: StageMemoryFigure(
                bytes: report.cpu_robot_pixels_bytes,
                peakBytes: report.cpu_robot_pixels_peak_bytes),
            cpuStagePixels: StageMemoryFigure(
                bytes: report.cpu_stage_pixels_bytes,
                peakBytes: report.cpu_stage_pixels_peak_bytes),
            cpuWorkerPixels: StageMemoryFigure(
                bytes: report.cpu_worker_pixels_bytes,
                peakBytes: report.cpu_worker_pixels_peak_bytes))
    }

    #if canImport(QuartzCore) && canImport(Metal)
    /// The values the app sets on this stage's `CAMetalLayer` on the main
    /// thread (see The layer and `StageLayerSettings`): before the first
    /// `render`, and again whenever `render` throws
    /// `StageError.layerSettings`, as after a lost device, when the stage
    /// draws with a new device. A read: it never waits, so the app can call
    /// it on the main thread just before applying it. Throws `wrongTarget`
    /// on an offscreen stage.
    public func layerSettings() throws -> StageLayerSettings {
        var settings = AvatarLayerSettings()
        try checkStageStatus(avatar_stage_layer_settings(handle, &settings))
        // The device and the colour space are objects the stage holds, so
        // they are taken without a retain of their own to balance.
        guard let devicePointer = settings.device,
            let device = Unmanaged<AnyObject>.fromOpaque(devicePointer)
                .takeUnretainedValue() as? any MTLDevice,
            let pixelFormat = MTLPixelFormat(rawValue: UInt(settings.pixel_format)),
            let maximumDrawableCount = Int(exactly: settings.maximum_drawable_count)
        else { throw StageError.invalidResponse }
        let colorspace = settings.colorspace.map {
            Unmanaged<CGColorSpace>.fromOpaque($0).takeUnretainedValue()
        }
        return StageLayerSettings(
            device: device, pixelFormat: pixelFormat, isOpaque: settings.opaque != 0,
            framebufferOnly: settings.framebuffer_only != 0,
            maximumDrawableCount: maximumDrawableCount,
            allowsNextDrawableTimeout: settings.allows_next_drawable_timeout != 0,
            colorspace: colorspace)
    }
    #endif

    /// Draws a frame at `targetTime` and presents it on the layer. Throws
    /// `paused`, `notDue`, `surfaceLost`, `layerSettings`, `deviceLost` or
    /// `renderFailed` as `StageError` describes them; `busy` when another
    /// render call runs; `wrongTarget` on an offscreen stage;
    /// `invalidArgument` for a target time that is not finite. `busy`,
    /// `wrongTarget` and `invalidArgument` change nothing and take no
    /// command. Once a frame has started, its commands and time stand even
    /// if presenting it fails, so a retry at the same target time advances
    /// nothing. One render thread, not the main thread (see Threads).
    public func render(targetTime: Double) throws {
        try checkStageStatus(avatar_stage_render(handle, targetTime))
    }

    /// Draws a frame at `targetTime` and reads it back as sRGB RGBA8, rows
    /// top first, in the alpha form chosen when the stage was made. Throws
    /// as `render`, with `wrongTarget` on a layer's stage. The pixels are
    /// copied into the returned image and the library's buffer is freed
    /// before this returns.
    public func renderImage(targetTime: Double) throws -> StageImage {
        var pixels: UnsafeMutablePointer<UInt8>?
        var length = 0
        var width: UInt32 = 0
        var height: UInt32 = 0
        // Free with exactly the length the library returned, also when the
        // result is refused below. It leaves NULL and 0 on failure.
        defer { avatar_stage_image_free(pixels, length) }
        try checkStageStatus(
            avatar_stage_render_image(handle, targetTime, &pixels, &length, &width, &height))
        // The arithmetic reports overflow rather than trapping, so a library
        // claiming success for an impossible size fails closed.
        let (area, areaOverflow) = Int(width).multipliedReportingOverflow(by: Int(height))
        let (expected, lengthOverflow) = area.multipliedReportingOverflow(by: 4)
        guard let pixels, !areaOverflow, !lengthOverflow, length == expected else {
            throw StageError.invalidResponse
        }
        return StageImage(
            widthPx: width, heightPx: height, alpha: imageAlpha,
            pixels: Array(UnsafeBufferPointer(start: pixels, count: length)))
    }

    private static func cBackground(_ background: StageBackground) -> (UInt32, UInt8, UInt8, UInt8) {
        switch background {
        case .opaque(let red, let green, let blue):
            return (UInt32(AVATAR_BACKGROUND_OPAQUE), red, green, blue)
        case .transparent:
            return (UInt32(AVATAR_BACKGROUND_TRANSPARENT), 0, 0, 0)
        }
    }

    private static func event(_ event: AvatarEvent) throws -> StageEvent {
        if event.kind == UInt32(AVATAR_EVENT_OVERFLOW) {
            return .overflow(dropped: event.dropped)
        }
        guard let cKey = event.key else { throw StageError.invalidResponse }
        let key = String(cString: cKey)
        switch event.kind {
        case UInt32(AVATAR_EVENT_READY):
            return .ready(key: key, time: event.time)
        case UInt32(AVATAR_EVENT_SKIPPED):
            let reason: SkipReason
            switch event.reason {
            case UInt32(AVATAR_SKIP_UNKNOWN_TYPE): reason = .unknownType
            case UInt32(AVATAR_SKIP_UNKNOWN_VERSION): reason = .unknownVersion
            case UInt32(AVATAR_SKIP_GENOME_LENGTH): reason = .genomeLength
            case UInt32(AVATAR_SKIP_DUPLICATE_KEY): reason = .duplicateKey
            default: throw StageError.invalidResponse
            }
            return .skipped(key: key, reason: reason, time: event.time)
        case UInt32(AVATAR_EVENT_COMMAND_DROPPED):
            let command: DroppedCommand
            switch event.command {
            case UInt32(AVATAR_COMMAND_SET_STATE): command = .setState
            case UInt32(AVATAR_COMMAND_PLAY): command = .play
            case UInt32(AVATAR_COMMAND_SETTLE): command = .settle
            default: throw StageError.invalidResponse
            }
            return .commandDropped(key: key, command: command, time: event.time)
        case UInt32(AVATAR_EVENT_SETTLED):
            let rest: Rest
            switch event.rest {
            case UInt32(AVATAR_REST_AWAKE): rest = .awake
            case UInt32(AVATAR_REST_ASLEEP): rest = .asleep
            default: throw StageError.invalidResponse
            }
            return .settled(key: key, rest: rest, time: event.time)
        default:
            throw StageError.invalidResponse
        }
    }
}

/// C strings end at the first NUL, so a string holding one would reach the
/// library cut short, possibly as another valid key. Refuse it instead.
private func refuseNul(_ string: String) throws {
    guard !string.utf8.contains(0) else { throw StageError.invalidArgument }
}

private func checkStageStatus(_ status: Int32) throws {
    switch status {
    case Int32(AVATAR_STAGE_STATUS_OK): return
    case Int32(AVATAR_STAGE_STATUS_UNKNOWN_MOOD): throw StageError.unknownMood
    case Int32(AVATAR_STAGE_STATUS_INVALID_ARGUMENT): throw StageError.invalidArgument
    case Int32(AVATAR_STAGE_STATUS_RENDER_ERROR): throw StageError.renderFailed(lastError())
    case Int32(AVATAR_STAGE_STATUS_PANIC): throw StageError.panic(lastError())
    case Int32(AVATAR_STAGE_STATUS_PAUSED): throw StageError.paused
    case Int32(AVATAR_STAGE_STATUS_NOT_DUE): throw StageError.notDue
    case Int32(AVATAR_STAGE_STATUS_SURFACE_LOST): throw StageError.surfaceLost
    case Int32(AVATAR_STAGE_STATUS_BUSY): throw StageError.busy
    case Int32(AVATAR_STAGE_STATUS_DEVICE_LOST): throw StageError.deviceLost
    case Int32(AVATAR_STAGE_STATUS_WRONG_TARGET): throw StageError.wrongTarget
    case Int32(AVATAR_STAGE_STATUS_LAYER_SETTINGS): throw StageError.layerSettings
    default: throw StageError.unknownStatus(status)
    }
}

/// Why the call just made on this thread failed, from the library; read
/// at once, before any other call on the thread replaces it.
private func lastError() -> String {
    guard let message = avatar_stage_last_error() else { return "no message" }
    defer { avatar_stage_string_free(message) }
    return String(cString: message)
}
#endif
