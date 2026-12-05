#if canImport(AvatarCore)
import AvatarCore

/// Failures from the embedded Rust generator, kept distinct so callers can
/// refuse unsupported stored avatars instead of rendering a default creature.
public enum CoreRenderError: Error, Equatable {
    case unsupportedType
    case unsupportedVersion
    case genomeLength
    case unknownMood
    case invalidArgument
    case renderFailed
    case panic
    case invalidResponse
    case unknownStatus(Int32)
}

/// Renders every creature type with the bundled Rust core.
/// The bundled Rust core validates the type, version, and required byte count.
/// Each call owns its inputs and result; no shared state or main thread is used.
public func renderTreeViaCore(
    genomeBytes: [UInt8],
    type: String,
    version: UInt32,
    mood: Mood
) throws -> RenderTree {
    try renderTreeViaCoreBytes(
        genomeBytes: genomeBytes, type: type, version: version, moodName: mood.rawValue)
}

func checkCoreStatus(_ status: Int32) throws {
    switch status {
    case Int32(AVATAR_STATUS_OK): return
    case Int32(AVATAR_STATUS_UNKNOWN_TYPE): throw CoreRenderError.unsupportedType
    case Int32(AVATAR_STATUS_UNKNOWN_VERSION): throw CoreRenderError.unsupportedVersion
    case Int32(AVATAR_STATUS_GENOME_LENGTH): throw CoreRenderError.genomeLength
    case Int32(AVATAR_STATUS_UNKNOWN_MOOD): throw CoreRenderError.unknownMood
    case Int32(AVATAR_STATUS_INVALID_ARGUMENT): throw CoreRenderError.invalidArgument
    case Int32(AVATAR_STATUS_RENDER_ERROR): throw CoreRenderError.renderFailed
    case Int32(AVATAR_STATUS_PANIC): throw CoreRenderError.panic
    default: throw CoreRenderError.unknownStatus(status)
    }
}

func renderTreeViaCoreBytes(
    genomeBytes: [UInt8], type: String, version: UInt32, moodName: String
) throws -> RenderTree {
    // C strings cannot represent embedded NULs. Reject rather than silently
    // truncating a stored type or mood into a supported value.
    guard !type.utf8.contains(0) else { throw CoreRenderError.unsupportedType }
    guard !moodName.utf8.contains(0) else { throw CoreRenderError.unknownMood }
    var json: UnsafeMutablePointer<CChar>?
    defer { avatar_string_free(json) }
    let status = genomeBytes.withUnsafeBufferPointer { bytes in
        type.withCString { typeCString in
            moodName.withCString { moodCString in
                avatar_render_tree_json(
                    bytes.baseAddress, bytes.count, typeCString, version, moodCString, &json)
            }
        }
    }
    try checkCoreStatus(status)
    guard let json else { throw CoreRenderError.invalidResponse }
    return try decodeRenderTreeJson(Array(String(cString: json).utf8))
}

/// Draws a stored avatar as a finished square image with the bundled Rust
/// core, `sizePx` pixels on each edge.
/// The core checks the type, version and byte count as `renderTreeViaCore`
/// does, and only then the size: a size outside 1...2,048 throws
/// `CoreRenderError.invalidArgument`. The pixels are copied into the returned
/// image, which Swift owns, and the core's allocation is freed before this
/// returns. Each call owns its inputs and result; no shared state or main
/// thread is used.
public func renderImageViaCore(
    genomeBytes: [UInt8],
    type: String,
    version: UInt32,
    mood: Mood,
    sizePx: UInt32,
    options: AvatarImageOptions = AvatarImageOptions()
) throws -> AvatarImage {
    try renderImageViaCoreBytes(
        genomeBytes: genomeBytes, type: type, version: version, moodName: mood.rawValue,
        sizePx: sizePx, options: options)
}

func renderImageViaCoreBytes(
    genomeBytes: [UInt8], type: String, version: UInt32, moodName: String,
    sizePx: UInt32, options: AvatarImageOptions
) throws -> AvatarImage {
    // C strings cannot represent embedded NULs. Reject rather than silently
    // truncating a stored type or mood into a supported value.
    guard !type.utf8.contains(0) else { throw CoreRenderError.unsupportedType }
    guard !moodName.utf8.contains(0) else { throw CoreRenderError.unknownMood }
    let dropGroundShadow: UInt32
    switch options.groundShadow {
    case .keep: dropGroundShadow = 0
    case .drop: dropGroundShadow = 1
    }
    let straightAlpha: UInt32
    switch options.alpha {
    case .premultiplied: straightAlpha = 0
    case .straight: straightAlpha = 1
    }
    var pixels: UnsafeMutablePointer<UInt8>?
    var length = 0
    // Free with exactly the length the core returned, also when the result
    // is refused below. The core leaves both null and 0 on failure.
    defer { avatar_image_free(pixels, length) }
    let status = genomeBytes.withUnsafeBufferPointer { bytes in
        type.withCString { typeCString in
            moodName.withCString { moodCString in
                avatar_render_image(
                    bytes.baseAddress, bytes.count, typeCString, version, moodCString,
                    sizePx, dropGroundShadow, straightAlpha, &pixels, &length)
            }
        }
    }
    try checkCoreStatus(status)
    // A successful image is exactly sizePx × sizePx RGBA pixels. The
    // arithmetic reports overflow rather than trapping, so a core that
    // claims success for an impossible size fails closed.
    let (area, areaOverflow) = Int(sizePx).multipliedReportingOverflow(by: Int(sizePx))
    let (expectedLength, lengthOverflow) = area.multipliedReportingOverflow(by: 4)
    guard let pixels, !areaOverflow, !lengthOverflow, length == expectedLength else {
        throw CoreRenderError.invalidResponse
    }
    return AvatarImage(
        sizePx: sizePx, alpha: options.alpha,
        pixels: Array(UnsafeBufferPointer(start: pixels, count: length)))
}

/// The colour an app's page shows behind an avatar, which picks the version
/// of the avatar's colours to use: the light colours, made for light pages,
/// or their dark versions. On a dark page the light background glares and a
/// dark creature's identity colour all but vanishes.
public enum Appearance: Sendable {
    case light
    case dark
}

/// The colour that identifies a stored avatar, computed by the bundled Rust
/// core from its genome without drawing it, for tinting what belongs to the
/// avatar.
/// Wild and the six newer types, which read the same 16,384-byte genome,
/// give wild's body colour for it, so the colour stays the same when the
/// avatar's type changes; classic gives its body's base colour. The core
/// checks the type, version and byte count as `renderTreeViaCore` does, and
/// refuses a row with the same errors. Each call owns its inputs and result;
/// no shared state or main thread is used.
/// With `appearance` `.dark` it returns the colour's version for a dark
/// page: in OKLCH the same hue, with lightness held to 0.72 to 0.82 and
/// chroma to at most 0.13. The row is checked and refused exactly as for
/// `.light`, classic included.
public func identityColourViaCore(
    genomeBytes: [UInt8],
    type: String,
    version: UInt32,
    appearance: Appearance = .light
) throws -> Rgb {
    // C strings cannot represent embedded NULs. Reject rather than silently
    // truncating a stored type into a supported value.
    guard !type.utf8.contains(0) else { throw CoreRenderError.unsupportedType }
    var r: UInt8 = 0
    var g: UInt8 = 0
    var b: UInt8 = 0
    let status = genomeBytes.withUnsafeBufferPointer { bytes in
        type.withCString { typeCString in
            switch appearance {
            case .light:
                avatar_identity_colour(
                    bytes.baseAddress, bytes.count, typeCString, version, &r, &g, &b)
            case .dark:
                avatar_identity_colour_dark(
                    bytes.baseAddress, bytes.count, typeCString, version, &r, &g, &b)
            }
        }
    }
    try checkCoreStatus(status)
    return Rgb(r: r, g: g, b: b)
}

/// The colour an app draws behind a stored avatar, computed by the bundled
/// Rust core from its genome without drawing it: a light tint whose hue
/// follows the avatar's identity colour, as `identityColourViaCore` gives it,
/// turned as genome bytes 16,000 and 16,001 pick.
/// Only the types `avatarTypes()` lists have a background. "creature.classic"
/// has none: it throws `CoreRenderError.unsupportedType` at every version and
/// byte count, although `identityColourViaCore` accepts it, and an app draws
/// no background for it, as for any type it cannot draw. For every other
/// type the core checks the type, version and byte count as
/// `identityColourViaCore` does, and refuses a row with the same errors. Each
/// call owns its inputs and result; no shared state or main thread is used.
/// With `appearance` `.dark` it returns the background's version for a dark
/// page: in OKLCH a deep tint, at lightness 0.27 and chroma 0.045, in the
/// light background's hue, or, for a dark creature whose identity colour's
/// lightness is below 0.56, a lighter card in its own hue. The row is checked
/// and refused exactly as for `.light`, classic included.
public func backgroundColourViaCore(
    genomeBytes: [UInt8],
    type: String,
    version: UInt32,
    appearance: Appearance = .light
) throws -> Rgb {
    // C strings cannot represent embedded NULs. Reject rather than silently
    // truncating a stored type into a supported value.
    guard !type.utf8.contains(0) else { throw CoreRenderError.unsupportedType }
    var r: UInt8 = 0
    var g: UInt8 = 0
    var b: UInt8 = 0
    let status = genomeBytes.withUnsafeBufferPointer { bytes in
        type.withCString { typeCString in
            switch appearance {
            case .light:
                avatar_background_colour(
                    bytes.baseAddress, bytes.count, typeCString, version, &r, &g, &b)
            case .dark:
                avatar_background_colour_dark(
                    bytes.baseAddress, bytes.count, typeCString, version, &r, &g, &b)
            }
        }
    }
    try checkCoreStatus(status)
    return Rgb(r: r, g: g, b: b)
}

/// A creature type a person can pick for an avatar, as `avatarTypes()` lists
/// it.
public struct AvatarTypeInfo: Equatable, Hashable, Sendable {
    /// The type string stored with an avatar, such as "creature.wild".
    public let wire: String
    /// The name a person sees.
    public let label: String
    /// The version to write for a new avatar of this type, or when an avatar
    /// changes to this type. It moves to a newer version only in a release
    /// after every app can draw that version: a version first ships in
    /// `versions`, and becomes `currentVersion` in a later release.
    public let currentVersion: UInt32
    /// Every version the bundled core draws, oldest first. A stored avatar
    /// keeps the version it was written at, so any of these must still draw.
    public let versions: [UInt32]

    public init(wire: String, label: String, currentVersion: UInt32, versions: [UInt32]) {
        self.wire = wire
        self.label = label
        self.currentVersion = currentVersion
        self.versions = versions
    }
}

/// The creature types a person can pick for an avatar, in the order to show
/// them, read from the bundled Rust core so that every app offers the same
/// names in the same order and writes the same version. "creature.classic"
/// is not among them: it is no longer offered, though the core still draws
/// it.
public func avatarTypes() -> [AvatarTypeInfo] {
    (0..<avatar_type_count()).map { index in
        // The core's own name for the C struct; inside AvatarKit the bare
        // name is the Swift struct above.
        var info = AvatarCore.AvatarTypeInfo()
        let status = avatar_type_info(index, &info)
        // The core writes every index below the count it reports, so a
        // failure here means a broken core binary, not a caller mistake.
        guard status == Int32(AVATAR_STATUS_OK), let wire = info.wire, let label = info.label,
            info.version_count == 0 || info.versions != nil
        else {
            preconditionFailure("the bundled core refused type \(index): status \(status)")
        }
        return AvatarTypeInfo(
            wire: String(cString: wire), label: String(cString: label),
            currentVersion: info.current_version,
            versions: Array(UnsafeBufferPointer(start: info.versions, count: info.version_count)))
    }
}
#endif
