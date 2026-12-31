import SwiftUI
import AppKit

// Dark detail card — mirrors windows/src/tip.rs (feat/windows-widget @ 1476a2f):
//  - 整张卡片按 TIP_SCALE = 0.9 等比缩小（字号、间距、图标同步变小）
//  - 小圆角收边（6px），圆角不再走大圆角桌面风
//  - 额度卡去掉底色与描边，纯靠列间距 + 标题/彩条分区；列间距 8px、列内缩进 5px
//  - 同一行折线图按行底对齐（内容少的列不再上浮）
//  - 余额/积分并进「今日用量」大数字所在行右侧（放不下回退底部紧凑条），备注另起小字
//  - 更新时间移到右下角小字

private let tipScale: CGFloat = 0.9
private func s(_ v: CGFloat) -> CGFloat { v * tipScale }

// 与 Windows Geo::new(tight) 对齐的留白参数（tight = 1 标准，0 最紧）。
private struct TipGeo {
    let padTop: CGFloat
    let padBottom: CGFloat
    let divGapTop: CGFloat
    let divGapBot: CGFloat
    let gridGapY: CGFloat
    let tilePadY: CGFloat
    let tilePadBottom: CGFloat
    let tileHeaderGap: CGFloat
    let extraH: CGFloat
    let lineH: CGFloat
    let sparkH: CGFloat

    init(tight: Double) {
        let t = min(max(tight, 0), 1)
        let g = 0.10 + 0.90 * t
        let c = 0.78 + 0.22 * t
        padTop = max(14.0 * g, 4.0) * tipScale
        padBottom = max(18.0 * g, 4.0) * tipScale
        divGapTop = max(16.0 * g, 3.0) * tipScale
        divGapBot = max(14.0 * g, 3.0) * tipScale
        gridGapY = max(14.0 * g, 4.0) * tipScale
        tilePadY = max(12.0 * g, 8.0) * tipScale
        tilePadBottom = max(12.0 * g, 5.0) * tipScale
        tileHeaderGap = max(8.0 * g, 2.0) * tipScale
        extraH = 14.0 * c * tipScale
        lineH = 14.5 * c * tipScale
        sparkH = 16.0 * c * tipScale
    }
}

private struct AssetEntry {
    let icon: String
    let title: String
    let value: String
}

private struct TipRowItem {
    let block: TipBlock
    let span: Bool
}

struct TipCardView: View {
    let model: TipModel

    private let gridGapX: CGFloat = s(8)
    private let tilePadX: CGFloat = s(5)
    private let padX: CGFloat = s(14)

    private var blocks: [TipBlock] { model.gridBlocks }
    private var balances: [TipBlock] { model.balanceBlocks }

    // Windows grid_cols：1 张→1 列；2 张→2 列；3 张→3 列（卡片加宽）；4+→2 列。
    private var cols: Int {
        switch blocks.count {
        case 0, 1: return 1
        case 2: return 2
        case 3: return 3
        default: return 2
        }
    }

    // Windows card_width：每列至少 176px（逻辑像素），最小卡宽 480，最后乘 0.9。
    private var cardW: CGFloat {
        let need = CGFloat(cols) * 176 + CGFloat(max(cols - 1, 0)) * 8 + 28
        return s(max(need, 480))
    }

    private var innerW: CGFloat { cardW - padX * 2 }
    private var tileW: CGFloat { (innerW - gridGapX * CGFloat(max(cols - 1, 0))) / CGFloat(cols) }

    private var rowItems: [[TipRowItem]] {
        var rows: [[TipRowItem]] = []
        var idx = 0
        while idx < blocks.count {
            let count = min(cols, blocks.count - idx)
            let span = count == 1 && cols > 1
            rows.append(blocks[idx..<(idx + count)].map { TipRowItem(block: $0, span: span) })
            idx += count
        }
        return rows
    }

    private func contentWidth(for item: TipRowItem) -> CGFloat {
        (item.span ? innerW : tileW) - tilePadX * 2
    }

    private static func measure(_ text: String, size: CGFloat, weight: NSFont.Weight = .regular) -> CGFloat {
        (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: weight)]).width
    }

    private var assetEntries: [AssetEntry] {
        balances.compactMap { blk in
            var value = blk.subtitle
            for r in blk.rows where r.fill == nil {
                if !value.isEmpty { value += " · " }
                value += "\(r.label) \(r.value)"
            }
            if blk.title.isEmpty && value.isEmpty { return nil }
            return AssetEntry(icon: blk.icon, title: blk.title, value: value)
        }
    }

    private var assetLineWidth: CGFloat {
        let iconS = s(12), gapName = s(4), gapVal = s(8), sep = s(14)
        var w: CGFloat = 0
        for (i, e) in assetEntries.enumerated() {
            if i > 0 { w += sep }
            if !e.icon.isEmpty { w += iconS + gapName }
            w += Self.measure(e.title, size: s(11))
            if !e.value.isEmpty {
                w += gapVal + Self.measure(e.value, size: s(12), weight: .semibold)
            }
        }
        return w
    }

    private var assetsFit: Bool {
        guard !assetEntries.isEmpty else { return false }
        let numW = Self.measure(model.bigNumber.0, size: s(40), weight: .bold)
        let unitW = model.bigNumber.1.isEmpty ? 0 : s(7) + Self.measure(model.bigNumber.1, size: s(15), weight: .semibold)
        return numW + unitW + s(24) + assetLineWidth <= innerW
    }

    // 预留高度：估算整卡高度，超出目标（300*0.9）时按比例收紧留白（与 Windows Geo 逻辑一致）。
    private var geo: TipGeo {
        func height(for g: TipGeo) -> CGFloat {
            var h = g.padTop + s(15) + s(42) + g.divGapTop + 1 + g.divGapBot
            for (ri, row) in rowItems.enumerated() {
                h += rowHeight(row, geo: g)
                if ri + 1 < rowItems.count { h += g.gridGapY }
            }
            if !balances.isEmpty && !assetsFit {
                h += s(12) + CGFloat((balances.count + 2) / 3) * s(22)
            }
            if assetsFit {
                h += CGFloat(balanceNoteCount) * g.lineH
            }
            if !model.footer.isEmpty { h += s(6) + s(12) }
            h += g.padBottom
            return h
        }
        let full = TipGeo(tight: 1)
        let minG = TipGeo(tight: 0)
        let target = s(300)
        let h1 = height(for: full), h0 = height(for: minG)
        if h1 > target, h1 > h0 {
            let tight = Double(min(max((target - h0) / (h1 - h0), 0), 1))
            return TipGeo(tight: tight)
        }
        return full
    }

    private var balanceNoteCount: Int {
        balances.reduce(0) { $0 + $1.lines.prefix(3).count }
    }

    private func rowHeight(_ row: [TipRowItem], geo: TipGeo) -> CGFloat {
        let maxH = row.map { SubscriptionTile.intrinsicHeight(blk: $0.block, contentWidth: contentWidth(for: $0), geo: geo) }.max() ?? s(70)
        return max(maxH, s(70))
    }

    private func gridRowView(_ row: [TipRowItem], geo: TipGeo) -> some View {
        let rh = rowHeight(row, geo: geo)
        // 本行所有折线图共用一条底边：取本行有折线的卡里内容最高的位置
        let sparkRel = row
            .filter { $0.block.series.contains(where: { $0 > 0 }) }
            .map { SubscriptionTile.intrinsicHeight(blk: $0.block, contentWidth: contentWidth(for: $0), geo: geo) - geo.tilePadBottom }
            .max() ?? (rh - geo.tilePadBottom)
        return HStack(alignment: .top, spacing: gridGapX) {
            ForEach(row, id: \.block.id) { item in
                SubscriptionTile(
                    blk: item.block,
                    contentWidth: contentWidth(for: item),
                    geo: geo,
                    height: rh,
                    sparkBottom: sparkRel
                )
                .frame(width: item.span ? innerW : tileW, height: rh, alignment: .topLeading)
            }
        }
    }

    var body: some View {
        let g = geo
        VStack(alignment: .leading, spacing: 0) {
            header(geo: g)

            Rectangle().fill(Color.white.opacity(0.10)).frame(height: 1)
                .padding(.top, g.divGapTop).padding(.bottom, g.divGapBot)

            let rows = rowItems
            if !rows.isEmpty {
                VStack(spacing: g.gridGapY) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                        gridRowView(row, geo: g)
                    }
                }
            }

            if !balances.isEmpty && !assetsFit {
                BalanceStripView(balances: balances)
                    .padding(.top, rows.isEmpty ? 0 : s(12))
            }

            if assetsFit && !balances.isEmpty {
                BalanceNotesView(balances: balances, lineHeight: g.lineH)
                    .padding(.top, s(2))
            }

            if !model.footer.isEmpty {
                Text(model.footer)
                    .font(.system(size: s(9.5)))
                    .foregroundStyle(TipPalette.faint)
                    .frame(maxWidth: .infinity, minHeight: s(12), alignment: .trailing)
                    .padding(.top, s(6))
            }
        }
        .padding(.horizontal, padX)
        .padding(.top, g.padTop)
        .padding(.bottom, g.padBottom)
        .frame(width: cardW, alignment: .leading)
        .glassEffect(
            .regular.tint(Color(red: 13/255, green: 19/255, blue: 46/255).opacity(0.55)),
            in: RoundedRectangle(cornerRadius: 6, style: .continuous)
        )
        .background(
            RoundedRectangle(cornerRadius: 6, style: .continuous)
                .fill(Color(red: 13/255, green: 19/255, blue: 46/255).opacity(0.82))
                .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(Color.white.opacity(0.14), lineWidth: 1))
        )
    }

    private func header(geo: TipGeo) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("今日用量")
                .font(.system(size: s(13), weight: .semibold))
                .foregroundStyle(Color(red: 206/255, green: 214/255, blue: 238/255))
                .frame(height: s(15), alignment: .leading)

            HStack(alignment: .lastTextBaseline, spacing: s(7)) {
                Text(model.bigNumber.0)
                    .font(.system(size: s(40), weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(TipPalette.ink)
                    .layoutPriority(2)
                Text(model.bigNumber.1)
                    .font(.system(size: s(15), weight: .semibold))
                    .foregroundStyle(Color(red: 196/255, green: 204/255, blue: 232/255))
                Spacer(minLength: s(12))
                if assetsFit {
                    assetLine
                        .layoutPriority(1)
                }
            }
            .frame(height: s(42), alignment: .bottom)
        }
    }

    private var assetLine: some View {
        let iconS = s(12), gapName = s(4), gapVal = s(8), sep = s(14)
        return HStack(alignment: .lastTextBaseline, spacing: 0) {
            ForEach(Array(assetEntries.enumerated()), id: \.offset) { i, e in
                if i > 0 {
                    Text("·")
                        .font(.system(size: s(11)))
                        .foregroundStyle(TipPalette.faint)
                        .frame(width: sep, alignment: .center)
                }
                HStack(alignment: .center, spacing: gapName) {
                    if !e.icon.isEmpty {
                        BrandIconView(iconKey: e.icon, color: TipPalette.accent(for: e.icon))
                            .frame(width: iconS, height: iconS)
                            .alignmentGuide(.lastTextBaseline) { d in d.height * 0.3 }
                    }
                    Text(e.title)
                        .font(.system(size: s(11)))
                        .foregroundStyle(TipPalette.ink2)
                        .lineLimit(1)
                }
                if !e.value.isEmpty {
                    Text(e.value)
                        .font(.system(size: s(12), weight: .semibold))
                        .monospacedDigit()
                        .foregroundStyle(TipPalette.ink)
                        .lineLimit(1)
                        .padding(.leading, gapVal)
                }
            }
        }
        .fixedSize(horizontal: true, vertical: false)
    }
}

// 回退模式：底部紧凑余额条（每行最多 3 项，图标 + 名称 + 数值紧跟其后）。
private struct BalanceStripView: View {
    let balances: [TipBlock]

    private var columns: Int { max(min(balances.count, 3), 1) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(0..<((balances.count + columns - 1) / columns), id: \.self) { r in
                HStack(spacing: 0) {
                    ForEach(0..<columns, id: \.self) { c in
                        let idx = r * columns + c
                        if idx < balances.count {
                            let blk = balances[idx]
                            HStack(alignment: .center, spacing: s(5)) {
                                BrandIconView(iconKey: blk.icon, color: TipPalette.accent(for: blk.icon))
                                    .frame(width: s(12), height: s(12))
                                Text(blk.title)
                                    .font(.system(size: s(11.5)))
                                    .foregroundStyle(TipPalette.ink2)
                                    .lineLimit(1)
                                let val = valueString(blk)
                                if !val.isEmpty {
                                    Text(val)
                                        .font(.system(size: s(13)))
                                        .fontWeight(.semibold)
                                        .monospacedDigit()
                                        .foregroundStyle(TipPalette.ink)
                                        .lineLimit(1)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .frame(minHeight: s(22))
                        } else {
                            Color.clear.frame(maxWidth: .infinity, minHeight: s(22))
                        }
                    }
                }
            }
            BalanceNotesView(balances: balances, lineHeight: s(14.5))
        }
    }

    private func valueString(_ blk: TipBlock) -> String {
        var val = blk.subtitle
        for r in blk.rows where r.fill == nil {
            if !val.isEmpty { val += " · " }
            val += "\(r.label) \(r.value)"
        }
        return val
    }
}

private struct BalanceNotesView: View {
    let balances: [TipBlock]
    let lineHeight: CGFloat

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(notes.enumerated()), id: \.offset) { _, item in
                Text(item.text)
                    .font(.system(size: s(10.5)))
                    .foregroundStyle(item.isError ? TipPalette.hot : TipPalette.muted)
                    .lineLimit(1)
                    .frame(height: lineHeight, alignment: .leading)
            }
        }
    }

    private var notes: [(text: String, isError: Bool)] {
        var out: [(String, Bool)] = []
        for blk in balances {
            for ln in blk.lines.prefix(3) {
                let txt = "\(blk.title)：\(ln)"
                out.append((txt, ln.contains("失败") || ln.contains("错误")))
            }
        }
        return out
    }
}

private struct SubscriptionTile: View {
    let blk: TipBlock
    let contentWidth: CGFloat
    let geo: TipGeo
    let height: CGFloat
    let sparkBottom: CGFloat

    private var barRows: [TipRow] { blk.rows.filter { $0.fill != nil } }
    private var extraRows: [TipRow] { blk.rows.filter { $0.fill == nil } }
    private var hasSpark: Bool { blk.series.contains(where: { $0 > 0 }) }

    private struct NoteLine {
        let text: String
        let size: CGFloat
        let lines: Int
    }

    // 小字自适应：优先整行排下，字号逐级下调（9.5 → 9.0 → 8.5），实在放不下才折两行。
    private static func noteMetrics(_ text: String, width: CGFloat) -> (size: CGFloat, lines: Int) {
        for size in [CGFloat(9.5), 9.0, 8.5] {
            let w = (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size * tipScale)]).width
            if w <= width { return (size * tipScale, 1) }
        }
        return (8.5 * tipScale, 2)
    }

    private static func noteLines(for blk: TipBlock, width: CGFloat) -> [NoteLine] {
        Array(blk.lines.prefix(3)).map { text in
            let m = noteMetrics(text, width: width)
            return NoteLine(text: text, size: m.size, lines: m.lines)
        }
    }

    // 内容自然高度（对齐 Windows 的 tile_height 公式）。
    static func intrinsicHeight(blk: TipBlock, contentWidth: CGFloat, geo: TipGeo) -> CGFloat {
        let fills = blk.rows.filter { $0.fill != nil }.count
        let extras = blk.rows.filter { $0.fill == nil }.count
        let notes = noteLines(for: blk, width: contentWidth)
        var h: CGFloat = geo.tilePadY + s(19) + geo.tileHeaderGap
        if fills > 0 { h += s(30) }
        if extras > 0 {
            if fills > 0 { h += s(2) }
            h += CGFloat(extras) * geo.extraH
        }
        if !notes.isEmpty {
            if fills > 0 || extras > 0 { h += s(2) }
            for n in notes { h += CGFloat(n.lines) * geo.lineH }
        }
        if blk.series.contains(where: { $0 > 0 }) { h += s(6) + geo.sparkH }
        h += geo.tilePadBottom
        return h
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: s(5)) {
                BrandIconView(iconKey: blk.icon, color: TipPalette.accent(for: blk.icon))
                    .frame(width: s(14), height: s(14))
                Text(blk.title)
                    .font(.system(size: s(13.5), weight: .bold))
                    .foregroundStyle(TipPalette.ink)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
                if !blk.tag.isEmpty {
                    Text(blk.tag)
                        .font(.system(size: s(10)))
                        .foregroundStyle(TipPalette.muted)
                        .lineLimit(1)
                }
                Spacer(minLength: s(2))
                if !blk.subtitle.isEmpty {
                    Text(blk.subtitle)
                        .font(.system(size: s(11.5), weight: .semibold))
                        .monospacedDigit()
                        .foregroundStyle(TipPalette.ink)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                } else if barRows.isEmpty && !blk.headline.isEmpty {
                    Text(blk.headline)
                        .font(.system(size: s(14.5), weight: .bold))
                        .monospacedDigit()
                        .foregroundStyle(TipPalette.statusInk(blk.headlineUsed))
                }
            }
            .frame(height: s(19))
            .padding(.bottom, geo.tileHeaderGap)

            if !barRows.isEmpty {
                let compact = barRows.count >= 3
                HStack(spacing: compact ? s(4) : s(10)) {
                    ForEach(barRows) { row in
                        VStack(alignment: .leading, spacing: 0) {
                            HStack(spacing: s(2)) {
                                Text(row.label)
                                    .font(.system(size: s(11.5)))
                                    .foregroundStyle(TipPalette.ink2)
                                    .lineLimit(1)
                                Spacer(minLength: 0)
                                Text(row.value)
                                    .font(.system(size: s(11.5), weight: .semibold))
                                    .monospacedDigit()
                                    .foregroundStyle(TipPalette.statusInk(row.used))
                                    .lineLimit(1)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .layoutPriority(1)
                            }
                            .frame(height: s(11))
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(Color.white.opacity(0.12))
                                    Capsule()
                                        .fill(TipPalette.accent(for: blk.icon))
                                        .frame(width: max(geo.size.height, geo.size.width * min(max(row.fill ?? 0, 0), 100) / 100))
                                }
                            }
                            .frame(height: s(4.5))
                            .padding(.top, s(2.5))
                            Text(row.note)
                                .font(.system(size: s(compact ? 9.5 : 10.5)))
                                .foregroundStyle(TipPalette.muted)
                                .lineLimit(1)
                                .frame(height: s(11), alignment: .topLeading)
                                .padding(.top, s(1))
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .frame(height: s(30), alignment: .top)
            }

            if !extraRows.isEmpty {
                VStack(spacing: 0) {
                    ForEach(extraRows) { row in
                        HStack {
                            Text(row.label).font(.system(size: s(11.5))).foregroundStyle(TipPalette.muted)
                            Spacer()
                            Text(row.value).font(.system(size: s(11.5), weight: .semibold)).monospacedDigit().foregroundStyle(TipPalette.ink)
                        }
                        .frame(height: geo.extraH)
                    }
                }
                .padding(.top, barRows.isEmpty ? 0 : s(2))
            }

            let notes = SubscriptionTile.noteLines(for: blk, width: contentWidth)
            if !notes.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(notes.indices, id: \.self) { i in
                        Text(notes[i].text)
                            .font(.system(size: notes[i].size))
                            .foregroundStyle(notes[i].text.contains("失败") || notes[i].text.contains("错误") ? TipPalette.hot : TipPalette.muted)
                            .lineLimit(notes[i].lines == 1 ? 1 : 2)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(height: CGFloat(notes[i].lines) * geo.lineH, alignment: .topLeading)
                    }
                }
                .padding(.top, (barRows.isEmpty && extraRows.isEmpty) ? 0 : s(2))
            }

            // 折线按行底对齐：同一行所有折线底边落在 sparkBottom 上。
            Spacer(minLength: 0)
            if hasSpark {
                UsageSparkline(series: blk.series, color: TipPalette.accent(for: blk.icon))
                    .frame(height: geo.sparkH)
                    .padding(.bottom, max(0, (height - geo.tilePadBottom) - sparkBottom))
            }
        }
        .padding(.horizontal, s(5))
        .padding(.top, geo.tilePadY)
        .padding(.bottom, geo.tilePadBottom)
    }
}

// Compact stock-style daily usage line (line + end dot for today).
private struct UsageSparkline: View {
    let series: [Int64]
    var color: Color = Color(red: 190/255, green: 196/255, blue: 212/255)

    var body: some View {
        Canvas { ctx, size in
            let h = size.height - 1.5
            guard series.contains(where: { $0 > 0 }) else { return }
            let n = series.count
            let maxV = Double(series.max() ?? 1)
            let step = n > 1 ? size.width / CGFloat(n - 1) : 0
            let midX = size.width / 2
            func pt(_ i: Int) -> CGPoint {
                let v = Double(series[i]) / maxV
                return CGPoint(x: n > 1 ? CGFloat(i) * step : midX, y: h - CGFloat(v) * (h - 1.5))
            }
            let c = color

            var line = Path()
            var area = Path()
            for i in 0..<n {
                let p = pt(i)
                if i == 0 {
                    line.move(to: p)
                    area.move(to: CGPoint(x: p.x, y: h))
                    area.addLine(to: p)
                } else {
                    line.addLine(to: p)
                    area.addLine(to: p)
                }
            }
            if let last = series.indices.last {
                let p = pt(last)
                area.addLine(to: CGPoint(x: p.x, y: h))
                area.closeSubpath()
                ctx.fill(area, with: .color(c.opacity(0.12)))
            }
            ctx.stroke(line, with: .color(c), style: StrokeStyle(lineWidth: 1.2, lineCap: .round, lineJoin: .round))
            if let last = series.indices.last {
                let p = pt(last)
                ctx.fill(Path(ellipseIn: CGRect(x: p.x - 1.6, y: p.y - 1.6, width: 3.2, height: 3.2)), with: .color(c))
            }
        }
        .accessibilityLabel("近 7 日每日用量折线")
    }
}
