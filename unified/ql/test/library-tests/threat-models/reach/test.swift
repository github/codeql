class ThreatModelTestSources {
    func remoteSource() -> String { "remote" }
    func localSource() -> String { "local" }
    func customSource() -> String { "custom" }

    func test() {
        _ = remoteSource()  // $ tainted=remote
        _ = localSource()  // $ tainted=local
        _ = customSource()
    }
}
