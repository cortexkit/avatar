#if os(macOS) && canImport(AvatarCore)
import Foundation
import XCTest
// Without @testable: the background colour is called as an app calls it.
import AvatarKit

final class EmbeddedCoreBackgroundColourTests: XCTestCase {
    /// Every row of `vectors/background-colour/pairs.json`, with its
    /// overrides written into the genome first, gives the row's identity
    /// colour and its background colour through the bundled core.
    func testEveryCommittedBackgroundColourPairMatchesTheCore() throws {
        let root = try vectorsRoot()
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let pairs = try decoder.decode(
            BackgroundColourPairs.self,
            from: Data(contentsOf: root.appendingPathComponent("background-colour/pairs.json"))
        ).pairs
        // The 12 wild reference genomes and their 12 derived genomes under
        // each of the 30 types and versions the core lists, then the first
        // reference genome and its derived genome again, each with seven
        // pairs of values written into bytes 16,000 and 16,001.
        XCTAssertEqual(pairs.count, 24 * 30 + 2 * 7 * 30)
        // Every type and version a person can pick has rows, and nothing
        // else does: classic has no background.
        let listed = Set(avatarTypes().flatMap { info in
            info.versions.map { TypeAndVersion(type: info.wire, version: $0) }
        })
        XCTAssertEqual(listed.count, 30)
        XCTAssertEqual(
            Set(pairs.map { TypeAndVersion(type: $0.type, version: $0.version) }), listed)

        var genomes: [String: [UInt8]] = [:]
        var backgrounds: Set<[UInt8]> = []
        for pair in pairs {
            let label = "\(pair.genome) as \(pair.type) version \(pair.version), overrides "
                + pair.overrides.map { "\($0.offset)=\($0.value)" }.joined(separator: ",")
            let committed = try genomes[pair.genomeHex] ?? readGenomeBytes(
                root.appendingPathComponent(pair.genomeHex), expectedCount: 16_384)
            genomes[pair.genomeHex] = committed
            var bytes = committed
            for override in pair.overrides {
                guard bytes.indices.contains(override.offset) else {
                    throw ConformanceTestError.malformedManifest(
                        "\(label): override offset \(override.offset) is outside the genome")
                }
                bytes[override.offset] = override.value
            }
            let identity = try identityColourViaCore(
                genomeBytes: bytes, type: pair.type, version: pair.version)
            XCTAssertEqual(identity, try rgb(pair.identityRgb, label), label)
            let background = try backgroundColourViaCore(
                genomeBytes: bytes, type: pair.type, version: pair.version)
            XCTAssertEqual(background, try rgb(pair.backgroundRgb, label), label)
            backgrounds.insert([background.r, background.g, background.b])
        }
        // A binding that returned one fixed colour could not match every row.
        XCTAssertGreaterThan(backgrounds.count, 1)

        // A binding that ignored the overrides could match every row only if
        // no override changed a background. Some do, so the rows above show
        // that the overrides reach the core.
        var committedBackground: [RowKey: [UInt8]] = [:]
        for pair in pairs where pair.overrides.isEmpty {
            committedBackground[RowKey(pair)] = pair.backgroundRgb
        }
        let overridden = pairs.filter { !$0.overrides.isEmpty }
        XCTAssertFalse(overridden.isEmpty)
        XCTAssertTrue(overridden.contains { pair in
            committedBackground[RowKey(pair)].map { $0 != pair.backgroundRgb } ?? false
        })
    }

    /// Classic has no background: the core refuses it as an unsupported type
    /// at every version and byte count, although it gives classic an
    /// identity colour.
    func testClassicHasNoBackgroundAtAnyVersion() throws {
        for version: UInt32 in [0, 1, 2, 3, 4, .max] {
            for length in [1, 1_023, 1_024, 1_025, 16_384] {
                let genome = [UInt8](repeating: 0x5a, count: length)
                XCTAssertThrowsError(
                    try backgroundColourViaCore(
                        genomeBytes: genome, type: "creature.classic", version: version)
                ) {
                    XCTAssertEqual(
                        $0 as? CoreRenderError, .unsupportedType,
                        "version \(version), \(length) bytes")
                }
            }
        }
        XCTAssertNoThrow(
            try identityColourViaCore(
                genomeBytes: [UInt8](repeating: 0x5a, count: 1_024), type: "creature.classic",
                version: 2))
    }

    /// For every type but classic, the call refuses exactly the rows
    /// `identityColourViaCore` refuses, with the same error, so type, then
    /// version, then byte count are checked before any genome byte is read.
    /// Genomes too short to hold bytes 16,000 and 16,001 are among them.
    func testRowsAreRefusedAsTheIdentityColourRefusesThem() {
        let types = avatarTypes().map(\.wire)
            + ["creature.unknown", "creature.wild ", "", "creature.wild\0ignored"]
        for type in types {
            for version: UInt32 in [0, 1, 2, 3, 4, 5, 6, 7, .max] {
                for length in [
                    1, 1_023, 1_024, 1_025, 16_000, 16_001, 16_002, 16_383, 16_384, 16_385,
                ] {
                    let genome = [UInt8](repeating: 0x5a, count: length)
                    let label = "\(type.debugDescription) version \(version), \(length) bytes"
                    let identity = Result {
                        try identityColourViaCore(genomeBytes: genome, type: type, version: version)
                    }
                    let background = Result {
                        try backgroundColourViaCore(
                            genomeBytes: genome, type: type, version: version)
                    }
                    switch (identity, background) {
                    case (.success, .success):
                        break
                    case (.failure(let identityError), .failure(let backgroundError)):
                        XCTAssertNotNil(identityError as? CoreRenderError, label)
                        XCTAssertEqual(
                            backgroundError as? CoreRenderError, identityError as? CoreRenderError,
                            label)
                    case (.success, .failure(let error)):
                        XCTFail(
                            "\(label): the identity colour is accepted, the background throws \(error)")
                    case (.failure(let error), .success(let colour)):
                        XCTFail(
                            "\(label): the identity colour throws \(error), the background is \(colour)")
                    }
                }
            }
        }
        // The comparison above passes for two calls that always agree, so
        // pin one row for each refusal, in the order the core checks them.
        let short = [UInt8](repeating: 0x5a, count: 16_000)
        let cases: [(String, UInt32, CoreRenderError)] = [
            ("creature.unknown", 4, .unsupportedType),
            ("creature.wild", 7, .unsupportedVersion),
            ("creature.wild", 4, .genomeLength),
            ("creature.drawn-heads", 2, .genomeLength),
        ]
        for (type, version, expected) in cases {
            XCTAssertThrowsError(
                try backgroundColourViaCore(genomeBytes: short, type: type, version: version)
            ) { XCTAssertEqual($0 as? CoreRenderError, expected, "\(type) version \(version)") }
        }
    }
}

private func rgb(_ channels: [UInt8], _ label: String) throws -> Rgb {
    guard channels.count == 3 else {
        throw ConformanceTestError.malformedManifest("\(label): a colour is not [r, g, b]")
    }
    return Rgb(r: channels[0], g: channels[1], b: channels[2])
}

private struct TypeAndVersion: Hashable {
    let type: String
    let version: UInt32
}

/// The genome, type and version a row reads, which the rows with overrides
/// share with one row that has none.
private struct RowKey: Hashable {
    let genomeHex: String
    let type: String
    let version: UInt32

    init(_ pair: BackgroundColourPair) {
        genomeHex = pair.genomeHex
        type = pair.type
        version = pair.version
    }
}

/// `vectors/background-colour/pairs.json`; its README documents the keys.
private struct BackgroundColourPairs: Decodable {
    let pairs: [BackgroundColourPair]
}

private struct BackgroundColourPair: Decodable {
    let genome: String
    /// The genome's file, relative to `vectors/`.
    let genomeHex: String
    /// Bytes to write into the genome before either call.
    let overrides: [Override]
    let type: String
    let version: UInt32
    /// `[r, g, b]`.
    let identityRgb: [UInt8]
    /// `[r, g, b]`.
    let backgroundRgb: [UInt8]
}

private struct Override: Decodable {
    let offset: Int
    let value: UInt8
}
#endif
