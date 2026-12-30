import SwiftUI
import AppKit

// Dark gradient detail card — mirrors windows/src/tip.rs:
// 头部「今日用量」= 当天 token 总量，明细不再在卡片里重复，只留额度卡 + 余额行。
struct TipCardView: View {
    let model: TipModel

    private let cardW: CGFloat = 430

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Rectangle().fill(Color.white.opacity(0.10)).frame(height: 1)
                .padding(.top, 12).padding(.bottom, 10)

            let rows = gridRows
            if !rows.isEmpty {
                VStack(spacing: 10) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                        SubscriptionRow(blocks: row, noteWidth: noteWidth(forColumns: row.count))
                    }
                }
            }

            if !model.balanceBlocks.isEmpty {
                let parts = model.balanceBlocks.map { blk -> String in
                    var s = blk.title
                    if !blk.tag.isEmpty { s += " " + blk.tag }
                    if !blk.subtitle.isEmpty { s += " " + blk.subtitle }
                    let extra = blk.lines.filter { !$0.isEmpty }.prefix(1)
                    if let e = extra.first { s += " · " + e }
                    return s
                }
                Text(parts.joined(separator: "  ·  "))
                    .font(.system(size: 10))
                    .foregroundStyle(TipPalette.muted)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .padding(.top, rows.isEmpty ? 0 : 8)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 12)
        .padding(.bottom, 12)
        .frame(width: cardW, alignment: .leading)
        .glassEffect(
            .regular.tint(Color(red: 13/255, green: 19/255, blue: 46/255).opacity(0.55)),
            in: RoundedRectangle(cornerRadius: 16, style: .continuous)
        )
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(Color(red: 13/255, green: 19/255, blue: 46/255).opacity(0.82))
        )
    }

    // 网格分行规则对齐 Windows（grid_cols）：1 张一列，2 张两列，更多按两列排；
    // 落单的一张独占整行。
    private var gridRows: [[TipBlock]] {
        let blocks = model.gridBlocks
        guard !blocks.isEmpty else { return [] }
        let cols = blocks.count <= 1 ? 1 : 2
        var rows: [[TipBlock]] = []
        var idx = 0
        while idx < blocks.count {
            let count = min(cols, blocks.count - idx)
            rows.append(Array(blocks[idx..<(idx + count)]))
            idx += count
        }
        return rows
    }

    // 单卡内小字可用宽度：卡片宽度减去内边距与列间距。
    private func noteWidth(forColumns cols: Int) -> CGFloat {
        let gaps = CGFloat(cols - 1) * 10
        let tileW = (cardW - 32 - gaps) / CGFloat(cols)
        return tileW - 24
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("今日用量")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Color(red: 206/255, green: 214/255, blue: 238/255))
                Spacer()
                Text(model.footer)
                    .font(.system(size: 11))
                    .foregroundStyle(TipPalette.muted)
            }
            .frame(height: 15)

            HStack(alignment: .lastTextBaseline, spacing: 7) {
                Text(model.bigNumber.0)
                    .font(.system(size: 34, weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(TipPalette.ink)
                Text(model.bigNumber.1)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Color(red: 196/255, green: 204/255, blue: 232/255))
            }
            .padding(.top, 1)
            .frame(height: 42, alignment: .bottom)
        }
    }
}

// 一行额度卡：整行统一高度（取该行最高的一张），所以上下边是一条线。
private struct SubscriptionRow: View {
    let blocks: [TipBlock]
    let noteWidth: CGFloat

    private var height: CGFloat {
        max(blocks.map { SubscriptionTile.intrinsicHeight(blk: $0, noteWidth: noteWidth) }.max() ?? 112, 70)
    }

    var body: some View {
        HStack(spacing: 10) {
            ForEach(blocks) { blk in
                SubscriptionTile(blk: blk, noteWidth: noteWidth, height: height)
                    .frame(maxWidth: .infinity)
            }
        }
        .frame(height: height, alignment: .top)
    }
}

private struct SubscriptionTile: View {
    let blk: TipBlock
    let noteWidth: CGFloat
    let height: CGFloat

    private var barRows: [TipRow] { blk.rows.filter { $0.fill != nil } }
    private var extraRows: [TipRow] { blk.rows.filter { $0.fill == nil } }
    private var hasSpark: Bool { blk.series.contains(where: { $0 > 0 }) }

    private struct NoteLine {
        let text: String
        let size: CGFloat
        let height: CGFloat
    }

    // 小字自适应：优先整行排下，字号逐级下调（9.5 → 9.0 → 8.5），实在放不下才折两行。
    private static func noteMetrics(_ text: String, width: CGFloat) -> (size: CGFloat, lines: Int) {
        for size in [CGFloat(9.5), 9.0, 8.5] {
            let w = (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size)]).width
            if w <= width { return (size, 1) }
        }
        return (8.5, 2)
    }

    private static func noteLines(for blk: TipBlock, width: CGFloat) -> [NoteLine] {
        Array(blk.lines.prefix(3)).map { text in
            let m = noteMetrics(text, width: width)
            return NoteLine(text: text, size: m.size, height: m.lines == 1 ? 14.5 : 24)
        }
    }

    // 内容自然高度（对齐 Windows 的 tile_height 公式）。
    static func intrinsicHeight(blk: TipBlock, noteWidth: CGFloat) -> CGFloat {
        let fills = blk.rows.filter { $0.fill != nil }
        let extras = blk.rows.filter { $0.fill == nil }
        let notes = noteLines(for: blk, width: noteWidth)
        var h: CGFloat = 12 + 19 + 8          // 上留白 + 标题行 + 标题下留白
        if !fills.isEmpty { h += 6 + 35 }   // 窗口条（标签 13 + 条 4 + 重置 12 + 间距 6）
        if !extras.isEmpty { h += (fills.isEmpty ? 0 : 2) + CGFloat(extras.count) * 15 }
        if !notes.isEmpty { h += (fills.isEmpty && extras.isEmpty ? 0 : 2) + notes.reduce(0) { $0 + $1.height } }
        if blk.series.contains(where: { $0 > 0 }) { h += 6 + 16 }
        return h + 12
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 5) {
                BrandIconView(iconKey: blk.icon, color: TipPalette.accent(for: blk.icon))
                    .frame(width: 14, height: 14)
                Text(blk.title)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundStyle(TipPalette.ink)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
                if !blk.tag.isEmpty {
                    Text(blk.tag)
                        .font(.system(size: 10))
                        .foregroundStyle(TipPalette.muted)
                }
                Spacer(minLength: 2)
                if !blk.subtitle.isEmpty {
                    Text(blk.subtitle)
                        .font(.system(size: 12, weight: .semibold))
                        .monospacedDigit()
                        .foregroundStyle(TipPalette.ink)
                } else if !blk.headline.isEmpty {
                    Text(blk.headline)
                        .font(.system(size: 13.5, weight: .bold))
                        .monospacedDigit()
                        .foregroundStyle(TipPalette.statusInk(blk.headlineUsed))
                }
            }
            .frame(height: 19)

            if !barRows.isEmpty {
                let compact = barRows.count >= 3
                HStack(spacing: compact ? 5 : 10) {
                    ForEach(barRows) { row in
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 2) {
                                Text(row.label)
                                    .font(.system(size: compact ? 10.5 : 11))
                                    .foregroundStyle(TipPalette.ink2)
                                    .lineLimit(1)
                                Spacer(minLength: 0)
                                Text(row.value)
                                    .font(.system(size: compact ? 11 : 11.5, weight: .semibold))
                                    .monospacedDigit()
                                    .foregroundStyle(TipPalette.statusInk(row.used))
                                    .lineLimit(1)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .layoutPriority(1)
                            }
                            .frame(height: 13)
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(Color.white.opacity(0.12))
                                    Capsule()
                                        .fill(TipPalette.accent(for: blk.icon))
                                        .frame(width: max(geo.size.height, geo.size.width * min(max(row.fill ?? 0, 0), 100) / 100))
                                }
                            }
                            .frame(height: 4)
                            Text(row.note.isEmpty ? " " : row.note)
                                .font(.system(size: 9.5))
                                .foregroundStyle(TipPalette.muted)
                                .lineLimit(1)
                                .frame(height: 12, alignment: .top)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(.top, 6)
            }

            if !extraRows.isEmpty {
                VStack(spacing: 0) {
                    ForEach(extraRows) { row in
                        HStack {
                            Text(row.label).font(.system(size: 11)).foregroundStyle(TipPalette.muted)
                            Spacer()
                            Text(row.value).font(.system(size: 11.5, weight: .medium)).monospacedDigit().foregroundStyle(TipPalette.ink)
                        }
                        .frame(height: 15)
                    }
                }
                .padding(.top, barRows.isEmpty ? 4 : 2)
            }

            let notes = SubscriptionTile.noteLines(for: blk, width: noteWidth)
            if !notes.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(notes.indices, id: \.self) { i in
                        Text(notes[i].text)
                            .font(.system(size: notes[i].size))
                            .foregroundStyle(TipPalette.muted)
                            .lineLimit(notes[i].height > 14.5 ? 2 : 1)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(height: notes[i].height, alignment: .top)
                    }
                }
                .padding(.top, (barRows.isEmpty && extraRows.isEmpty) ? 4 : 2)
            }

            // 折线钉在卡片底边：同一行里各家卡片的折线也在一条线上。
            if hasSpark {
                Spacer(minLength: 6)
                UsageSparkline(series: blk.series)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 12)
        .frame(height: height, alignment: .top)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(Color.white.opacity(0.045))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Color.white.opacity(0.10), lineWidth: 1))
        )
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

// Compact stock-style daily usage line (Chinese market convention: line red when the month trends up, green when down).
private struct UsageSparkline: View {
    let series: [Int64]

    private var lineColor: Color { Color(red: 190/255, green: 196/255, blue: 212/255) }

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
            let color = lineColor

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
                ctx.fill(area, with: .color(color.opacity(0.14)))
            }
            ctx.stroke(line, with: .color(color), style: StrokeStyle(lineWidth: 1.2, lineCap: .round, lineJoin: .round))
            if let last = series.indices.last {
                let p = pt(last)
                ctx.fill(Path(ellipseIn: CGRect(x: p.x - 1.6, y: p.y - 1.6, width: 3.2, height: 3.2)), with: .color(color))
            }
        }
        .frame(height: 16)
        .accessibilityLabel("近 7 日每日用量折线")
    }
}
