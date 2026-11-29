// swift-tools-version:5.9
//
// This manifest lives at the repository root, not under ports/swift/, because
// SwiftPM can only consume a git dependency whose manifest sits at the clone
// root: the iOS consumer takes AvatarKit by git URL, and a manifest under
// ports/ would force every consumer onto path dependencies or vendoring. The
// sources themselves stay in ports/swift/ beside the other language ports;
// the targets below point at them explicitly.
import PackageDescription

// The system libraries the 3D stage's Rust code calls into, which a static
// library cannot name for the linker itself: Metal and Core Animation for
// drawing, Core Graphics for the layer's colour space, and Foundation and
// the Objective-C runtime that wgpu's Metal backend talks through.
// scripts/build-stage-xcframework.sh links its checks against the same list.
let stageSystemLibraries: [LinkerSetting] = [
    .linkedFramework("Metal", .when(platforms: [.iOS, .macOS])),
    .linkedFramework("QuartzCore", .when(platforms: [.iOS, .macOS])),
    .linkedFramework("CoreGraphics", .when(platforms: [.iOS, .macOS])),
    .linkedFramework("Foundation", .when(platforms: [.iOS, .macOS])),
    .linkedLibrary("objc", .when(platforms: [.iOS, .macOS])),
]

let package = Package(
    name: "AvatarKit",
    platforms: [.iOS(.v13), .macOS(.v11)],
    products: [
        .library(name: "AvatarKit", targets: ["AvatarKit"]),
        // The 3D stage, for the app alone. Extensions link only AvatarKit,
        // and nothing AvatarKit depends on reaches AvatarStageCore, so 3D
        // and wgpu never enter them.
        .library(name: "AvatarStage", targets: ["AvatarStage"]),
    ],
    targets: [
        .binaryTarget(
            name: "AvatarCore",
            path: "ports/swift/AvatarCore.xcframework"
        ),
        .binaryTarget(
            name: "AvatarStageCore",
            path: "ports/swift/AvatarStageCore.xcframework"
        ),
        .target(
            name: "AvatarKit",
            dependencies: [
                .target(name: "AvatarCore", condition: .when(platforms: [.iOS, .macOS])),
            ],
            path: "ports/swift/Sources/AvatarKit"
        ),
        .target(
            name: "AvatarStage",
            dependencies: [
                // Moods and the image alpha forms, shared with 2D.
                "AvatarKit",
                .target(name: "AvatarStageCore", condition: .when(platforms: [.iOS, .macOS])),
            ],
            path: "ports/swift/Sources/AvatarStage",
            linkerSettings: stageSystemLibraries
        ),
        .testTarget(
            name: "AvatarKitTests",
            dependencies: ["AvatarKit"],
            path: "ports/swift/Tests/AvatarKitTests"
        ),
    ]
)
