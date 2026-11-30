#if os(macOS) && canImport(AvatarCore)
import Foundation
import XCTest
// Without @testable: the identity colour is called as an app calls it.
import AvatarKit

final class EmbeddedCoreIdentityColourTests: XCTestCase {
    func testEveryCommittedIdentityColourPairMatchesTheCore() throws {
        let root = try vectorsRoot()
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let pairs = try decoder.decode(
            IdentityColourPairs.self,
            from: Data(contentsOf: root.appendingPathComponent("identity-colour/pairs.json"))
        ).pairs
        // The 12 wild reference genomes under each of the eight types and
        // versions that read them, and the 22 classic genomes.
        XCTAssertEqual(pairs.count, 12 * 8 + 22)
        XCTAssertEqual(Set(pairs.map(\.type)), [
            "creature.classic", "creature.wild", "creature.wild-plus", "creature.sprouts",
            "creature.pixel-critters", "creature.knitted-toys", "creature.small-robots",
            "creature.drawn-heads",
        ])

        var genomes: [String: [UInt8]] = [:]
        var colours: Set<[UInt8]> = []
        for pair in pairs {
            let label = "\(pair.genome) as \(pair.type) version \(pair.version)"
            let bytes = try genomes[pair.genomeHex] ?? readGenomeBytes(
                root.appendingPathComponent(pair.genomeHex),
                expectedCount: pair.type == "creature.classic" ? 1_024 : 16_384)
            genomes[pair.genomeHex] = bytes
            let colour = try identityColourViaCore(
                genomeBytes: bytes, type: pair.type, version: pair.version)
            XCTAssertEqual(colour, Rgb(r: pair.rgb.r, g: pair.rgb.g, b: pair.rgb.b), label)
            colours.insert([colour.r, colour.g, colour.b])
        }
        // A binding that returned one fixed colour could not match every pair.
        XCTAssertGreaterThan(colours.count, 1)
    }

    func testRefusedRowsSurfaceDistinctCoreErrors() {
        let classic = [UInt8](repeating: 0, count: 1_024)
        let wild = [UInt8](repeating: 0, count: 16_384)
        let cases: [([UInt8], String, UInt32, CoreRenderError)] = [
            // An unknown type is reported as such whatever its length.
            (wild, "creature.unknown", 1, .unsupportedType),
            (classic, "creature.unknown", 1, .unsupportedType),
            (classic, "creature.classic\0ignored", 2, .unsupportedType),
            // A known type at an unshipped version, whatever its length.
            (classic, "creature.classic", 999, .unsupportedVersion),
            (classic, "creature.wild", 3, .unsupportedVersion),
            // Only a known type and version reaches the length check.
            (Array(classic.dropLast()), "creature.classic", 2, .genomeLength),
            (classic, "creature.knitted-toys", 1, .genomeLength),
        ]
        for (genome, type, version, expected) in cases {
            XCTAssertThrowsError(
                try identityColourViaCore(genomeBytes: genome, type: type, version: version)
            ) { XCTAssertEqual($0 as? CoreRenderError, expected, "\(type) version \(version)") }
        }
    }
}

/// `vectors/identity-colour/pairs.json`.
private struct IdentityColourPairs: Decodable {
    let pairs: [IdentityColourPair]
}

private struct IdentityColourPair: Decodable {
    let genome: String
    /// The genome's file, relative to `vectors/`.
    let genomeHex: String
    let type: String
    let version: UInt32
    let rgb: Channels
}

private struct Channels: Decodable {
    let r: UInt8
    let g: UInt8
    let b: UInt8
}
#endif
