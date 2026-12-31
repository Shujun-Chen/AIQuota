import SwiftUI
import CoreGraphics

// Direct port of windows/src/icons.rs (polyline flattening + ink-bbox centered scaling).
final class BrandIconGeometry {
    let polys: [[CGPoint]]
    let bbox: CGRect

    init(def: BrandIconDefinition) {
        var all: [[CGPoint]] = []
        for d in def.dStrings {
            for poly in Self.parsePath(d) where poly.count >= 3 {
                let norm = poly.map { p in
                    CGPoint(
                        x: (p.x - def.viewX) / def.viewW,
                        y: (p.y - def.viewY) / def.viewH
                    )
                }
                all.append(norm)
            }
        }
        self.polys = all
        var minX = CGFloat.greatestFiniteMagnitude, minY = CGFloat.greatestFiniteMagnitude
        var maxX = -CGFloat.greatestFiniteMagnitude, maxY = -CGFloat.greatestFiniteMagnitude
        for poly in all {
            for p in poly {
                minX = min(minX, p.x); minY = min(minY, p.y)
                maxX = max(maxX, p.x); maxY = max(maxY, p.y)
            }
        }
        if !(minX < maxX) {
            self.bbox = CGRect(x: 0, y: 0, width: 1, height: 1)
        } else {
            self.bbox = CGRect(x: minX, y: minY, width: maxX - minX, height: maxY - minY)
        }
    }

    // Ink-fitted size inside maxW x maxH, matching brand_icon_ink_size.
    func inkSize(maxW: CGFloat, maxH: CGFloat) -> CGSize {
        let s = min(maxW / max(bbox.width, 1e-4), maxH / max(bbox.height, 1e-4))
        return CGSize(width: s * max(bbox.width, 1e-4), height: s * max(bbox.height, 1e-4))
    }

    func path(in rect: CGRect) -> Path {
        let bw = max(bbox.width, 1e-4), bh = max(bbox.height, 1e-4)
        let s = min(rect.width / bw, rect.height / bh)
        let bcx = (bbox.minX + bbox.maxX) * 0.5
        let bcy = (bbox.minY + bbox.maxY) * 0.5
        let ccx = rect.midX, ccy = rect.midY
        var p = Path()
        for poly in polys {
            for (i, u) in poly.enumerated() {
                let pt = CGPoint(x: ccx + (u.x - bcx) * s, y: ccy + (u.y - bcy) * s)
                if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
            }
            p.closeSubpath()
        }
        return p
    }

    // MARK: SVG lexer (supports M L H V C S Q T A Z, rel/abs, flags, scientific notation)

    private struct Lexer {
        let b: [UInt8]
        var i = 0
        init(_ s: String) { self.b = Array(s.utf8) }

        mutating func ws() {
            while i < b.count {
                let c = b[i]
                if c == 32 || c == 9 || c == 10 || c == 13 || c == 44 { i += 1 } else { break }
            }
        }
        mutating func cmd() -> UInt8? {
            ws()
            if i < b.count, b[i] >= 65 && b[i] <= 122, !(b[i] >= 91 && b[i] <= 96) {
                let c = b[i]; i += 1; return c
            }
            return nil
        }
        mutating func hasNum() -> Bool {
            ws()
            guard i < b.count else { return false }
            let c = b[i]
            return c == 45 || c == 43 || c == 46 || (c >= 48 && c <= 57)
        }
        mutating func num() -> CGFloat? {
            ws()
            let start = i
            if i < b.count, b[i] == 45 || b[i] == 43 { i += 1 }
            while i < b.count, b[i] >= 48 && b[i] <= 57 { i += 1 }
            if i < b.count, b[i] == 46 {
                i += 1
                while i < b.count, b[i] >= 48 && b[i] <= 57 { i += 1 }
            }
            if i < b.count, b[i] == 101 || b[i] == 69 {
                i += 1
                if i < b.count, b[i] == 45 || b[i] == 43 { i += 1 }
                while i < b.count, b[i] >= 48 && b[i] <= 57 { i += 1 }
            }
            guard i > start, let s = String(bytes: b[start..<i], encoding: .utf8), let v = Double(s) else { return nil }
            return CGFloat(v)
        }
        mutating func flag() -> Bool {
            ws()
            if i < b.count, b[i] == 48 || b[i] == 49 {
                let f = b[i] == 49; i += 1; return f
            }
            return false
        }
    }

    private static func parsePath(_ d: String) -> [[CGPoint]] {
        var lx = Lexer(d)
        var polys: [[CGPoint]] = []
        var cur: [CGPoint] = []
        var pos = CGPoint.zero, startPt = CGPoint.zero
        var prevCmd: UInt8 = 77
        var prevCtrl: CGPoint? = nil
        var curCmd: UInt8 = 77

        func cubic(_ p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint, _ p3: CGPoint, _ t: CGFloat) -> CGPoint {
            let u = 1 - t
            return CGPoint(
                x: u*u*u*p0.x + 3*u*u*t*p1.x + 3*u*t*t*p2.x + t*t*t*p3.x,
                y: u*u*u*p0.y + 3*u*u*t*p1.y + 3*u*t*t*p2.y + t*t*t*p3.y
            )
        }
        func quad(_ p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint, _ t: CGFloat) -> CGPoint {
            let u = 1 - t
            return CGPoint(x: u*u*p0.x + 2*u*t*p1.x + t*t*p2.x, y: u*u*p0.y + 2*u*t*p1.y + t*t*p2.y)
        }
        func arcPts(_ p0: CGPoint, _ rx0: CGFloat, _ ry0: CGFloat, _ rotDeg: CGFloat, _ large: Bool, _ sweep: Bool, _ p1: CGPoint) -> [CGPoint] {
            if abs(p0.x - p1.x) < 1e-9 && abs(p0.y - p1.y) < 1e-9 { return [] }
            var rx = abs(rx0), ry = abs(ry0)
            if rx < 1e-9 || ry < 1e-9 { return [p1] }
            let phi = rotDeg * .pi / 180
            let sp = sin(phi), cp = cos(phi)
            let dx2 = (p0.x - p1.x) / 2, dy2 = (p0.y - p1.y) / 2
            let xp = cp * dx2 + sp * dy2, yp = -sp * dx2 + cp * dy2
            let lam = (xp*xp)/(rx*rx) + (yp*yp)/(ry*ry)
            if lam > 1 { let s = sqrt(lam); rx *= s; ry *= s }
            let num = rx*rx*ry*ry - rx*rx*yp*yp - ry*ry*xp*xp
            let den = max(rx*rx*yp*yp + ry*ry*xp*xp, 1e-12)
            let coef = (large != sweep ? 1 : -1) * sqrt(max(num, 0) / den)
            let cxp = coef * (rx * yp / ry), cyp = coef * (-ry * xp / rx)
            let u1x = (xp - cxp)/rx, u1y = (yp - cyp)/ry
            let u2x = (-xp - cxp)/rx, u2y = (-yp - cyp)/ry
            let a1 = atan2(u1y, u1x)
            var da = atan2(u1x*u2y - u1y*u2x, u1x*u2x + u1y*u2y)
            if !sweep && da > 0 { da -= 2 * .pi } else if sweep && da < 0 { da += 2 * .pi }
            let n = max(2, Int(ceil(abs(da * 180 / .pi) / 5)))
            var out: [CGPoint] = []
            for k in 1...n {
                let a = a1 + da * CGFloat(k) / CGFloat(n)
                // Windows reference formula: x = cx + rx*(cp*cos - sp*sin), y = cy + rx*(sp*cos + cp*sin)
                let ccx = cp*cxp - sp*cyp + (p0.x + p1.x)/2
                let ccy = sp*cxp + cp*cyp + (p0.y + p1.y)/2
                out.append(CGPoint(x: ccx + rx*(cp*cos(a) - sp*sin(a)), y: ccy + ry*(sp*cos(a) + cp*sin(a))))
            }
            return out
        }

        loop: while true {
            if let c = lx.cmd() {
                curCmd = c
            } else if !lx.hasNum() {
                break loop
            }
            let rel = curCmd >= 97
            let upper = rel ? curCmd - 32 : curCmd
            switch upper {
            case 77: // M
                if !cur.isEmpty { polys.append(cur); cur = [] }
                guard let nx = lx.num(), let ny = lx.num() else { break loop }
                let p = rel ? CGPoint(x: pos.x + nx, y: pos.y + ny) : CGPoint(x: nx, y: ny)
                pos = p; startPt = p; cur.append(p); prevCtrl = nil
                curCmd = rel ? 108 : 76
            case 76: // L
                guard let nx = lx.num(), let ny = lx.num() else { break loop }
                pos = rel ? CGPoint(x: pos.x + nx, y: pos.y + ny) : CGPoint(x: nx, y: ny)
                cur.append(pos); prevCtrl = nil
            case 72: // H
                guard let nx = lx.num() else { break loop }
                pos = rel ? CGPoint(x: pos.x + nx, y: pos.y) : CGPoint(x: nx, y: pos.y)
                cur.append(pos); prevCtrl = nil
            case 86: // V
                guard let ny = lx.num() else { break loop }
                pos = rel ? CGPoint(x: pos.x, y: pos.y + ny) : CGPoint(x: pos.x, y: ny)
                cur.append(pos); prevCtrl = nil
            case 67: // C
                guard let x1 = lx.num(), let y1 = lx.num(), let x2 = lx.num(), let y2 = lx.num(), let x = lx.num(), let y = lx.num() else { break loop }
                let p1 = rel ? CGPoint(x: pos.x + x1, y: pos.y + y1) : CGPoint(x: x1, y: y1)
                let p2 = rel ? CGPoint(x: pos.x + x2, y: pos.y + y2) : CGPoint(x: x2, y: y2)
                let p3 = rel ? CGPoint(x: pos.x + x, y: pos.y + y) : CGPoint(x: x, y: y)
                for k in 1...12 { cur.append(cubic(pos, p1, p2, p3, CGFloat(k) / 12)) }
                pos = p3; prevCtrl = p2
            case 83: // S
                guard let x2 = lx.num(), let y2 = lx.num(), let x = lx.num(), let y = lx.num() else { break loop }
                let p1: CGPoint
                if let pc = prevCtrl, prevCmd == 67 || prevCmd == 83 {
                    p1 = CGPoint(x: 2*pos.x - pc.x, y: 2*pos.y - pc.y)
                } else { p1 = pos }
                let p2 = rel ? CGPoint(x: pos.x + x2, y: pos.y + y2) : CGPoint(x: x2, y: y2)
                let p3 = rel ? CGPoint(x: pos.x + x, y: pos.y + y) : CGPoint(x: x, y: y)
                for k in 1...12 { cur.append(cubic(pos, p1, p2, p3, CGFloat(k) / 12)) }
                pos = p3; prevCtrl = p2
            case 81: // Q
                guard let x1 = lx.num(), let y1 = lx.num(), let x = lx.num(), let y = lx.num() else { break loop }
                let p1 = rel ? CGPoint(x: pos.x + x1, y: pos.y + y1) : CGPoint(x: x1, y: y1)
                let p2 = rel ? CGPoint(x: pos.x + x, y: pos.y + y) : CGPoint(x: x, y: y)
                for k in 1...10 { cur.append(quad(pos, p1, p2, CGFloat(k) / 10)) }
                pos = p2; prevCtrl = p1
            case 84: // T
                guard let x = lx.num(), let y = lx.num() else { break loop }
                let p1: CGPoint
                if let pc = prevCtrl, prevCmd == 81 || prevCmd == 84 {
                    p1 = CGPoint(x: 2*pos.x - pc.x, y: 2*pos.y - pc.y)
                } else { p1 = pos }
                let p2 = rel ? CGPoint(x: pos.x + x, y: pos.y + y) : CGPoint(x: x, y: y)
                for k in 1...10 { cur.append(quad(pos, p1, p2, CGFloat(k) / 10)) }
                pos = p2; prevCtrl = p1
            case 65: // A
                guard let rx = lx.num(), let ry = lx.num(), let rot = lx.num() else { break loop }
                let large = lx.flag(), sweep = lx.flag()
                guard let x = lx.num(), let y = lx.num() else { break loop }
                let p1 = rel ? CGPoint(x: pos.x + x, y: pos.y + y) : CGPoint(x: x, y: y)
                cur.append(contentsOf: arcPts(pos, rx, ry, rot, large, sweep, p1))
                pos = p1; prevCtrl = nil
            case 90: // Z
                if !cur.isEmpty { cur.append(startPt); polys.append(cur); cur = [] }
                pos = startPt; prevCtrl = nil
            default:
                break loop
            }
            prevCmd = upper
        }
        if !cur.isEmpty { polys.append(cur) }
        return polys
    }
}

struct BrandIconView: View {
    let iconKey: String
    var color: Color = Color(red: 136/255, green: 142/255, blue: 156/255)

    private static let cache: [String: BrandIconGeometry] = {
        var m: [String: BrandIconGeometry] = [:]
        m["kimi"] = BrandIconGeometry(def: BrandIconCatalog.kimi)
        m["opendesign"] = BrandIconGeometry(def: BrandIconCatalog.opendesign)
        m["minimax"] = BrandIconGeometry(def: BrandIconCatalog.minimax)
        m["deepseek"] = BrandIconGeometry(def: BrandIconCatalog.deepseek)
        m["opencode"] = BrandIconGeometry(def: BrandIconCatalog.opencode)
        m["workbuddy"] = BrandIconGeometry(def: BrandIconCatalog.workbuddy)
        return m
    }()

    var body: some View {
        GeometryReader { geo in
            let def = iconKey == "kimi" ? BrandIconCatalog.kimi
                : iconKey == "opendesign" ? BrandIconCatalog.opendesign
                : iconKey == "minimax" ? BrandIconCatalog.minimax
                : iconKey == "deepseek" ? BrandIconCatalog.deepseek
                : iconKey == "workbuddy" ? BrandIconCatalog.workbuddy
                : BrandIconCatalog.opencode
            if let g = Self.cache[iconKey] {
                g.path(in: CGRect(origin: .zero, size: geo.size))
                    .fill(color, style: FillStyle(eoFill: def.evenOdd))
            }
        }
    }
}
