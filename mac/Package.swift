// swift-tools-version:6.0
import PackageDescription

// The Mac app: a real panel window and SwiftUI views around the Rust core in ../app.
// Build with scripts/build.sh, which builds the Rust library first.
let package = Package(
    name: "CodeAlert",
    platforms: [.macOS(.v15)],
    products: [.executable(name: "code-alert", targets: ["CodeAlert"])],
    targets: [
        // The C interface of the Rust core (app/src/ffi.rs).
        .target(name: "CCodeAlert", path: "Sources/CCodeAlert"),
        .executableTarget(
            name: "CodeAlert",
            dependencies: ["CCodeAlert"],
            path: "Sources/CodeAlert",
            linkerSettings: [
                .unsafeFlags(["-L../app/target/native/release"]),
                .linkedLibrary("code_alert"),
                .linkedLibrary("iconv"),
                .linkedFramework("Carbon"),
            ]
        ),
    ],
    swiftLanguageModes: [.v5]
)
