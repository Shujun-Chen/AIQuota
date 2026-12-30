import SwiftUI
import AppKit

// Dark gradient detail card — mirrors windows/src/tip.rs:
// 头部「今日用量」= 当天 token 总量，明细不再在卡片里重复，只留额度卡 + 余额行。
struct TipCardView: View {
    let model: TipModel

    private let cardW: CGFloat = 430
    // 额度卡内小字可用宽度：((430 - 内边距 32 - 列间距 10) / 2) - 卡片内边距 24
    private let noteWidth: CGFloat = 170

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Rectangle().fill(Color.white.opacity(0.10)).frame(height: 1)
                .padding(.top, 12).padding(.bottom, 10)

            let grids = model.gridBlocks
            if !grids.isEmpty {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    ForEach(grids) { blk in
                        SubscriptionTile(blk: blk, noteWidth: noteWidth)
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
                    .padding(.top, grids.isEmpty ? 0 : 8)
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

private struct SubscriptionTile: View {
    let blk: TipBlock
    let noteWidth: CGFloat

    private var barRows: [TipRow] { blk.rows.filter { $0.fill != nil } }
    private var extraRows: [TipRow] { blk.rows.filter { $0.fill == nil } }
    private var hasSpark: Bool { blk.series.contains(where: { $0 > 0 }) }

    private struct NoteLine {
        let text: String
        let size: CGFloat
        let height: CGFloat
    }

    // 小字自适应：优先整行排下，字号逐级下调（9.5 → 9.0 → 8.5），实在放不下才折两行。
    private func noteMetrics(_ text: String) -> (size: CGFloat, lines: Int) {
        for size in [CGFloat(9.5), 9.0, 8.5] {
            let w = (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size)]).width
            if w <= noteWidth { return (size, 1) }
        }
        return (8.5, 2)
    }

    private var noteLines: [NoteLine] {
        Array(blk.lines.prefix(3)).map { text in
            let m = noteMetrics(text)
            return NoteLine(text: text, size: m.size, height: m.lines == 1 ? 14.5 : 24)
        }
    }

    private var tileHeight: CGFloat {
        var h: CGFloat = 12 + 19 + 8          // 上留白 + 标题行 + 标题下留白
        if !barRows.isEmpty { h += 6 + 35 }  // 窗口条（标签 13 + 条 4 + 重置 12 + 间距 6）
        if !extraRows.isEmpty { h += (barRows.isEmpty ? 0 : 2) + CGFloat(extraRows.count) * 15 }
        let notes = noteLines
        if !notes.isEmpty { h += (barRows.isEmpty && extraRows.isEmpty ? 0 : 2) + notes.reduce(0) { $0 + $1.height } }
        if hasSpark { h += 6 + 16 }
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

            let notes = noteLines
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

            if hasSpark {
                UsageSparkline(series: blk.series)
                    .padding(.top, 6)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 12)
        .frame(height: tileHeight, alignment: .top)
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
