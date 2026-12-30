// swift-tools-version: 6.2
import PackageDescription
let package = Package(
    name: "WordsClient",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "WordsClient", targets: ["WordsClient"])],
    targets: [
        .target(name: "WordsClient", path: "clients/swift/Sources"),
        .testTarget(name: "WordsClientTests", dependencies: ["WordsClient"], path: "clients/swift/Tests")
    ])
