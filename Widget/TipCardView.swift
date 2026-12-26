import SwiftUI

// Dark gradient detail card — visual 1:1 port of windows/src/tip.rs (width 480).
struct TipCardView: View {
    let model: TipModel

    private let cardW: CGFloat = 430

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Rectangle().fill(Color.white.opacity(0.10)).frame(height: 1)
                .padding(.top, 9).padding(.bottom, 9)

            let grids = model.gridBlocks
            if !grids.isEmpty {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    ForEach(grids) { blk in
                        SubscriptionTile(blk: blk)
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
                    .padding(.top, grids.isEmpty ? 0 : 5)
            }

            if !model.tokenGroups.isEmpty {
                tokenSection
                    .padding(.top, grids.isEmpty && model.balanceBlocks.isEmpty ? 0 : 10)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 12)
        .padding(.bottom, 12)
        .frame(width: cardW, alignment: .leading)
        .glassEffect(
            .regular.tint(Color(red: 15/255, green: 22/255, blue: 52/255).opacity(0.35)),
            in: RoundedRectangle(cornerRadius: 16, style: .continuous)
        )
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("AI 用量")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Color(red: 206/255, green: 214/255, blue: 238/255))
                Spacer()
                Text(model.footer)
                    .font(.system(size: 11))
                    .foregroundStyle(TipPalette.muted)
            }
            .frame(height: 16)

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
            .frame(height: 38, alignment: .bottom)

            HStack(spacing: 6) {
                if !model.tokenSubline.isEmpty {
                    Circle().fill(TipPalette.accent(for: "kimi")).frame(width: 6, height: 6)
                    Text(model.tokenSubline)
                        .font(.system(size: 11.5))
                        .foregroundStyle(TipPalette.ink2)
                        .lineLimit(1)
                } else {
                    Text("正在统计今日 Token…")
                        .font(.system(size: 11.5))
                        .foregroundStyle(TipPalette.muted)
                }
            }
            .frame(height: 20, alignment: .bottom)
        }
    }

    private var tokenSection: some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle().fill(Color.white.opacity(0.10)).frame(height: 1).padding(.bottom, 9)
            HStack {
                Text("今日 Token 明细")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(TipPalette.ink2)
                Spacer()
                Text("按调用端占比")
                    .font(.system(size: 10.5))
                    .foregroundStyle(TipPalette.muted)
            }
            .frame(height: 16)
            .padding(.bottom, 6)

            let groups = model.tokenGroups
            if groups.count <= 2 {
                HStack(alignment: .top, spacing: 16) {
                    ForEach(Array(groups.enumerated()), id: \.offset) { idx, g in
                        TokenGroupView(group: g, accent: TipPalette.groupAccent(idx), total: model.tokenStats?.total ?? 1)
                    }
                }
            } else {
                VStack(spacing: 10) {
                    ForEach(Array(groups.enumerated()), id: \.offset) { idx, g in
                        TokenGroupView(group: g, accent: TipPalette.groupAccent(idx), total: model.tokenStats?.total ?? 1)
                    }
                }
            }
        }
    }

}

private struct SubscriptionTile: View {
    let blk: TipBlock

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
            .frame(height: 22)

            let barRows = blk.rows.filter { $0.fill != nil }
            if !barRows.isEmpty {
                HStack(spacing: 8) {
                    ForEach(barRows) { row in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(row.label)
                                    .font(.system(size: 11))
                                    .foregroundStyle(TipPalette.ink2)
                                Spacer()
                                Text(row.value)
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .monospacedDigit()
                                    .foregroundStyle(TipPalette.statusInk(row.used))
                            }
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(Color.white.opacity(0.12))
                                    Capsule()
                                        .fill(TipPalette.accent(for: blk.icon))
                                        .frame(width: max(geo.size.height, geo.size.width * min(max(row.fill ?? 0, 0), 100) / 100))
                                }
                            }
                            .frame(height: 4.5)
                            if !row.note.isEmpty {
                                Text(row.note == "已重置" ? "已重置" : row.note)
                                    .font(.system(size: 10))
                                    .foregroundStyle(TipPalette.muted)
                                    .lineLimit(1)
                                    .minimumScaleFactor(0.8)
                            } else {
                                Text(" ").font(.system(size: 10))
                            }
                        }
                    }
                }
                .padding(.top, 8)
            }

            let extraRows = blk.rows.filter { $0.fill == nil }
            if !extraRows.isEmpty {
                VStack(spacing: 2) {
                    ForEach(extraRows) { row in
                        HStack {
                            Text(row.label).font(.system(size: 11)).foregroundStyle(TipPalette.muted)
                            Spacer()
                            Text(row.value).font(.system(size: 11.5, weight: .medium)).monospacedDigit().foregroundStyle(TipPalette.ink)
                        }
                        .frame(height: 18)
                    }
                }
                .padding(.top, barRows.isEmpty ? 4 : 4)
            }

            let lines = Array(blk.lines.prefix(3))
            if !lines.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(lines, id: \.self) { ln in
                        Text(ln)
                            .font(.system(size: 10))
                            .foregroundStyle(TipPalette.muted)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(.top, (barRows.isEmpty && extraRows.isEmpty) ? 4 : 4)
            }

            Spacer(minLength: 6)
            UsageSparkline(series: blk.series)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(height: 138, alignment: .top)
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
        .accessibilityLabel("本月每日用量折线")
    }
}


private struct TokenGroupView: View {
    let group: TokenGroup
    let accent: Color
    let total: Int64

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                RoundedRectangle(cornerRadius: 1.8).fill(accent).frame(width: 6, height: 6)
                Text(group.source).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(TipPalette.ink)
                Spacer()
                Text(WidgetFormatters.fmtToken(group.subtotal)).font(.system(size: 11.5, weight: .semibold)).monospacedDigit().foregroundStyle(TipPalette.ink)
                Text(WidgetFormatters.tokenPct(group.subtotal, total)).font(.system(size: 10.5)).monospacedDigit().foregroundStyle(TipPalette.muted).frame(minWidth: 28, alignment: .trailing)
            }
            .frame(height: 16)

            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(Color.white.opacity(0.10))
                    Capsule().fill(accent).frame(width: max(geo.size.height, geo.size.width * CGFloat(Double(group.subtotal) / Double(max(total, 1)))))
                }
            }
            .frame(height: 4)
            .padding(.top, 5).padding(.bottom, 8)

            VStack(spacing: 0) {
                ForEach(group.items.prefix(4), id: \.label) { it in
                    HStack {
                        RoundedRectangle(cornerRadius: 1.5).fill(TipPalette.accentForLabel(it.label)).frame(width: 5, height: 5)
                        Text(it.label).font(.system(size: 11)).foregroundStyle(TipPalette.ink2)
                        Spacer()
                        Text(WidgetFormatters.fmtToken(it.count)).font(.system(size: 11)).monospacedDigit().foregroundStyle(TipPalette.ink)
                        Text(WidgetFormatters.tokenPct(it.count, total)).font(.system(size: 10.5)).monospacedDigit().foregroundStyle(TipPalette.muted).frame(minWidth: 28, alignment: .trailing)
                    }
                    .frame(height: 19.5)
                }
            }
        }
    }
}
