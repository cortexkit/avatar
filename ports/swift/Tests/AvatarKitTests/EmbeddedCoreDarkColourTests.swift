#if os(macOS) && canImport(AvatarCore)
import Foundation
import XCTest
// Without @testable: the dark colours are asked for as an app asks for them.
import AvatarKit

final class EmbeddedCoreDarkColourTests: XCTestCase {
    /// Every row of `vectors/dark-colours/pairs.json`, with its overrides
    /// written into the genome first, gives the row's light and dark identity
    /// colours, and for every type but classic its light and dark background
    /// colours, through the bundled core.
    func testEveryCommittedDarkColourRowMatchesTheCore() throws {
        let root = try vectorsRoot()
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let pairs = try decoder.decode(
            DarkColourPairs.self,
            from: Data(contentsOf: root.appendingPathComponent("dark-colours/pairs.json"))
        ).pairs
        // The rows of `background-colour/pairs.json` (the 12 wild reference
        // genomes and their 12 derived genomes under each of the 30 types and
        // versions the core lists, then the first two again with seven pairs
        // of values written into bytes 16,000 and 16,001), then the 22
        // classic genomes.
        XCTAssertEqual(pairs.count, 24 * 30 + 2 * 7 * 30 + 22)

        var genomes: [String: [UInt8]] = [:]
        var darkIdentities: Set<[UInt8]> = []
        var darkBackgrounds: Set<[UInt8]> = []
        var classicRows = 0
        for pair in pairs {
            let label = "\(pair.genome) as \(pair.type) version \(pair.version), overrides "
                + pair.overrides.map { "\($0.offset)=\($0.value)" }.joined(separator: ",")
            let isClassic = pair.type == "creature.classic"
            let committed = try genomes[pair.genomeHex] ?? readGenomeBytes(
                root.appendingPathComponent(pair.genomeHex),
                expectedCount: isClassic ? 1_024 : 16_384)
            genomes[pair.genomeHex] = committed
            var bytes = committed
            for override in pair.overrides {
                guard bytes.indices.contains(override.offset) else {
                    throw ConformanceTestError.malformedManifest(
                        "\(label): override offset \(override.offset) is outside the genome")
                }
                bytes[override.offset] = override.value
            }

            // Leaving out the appearance asks for the light colour.
            let identity = try identityColourViaCore(
                genomeBytes: bytes, type: pair.type, version: pair.version)
            XCTAssertEqual(identity, try rgb(pair.identityRgb, label), label)
            XCTAssertEqual(
                try identityColourViaCore(
                    genomeBytes: bytes, type: pair.type, version: pair.version,
                    appearance: .light),
                identity, label)
            let darkIdentity = try identityColourViaCore(
                genomeBytes: bytes, type: pair.type, version: pair.version, appearance: .dark)
            XCTAssertEqual(darkIdentity, try rgb(pair.identityDarkRgb, label), label)
            darkIdentities.insert([darkIdentity.r, darkIdentity.g, darkIdentity.b])

            if isClassic {
                // Classic has no background, light or dark.
                classicRows += 1
                XCTAssertNil(pair.backgroundRgb, label)
                XCTAssertNil(pair.backgroundDarkRgb, label)
                XCTAssertThrowsError(
                    try backgroundColourViaCore(
                        genomeBytes: bytes, type: pair.type, version: pair.version,
                        appearance: .dark)
                ) { XCTAssertEqual($0 as? CoreRenderError, .unsupportedType, label) }
            } else {
                let light = try XCTUnwrap(pair.backgroundRgb, label)
                let dark = try XCTUnwrap(pair.backgroundDarkRgb, label)
                XCTAssertEqual(
                    try backgroundColourViaCore(
                        genomeBytes: bytes, type: pair.type, version: pair.version),
                    try rgb(light, label), label)
                let darkBackground = try backgroundColourViaCore(
                    genomeBytes: bytes, type: pair.type, version: pair.version,
                    appearance: .dark)
                XCTAssertEqual(darkBackground, try rgb(dark, label), label)
                darkBackgrounds.insert([darkBackground.r, darkBackground.g, darkBackground.b])
            }
        }
        XCTAssertEqual(classicRows, 22)
        // A binding that returned one fixed colour could not match every row.
        XCTAssertGreaterThan(darkIdentities.count, 1)
        XCTAssertGreaterThan(darkBackgrounds.count, 1)
    }

    /// Each dark call refuses exactly the rows its light call refuses, with
    /// the same error, classic and unknown types included.
    func testDarkColoursRefuseRowsAsTheLightColoursDo() {
        typealias ColourCall = ([UInt8], String, UInt32, Appearance) throws -> Rgb
        let calls: [(String, ColourCall)] = [
            ("identity", identityColourViaCore(genomeBytes:type:version:appearance:)),
            ("background", backgroundColourViaCore(genomeBytes:type:version:appearance:)),
        ]
        let types = avatarTypes().map(\.wire)
            + ["creature.classic", "creature.unknown", "", "creature.wild\0ignored"]
        var refused = 0
        for (name, call) in calls {
            for type in types {
                for version: UInt32 in [0, 1, 2, 4, 5, 6, 7, .max] {
                    for length in [1, 1_023, 1_024, 16_001, 16_383, 16_384] {
                        let genome = [UInt8](repeating: 0x5a, count: length)
                        let label = "\(name) of \(type.debugDescription) version \(version), "
                            + "\(length) bytes"
                        let light = Result { try call(genome, type, version, .light) }
                        let dark = Result { try call(genome, type, version, .dark) }
                        switch (light, dark) {
                        case (.success, .success):
                            break
                        case (.failure(let lightError), .failure(let darkError)):
                            XCTAssertNotNil(lightError as? CoreRenderError, label)
                            XCTAssertEqual(
                                darkError as? CoreRenderError, lightError as? CoreRenderError,
                                label)
                            refused += 1
                        case (.success, .failure(let error)):
                            XCTFail("\(label): the light colour is accepted, the dark throws \(error)")
                        case (.failure(let error), .success(let colour)):
                            XCTFail("\(label): the light colour throws \(error), the dark is \(colour)")
                        }
                    }
                }
            }
        }
        // The comparison above passes for two calls that refuse nothing, so
        // the rows must include refusals.
        XCTAssertGreaterThan(refused, 0)
    }
}

private func rgb(_ channels: [UInt8], _ label: String) throws -> Rgb {
    guard channels.count == 3 else {
        throw ConformanceTestError.malformedManifest("\(label): a colour is not [r, g, b]")
    }
    return Rgb(r: channels[0], g: channels[1], b: channels[2])
}

/// `vectors/dark-colours/pairs.json`; its README documents the keys.
private struct DarkColourPairs: Decodable {
    let pairs: [DarkColourPair]
}

private struct DarkColourPair: Decodable {
    let genome: String
    /// The genome's file, relative to `vectors/`.
    let genomeHex: String
    /// Bytes to write into the genome before any call.
    let overrides: [DarkColourOverride]
    let type: String
    let version: UInt32
    /// `[r, g, b]`.
    let identityRgb: [UInt8]
    /// `[r, g, b]`.
    let identityDarkRgb: [UInt8]
    /// `[r, g, b]`, absent for classic, which has no background.
    let backgroundRgb: [UInt8]?
    /// `[r, g, b]`, absent for classic.
    let backgroundDarkRgb: [UInt8]?
}

private struct DarkColourOverride: Decodable {
    let offset: Int
    let value: UInt8
}
#endif
