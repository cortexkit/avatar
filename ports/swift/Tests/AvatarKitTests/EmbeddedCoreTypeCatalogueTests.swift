#if os(macOS) && canImport(AvatarCore)
import XCTest
// Without @testable: the type list is read as an app reads it.
import AvatarKit

final class EmbeddedCoreTypeCatalogueTests: XCTestCase {
    /// The list `avatar::types()` returns in Rust, which the Rust tests pin
    /// to the same entries in the same order.
    private let rustTypes = [
        AvatarTypeInfo(
            wire: "creature.wild", label: "Wild", currentVersion: 6, versions: [1, 2, 3, 4, 5, 6]),
        AvatarTypeInfo(
            wire: "creature.wild-plus", label: "Wild++", currentVersion: 4, versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.sprouts", label: "Sprouts", currentVersion: 4, versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.pixel-critters", label: "Pixel critters", currentVersion: 4,
            versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.knitted-toys", label: "Knitted toys", currentVersion: 4,
            versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.small-robots", label: "Small robots", currentVersion: 4,
            versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.drawn-heads", label: "Drawn heads", currentVersion: 4,
            versions: [1, 2, 3, 4]),
        AvatarTypeInfo(
            wire: "creature.folded-paper", label: "Folded paper", currentVersion: 1, versions: [1]),
        AvatarTypeInfo(
            wire: "creature.abstract", label: "Abstract", currentVersion: 1, versions: [1]),
    ]

    func testTheCoreListsTheRustTypesInOrder() {
        XCTAssertEqual(avatarTypes(), rustTypes)
        XCTAssertFalse(avatarTypes().contains { $0.wire == "creature.classic" })
    }

    func testEveryListedVersionDrawsAndUnlistedVersionsAreRefused() throws {
        let genome = [UInt8](repeating: 0x5a, count: 16_384)
        for info in avatarTypes() {
            XCTAssertTrue(info.versions.contains(info.currentVersion), info.wire)
            for version in info.versions {
                let image = try renderImageViaCore(
                    genomeBytes: genome, type: info.wire, version: version, mood: .neutral,
                    sizePx: 8)
                XCTAssertEqual(image.pixels.count, 8 * 8 * 4, "\(info.wire) version \(version)")
            }
            let newest = try XCTUnwrap(info.versions.last, info.wire)
            for version in [0, newest + 1, UInt32.max] {
                XCTAssertThrowsError(
                    try identityColourViaCore(genomeBytes: genome, type: info.wire, version: version)
                ) {
                    XCTAssertEqual(
                        $0 as? CoreRenderError, .unsupportedVersion, "\(info.wire) version \(version)")
                }
            }
        }
    }
}
#endif
