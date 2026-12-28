// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "desktop-control-mcp",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(
            name: "desktop-control-mcp",
            path: "Sources",
            exclude: ["desktop.py", "windows_backend.py", "ubuntu_backend.py", "wayland_backend.py", "full_server.py", "recording.py", "indicator.py", "accessibility.py", "accessibility_core.py", "accessibility_mac.py", "accessibility_windows.py", "accessibility_linux.py"],
            sources: ["main.swift"]
        )
    ]
)
