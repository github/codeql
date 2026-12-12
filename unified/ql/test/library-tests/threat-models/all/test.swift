class ThreatModelTestSources {
    func remoteSource() -> String { "remote" }
    func localSource() -> String { "local" }
    func customSource() -> String { "custom" }
    func overlappingSource() -> String { "overlap" }
    func sink(_ value: String) {}

    func test() {
        let remote = remoteSource()
        let local = localSource()
        let custom = customSource()
        let overlapping = overlappingSource()
        sink(remote)  // $ flow=remote
        sink(local)
        sink(custom)  // $ flow=custom
        sink(overlapping)  // $ flow=remote flow=local
    }
}
