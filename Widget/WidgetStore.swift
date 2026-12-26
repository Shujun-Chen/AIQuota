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
    // Monthly per-provider daily usage series; rebuilt at most every 10 minutes.
    private var monthlySeries: [String: [Int64]] = [:]
    private var monthlyAt: Date? = nil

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

        let needMonthly = monthlyAt == nil || Date().timeIntervalSince(monthlyAt!) > 600
        async let allRemote = Providers.fetchAllDisplayed()
        async let tokensTask = Task.detached(priority: .utility) { TokenCollector.collect() }.value
        async let odTask = OpenDesignPreflight.fetch()
        async let monthlyTask = needMonthly ? Task.detached(priority: .utility) { TokenCollector.collectMonthlySeries() }.value : nil

        let (results, tok, od, monthlyNew) = await (allRemote, tokensTask, odTask, monthlyTask)
        if let monthlyNew {
            monthlySeries = monthlyNew
            monthlyAt = Date()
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
        self.subscriptions = orderWidgetSubscriptions(adapted)
        self.tokens = tok
        self.lastRefresh = Date()
        self.rebuildTip()
    }

    func rebuildTip() {
        tipModel = TipModelBuilder.build(subscriptions: subscriptions, tokens: tokens, lastRefresh: lastRefresh, monthly: monthlySeries)
    }
}
