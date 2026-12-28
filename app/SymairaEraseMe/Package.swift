// swift-tools-version: 6.4
import PackageDescription

let package = Package(
    name: "SymairaEraseMe",
    // COPY-1: English source keys, German translations in the catalog; the
    // system language decides which one is shown.
    defaultLocalization: "en",
    platforms: [
        .macOS(.v14)
    ],
    dependencies: [
        .package(url: "https://github.com/danieljustus/symaira-corekit.git", exact: "0.31.4"),
    ],
    targets: [
        .executableTarget(
            name: "SymairaEraseMe",
            dependencies: [
                .product(name: "SymairaTheme", package: "symaira-corekit"),
                .product(name: "SymairaCLIRunner", package: "symaira-corekit"),
                .product(name: "SymairaToolKit", package: "symaira-corekit"),
                .product(name: "SymairaDaemonKit", package: "symaira-corekit"),
                .product(name: "SymairaUpdateCheck", package: "symaira-corekit"),
            ],
            path: "Sources/SymairaEraseMe",
            resources: [.process("Resources")]
        ),
        .testTarget(
            name: "SymairaEraseMeTests",
            dependencies: [
                "SymairaEraseMe",
                .product(name: "SymairaUpdateCheck", package: "symaira-corekit"),
            ],
            path: "Tests/SymairaEraseMeTests"
        ),
    ]
)
