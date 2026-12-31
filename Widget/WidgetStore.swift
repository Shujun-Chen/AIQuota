import Foundation
import Combine

@MainActor
final class WidgetStore: ObservableObject {
    @Published var subscriptions: [WidgetSubscription] = []
    @Published var tokens: TokenStats? = nil
    @Published var lastRefresh: Date? = nil
    @Published var isRefreshing: Bool = false
    @Published var tipModel: TipModel = TipModel(blocks: [], footer: "", lastError: nil, tokenStats: nil)

    private var timer: Timer?
    private var inFlight = false
    // Cached previous successful snapshots keyed by ProviderID to preserve values on transient failures.
    private var lastGoodSnapshots: [ProviderID: Snapshot] = [:]
    // Per-provider daily usage series (last 7 days); rebuilt at most every 10 minutes.
    private var seriesCache: [String: [Int64]] = [:]
    private var seriesAt: Date? = nil

    func start() {
        guard timer == nil else { return }
        let t = Timer(timeInterval: 60, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in await self?.refresh(force: false) }
        }
        t.tolerance = 3
        RunLoop.main.add(t, forMode: .common)
        timer = t
        Task { await refresh(force: true) }
    }

    func stop() {
        timer?.invalidate()
        timer = nil
    }

    func refresh(force: Bool) async {
        if inFlight { return }
        if !force, let last = lastRefresh, Date().timeIntervalSince(last) < 10 { return }
        inFlight = true
        isRefreshing = true
        defer { isRefreshing = false; inFlight = false }

        let needSeries = seriesAt == nil || Date().timeIntervalSince(seriesAt!) > 600
        async let allRemote = Providers.fetchAllDisplayed()
        async let tokensTask = Task.detached(priority: .utility) { TokenCollector.collect() }.value
        async let odTask = OpenDesignPreflight.fetch()
        async let wbTask = WorkBuddyProvider.fetch()
        async let seriesTask = needSeries ? Task.detached(priority: .utility) { TokenCollector.collectDailySeries(days: 7) }.value : nil

        let (results, tok, od, wb, seriesNew) = await (allRemote, tokensTask, odTask, wbTask, seriesTask)
        if let seriesNew {
            seriesCache = seriesNew
            seriesAt = Date()
        }
        var adapted: [WidgetSubscription] = []
        for id in ProviderID.displayed {
            if let r = results[id] {
                switch r {
                case .success(let s):
                    lastGoodSnapshots[id] = s
                    adapted.append(adaptSnapshot(s))
                case .failure(let err):
                    if var prev = lastGoodSnapshots[id] {
                        prev.isStale = true
                        prev.error = err.message
                        adapted.append(adaptSnapshot(prev))
                    }
                }
            }
        }
        if let od {
            adapted.append(od)
        }
        if let wb {
            adapted.append(wb)
        }
        self.subscriptions = orderWidgetSubscriptions(adapted)
        self.tokens = tok
        self.lastRefresh = Date()
        self.rebuildTip()
    }

    func rebuildTip() {
        tipModel = TipModelBuilder.build(subscriptions: subscriptions, tokens: tokens, lastRefresh: lastRefresh, series: seriesCache)
    }
}
