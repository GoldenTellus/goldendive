// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "GoldendiveNative",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .executable(name: "GoldendiveNative", targets: ["GoldendiveNative"]),
        .library(name: "GoldendiveNativeCore", targets: ["GoldendiveNativeCore"])
    ],
    targets: [
        .target(
            name: "GoldendiveNativeCore",
            path: "Sources/GoldendiveNativeCore"
        ),
        .executableTarget(
            name: "GoldendiveNative",
            dependencies: ["GoldendiveNativeCore"],
            path: "Sources/GoldendiveNative"
        ),
        .testTarget(
            name: "GoldendiveNativeTests",
            dependencies: ["GoldendiveNativeCore"],
            path: "Tests/GoldendiveNativeTests"
        )
    ]
)
