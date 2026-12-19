import Foundation
import Combine

@MainActor
final class QuotaStore: ObservableObject {
    @Published private(set) var snapshots: [Snapshot] = ProviderID.displayed.map(Snapshot.placeholder)
    @Published private(set) var isRefreshing = false
    @Published private(set) var lastRefresh: Date?
    /// False until the first refresh round has completed (successfully or not).
    @Published private(set) var didFinishFirstRefresh = false

    private var refreshTask: Task<Void, Never>?
    private var timer: Timer?

    init(autoRefresh: Bool = true) {
        if autoRefresh {
            // Requirement: refresh every 15 minutes while resident.
            let timer = Timer.scheduledTimer(withTimeInterval: 15 * 60, repeats: true) { [weak self] _ in
                Task { @MainActor in await self?.refresh() }
            }
            timer.tolerance = 30
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer

            // Requirement: fill the menu bar right after launch, without waiting for
            // the 15-minute timer or for the panel to be opened.
            Task { @MainActor [weak self] in
                await self?.refreshIfNeeded()
            }
        }
    }

    deinit {
        refreshTask?.cancel()
    }

    // Timer invalidation is handled on the main actor via stopTimer() if ever needed;
    // the app is resident for its whole lifetime, so the repeating timer dies with the process.
    func stopTimer() {
        timer?.invalidate()
        timer = nil
    }

    var menuBarSummary: MenuBarSummary {
        let values = snapshots.compactMap(\.remaining)
        if let lowest = values.min() {
            return MenuBarSummary(
                percentText: Formatters.percent(lowest),
                fraction: lowest / 100,
                color: QuotaStatus(remaining: lowest).color,
                hasData: true,
                isLoading: false,
                isFailed: false
            )
        }
        // No quota percentage yet. Never show the "—" placeholder for the whole
        // launch window: show progress while fetching, and a failure marker once
        // the first refresh came back empty.
        if isRefreshing || !didFinishFirstRefresh { return .loading }
        return .failed
    }

    var headlineText: String {
        if isRefreshing, lastRefresh == nil { return "正在连接各服务…" }
        guard let lastRefresh else { return "尚未刷新" }
        return "更新于 \(Formatters.clock(lastRefresh))"
    }

    func refreshIfNeeded() async {
        if lastRefresh == nil || Date().timeIntervalSince(lastRefresh!) > 60 {
            await refresh()
        }
    }

    func refresh() async {
        if let refreshTask {
            await refreshTask.value
            return
        }

        isRefreshing = true
        let task = Task { @MainActor [weak self] in
            guard let self else { return }
            let results = await Self.fetchAll()
            self.apply(results)
            self.lastRefresh = Date()
            self.isRefreshing = false
            self.didFinishFirstRefresh = true
            self.refreshTask = nil
        }
        refreshTask = task
        await task.value
    }

    private func apply(_ results: [ProviderID: Result<Snapshot, FetchError>]) {
        var updated = snapshots
        for index in updated.indices {
            guard let result = results[updated[index].id] else { continue }
            let previous = updated[index]
            switch result {
            case .success(let snapshot):
                var merged = snapshot
                merged.isStale = false
                updated[index] = merged
            case .failure(let error):
                if previous.remaining != nil || previous.local != nil {
                    var stale = previous
                    stale.isStale = true
                    stale.error = error.message
                    updated[index] = stale
                } else {
                    var failed = Snapshot.placeholder(previous.id)
                    failed.error = error.message
                    updated[index] = failed
                }
            }
        }
        snapshots = updated
    }

    private static func fetchAll() async -> [ProviderID: Result<Snapshot, FetchError>] {
        await withTaskGroup(of: (ProviderID, Result<Snapshot, FetchError>).self) { group in
            for id in ProviderID.displayed {
                group.addTask {
                    (id, await Providers.fetch(id))
                }
            }
            var results: [ProviderID: Result<Snapshot, FetchError>] = [:]
            for await (id, result) in group {
                results[id] = result
            }
            return results
        }
    }
}
