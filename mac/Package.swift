// swift-tools-version:6.0
import PackageDescription

// The Mac app: a real panel window and SwiftUI views around the Rust core in ../app.
// Build with scripts/build.sh, which builds the Rust library first.
let package = Package(
    name: "CodeAlert",
    platforms: [.macOS(.v15)],
    products: [.executable(name: "code-alert", targets: ["CodeAlert"])],
    // The one outside package: Sparkle, which fetches, checks and puts in place a newer version
    // when the person clicks Install (Shell MA15.6). Held to one exact version; a newer one is
    // taken only by changing this number (and Package.resolved with it).
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.11.0"),
    ],
    targets: [
        // The C interface of the Rust core (app/src/ffi.rs).
        .target(name: "CCodeAlert", path: "Sources/CCodeAlert"),
        .executableTarget(
            name: "CodeAlert",
            dependencies: [
                "CCodeAlert",
                .product(name: "Sparkle", package: "Sparkle"),
            ],
            path: "Sources/CodeAlert",
            linkerSettings: [
                .unsafeFlags(["-L../app/target/native/release"]),
                .linkedLibrary("code_alert"),
                .linkedLibrary("iconv"),
                .linkedFramework("Carbon"),
                // The app carries Sparkle.framework in Contents/Frameworks (scripts/build.sh).
                .unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"]),
            ]
        ),
    ],
    swiftLanguageModes: [.v5]
)
