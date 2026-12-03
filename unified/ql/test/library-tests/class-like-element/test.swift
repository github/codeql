typealias ExtensionAlias = ModelOnly

extension ExtensionAlias {
    func extensionMember() {}
}

extension ModelOnly {
    struct Nested {}
}

func topLevel(_ value: String) {}

func useTopLevel(_ value: String) {
    topLevel(value)
}
