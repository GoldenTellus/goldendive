import AppKit
import CoreGraphics
import Foundation

public struct DisplayInfo: Equatable, Sendable {
    public let id: UInt32
    public let uuid: String?
    public let name: String
    public let bounds: CGRect
    public let pixelWidth: Int
    public let pixelHeight: Int
    public let scale: Double
    public let rotation: Double
    public let mirrored: Bool
    public let mirrorOf: UInt32?
    public let mirrorGroup: [UInt32]
    public let main: Bool
    public let builtin: Bool
    public let online: Bool
    public let active: Bool
    public let asleep: Bool

    public init(
        id: UInt32, uuid: String? = nil, name: String, bounds: CGRect,
        pixelWidth: Int, pixelHeight: Int, scale: Double, rotation: Double,
        mirrored: Bool, mirrorOf: UInt32?, mirrorGroup: [UInt32], main: Bool,
        builtin: Bool, online: Bool, active: Bool, asleep: Bool
    ) {
        self.id = id
        self.uuid = uuid
        self.name = name
        self.bounds = bounds
        self.pixelWidth = pixelWidth
        self.pixelHeight = pixelHeight
        self.scale = scale
        self.rotation = rotation
        self.mirrored = mirrored
        self.mirrorOf = mirrorOf
        self.mirrorGroup = mirrorGroup
        self.main = main
        self.builtin = builtin
        self.online = online
        self.active = active
        self.asleep = asleep
    }

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "id": Int(id),
            "display_id": Int(id),
            "name": name,
            "x": Double(bounds.origin.x),
            "y": Double(bounds.origin.y),
            "width": Double(bounds.width),
            "height": Double(bounds.height),
            "origin": [Double(bounds.origin.x), Double(bounds.origin.y)],
            "size": [Double(bounds.width), Double(bounds.height)],
            "pixel_width": pixelWidth,
            "pixel_height": pixelHeight,
            "pixel_size": [pixelWidth, pixelHeight],
            "scale": scale,
            "rotation": rotation,
            "main": main,
            "builtin": builtin,
            "mirrored": mirrored,
            "mirror_group": mirrorGroup.map { Int($0) },
            "online": online,
            "active": active,
            "asleep": asleep
        ]
        if let uuid, !uuid.isEmpty { out["uuid"] = uuid }
        if let mirrorOf { out["mirror_of"] = Int(mirrorOf) }
        return out
    }
}

public protocol DisplayCatalog {
    func displays() -> [DisplayInfo]
    func display(id: UInt32) -> DisplayInfo?
    func mainDisplay() -> DisplayInfo?
    func displayContaining(_ rect: CGRect) -> DisplayInfo?
    func scaleFactor(for frame: CGRect) -> Double
}

public enum DisplayMirroring {
    /// Groups online display ids by mirror master (a non-mirrored display is its
    /// own single-member group).
    public static func groups(entries: [(id: UInt32, mirrorOf: UInt32?)]) -> [[UInt32]] {
        var byMaster: [UInt32: [UInt32]] = [:]
        for entry in entries {
            let master = entry.mirrorOf ?? entry.id
            byMaster[master, default: []].append(entry.id)
        }
        return byMaster.values.map { $0.sorted() }.sorted { ($0.first ?? 0) < ($1.first ?? 0) }
    }

    public static func mirrorStatusPayload(displays: [DisplayInfo]) -> [String: Any] {
        let groupIds = groups(entries: displays.map { ($0.id, $0.mirrorOf) })
        let groups: [[String: Any]] = groupIds.map { ids in
            let master = ids.first(where: { id in
                displays.first(where: { $0.id == id })?.mirrorOf == nil
            }) ?? ids.first ?? 0
            return [
                "master": Int(master),
                "ids": ids.map { Int($0) },
                "mirrors": ids.filter { $0 != master }.map { Int($0) }
            ]
        }
        let mirrored = displays.filter { $0.mirrored || $0.mirrorOf != nil }
        return [
            "mirrored": !mirrored.isEmpty,
            "display_count": displays.count,
            "mirror_groups": groups,
            "main_display_id": Int(displays.first(where: \.main)?.id ?? displays.first?.id ?? 0),
            "coordinate_space": "global points, top-left origin (CGDisplayBounds)",
            "source": "CoreGraphics"
        ]
    }
}

public struct SystemDisplayCatalog: DisplayCatalog {
    public init() {}

    public func displays() -> [DisplayInfo] {
        var count: UInt32 = 0
        guard CGGetOnlineDisplayList(0, nil, &count) == .success, count > 0 else { return [] }
        var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
        var actual: UInt32 = 0
        guard CGGetOnlineDisplayList(count, &ids, &actual) == .success else { return [] }
        let screens = SystemDisplayCatalog.screenMap()
        let raw = ids.prefix(Int(actual)).map { id -> DisplayInfo in
            let bounds = CGDisplayBounds(id)
            let screen = screens[id]
            let rawPixelW = Int(CGDisplayPixelsWide(id))
            let rawPixelH = Int(CGDisplayPixelsHigh(id))
            let scale: Double
            var pixelW: Int
            var pixelH: Int
            if let screenScale = screen?.scale, screenScale > 0 {
                scale = screenScale
                pixelW = max(1, Int((bounds.width * screenScale).rounded()))
                pixelH = max(1, Int((bounds.height * screenScale).rounded()))
            } else if rawPixelW > 0, rawPixelH > 0 {
                let matchesAspect = (rawPixelW >= rawPixelH) == (bounds.width >= bounds.height)
                pixelW = matchesAspect ? rawPixelW : rawPixelH
                pixelH = matchesAspect ? rawPixelH : rawPixelW
                scale = bounds.width > 0 ? Double(pixelW) / Double(bounds.width) : 1.0
            } else {
                scale = 1.0
                pixelW = max(1, Int(bounds.width.rounded()))
                pixelH = max(1, Int(bounds.height.rounded()))
            }
            let master = CGDisplayMirrorsDisplay(id)
            let mirrorOf: UInt32? = master == kCGNullDirectDisplay ? nil : master
            let rotation = CGDisplayRotation(id)
            let normalized = rotation >= 0 ? rotation : rotation + 360
            return DisplayInfo(
                id: id,
                uuid: SystemDisplayCatalog.uuid(for: id),
                name: screen?.name ?? "Display \(id)",
                bounds: bounds,
                pixelWidth: pixelW,
                pixelHeight: pixelH,
                scale: scale,
                rotation: normalized,
                mirrored: CGDisplayIsInMirrorSet(id) != 0,
                mirrorOf: mirrorOf,
                mirrorGroup: [id],
                main: CGDisplayIsMain(id) != 0,
                builtin: CGDisplayIsBuiltin(id) != 0,
                online: CGDisplayIsOnline(id) != 0,
                active: CGDisplayIsActive(id) != 0,
                asleep: CGDisplayIsAsleep(id) != 0
            )
        }
        let groups = DisplayMirroring.groups(entries: raw.map { ($0.id, $0.mirrorOf) })
        return raw.map { display in
            let group = groups.first(where: { $0.contains(display.id) }) ?? [display.id]
            return DisplayInfo(
                id: display.id, uuid: display.uuid, name: display.name,
                bounds: display.bounds, pixelWidth: display.pixelWidth,
                pixelHeight: display.pixelHeight, scale: display.scale,
                rotation: display.rotation, mirrored: display.mirrored,
                mirrorOf: display.mirrorOf, mirrorGroup: group, main: display.main,
                builtin: display.builtin, online: display.online,
                active: display.active, asleep: display.asleep
            )
        }
    }

    public func display(id: UInt32) -> DisplayInfo? {
        displays().first { $0.id == id }
    }

    public func mainDisplay() -> DisplayInfo? {
        let all = displays()
        return all.first(where: \.main) ?? all.first
    }

    public func displayContaining(_ rect: CGRect) -> DisplayInfo? {
        let all = displays()
        let center = CGPoint(x: rect.midX, y: rect.midY)
        if let hit = all.first(where: { $0.bounds.contains(center) }) { return hit }
        var best: (DisplayInfo, CGFloat)?
        for display in all {
            let intersection = display.bounds.intersection(rect)
            let area = intersection.isNull ? 0 : intersection.width * intersection.height
            if area > (best?.1 ?? 0) { best = (display, area) }
        }
        return best?.0 ?? all.first(where: \.main)
    }

    public func scaleFactor(for frame: CGRect) -> Double {
        displayContaining(frame)?.scale ?? NSScreen.main?.backingScaleFactor ?? 1.0
    }

    private static func screenMap() -> [UInt32: (name: String, scale: Double)] {
        var out: [UInt32: (name: String, scale: Double)] = [:]
        for screen in NSScreen.screens {
            guard let number = screen.deviceDescription[
                NSDeviceDescriptionKey("NSScreenNumber")
            ] as? NSNumber else { continue }
            out[number.uint32Value] = (
                screen.localizedName,
                Double(screen.backingScaleFactor)
            )
        }
        return out
    }

    private static func uuid(for id: UInt32) -> String? {
        guard let uuid = CGDisplayCreateUUIDFromDisplayID(id)?.takeRetainedValue() else {
            return nil
        }
        return CFUUIDCreateString(nil, uuid) as String?
    }
}
