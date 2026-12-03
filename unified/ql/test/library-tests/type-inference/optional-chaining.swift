class OptionalChainBox<T> {
  var value: T
  var next: OptionalChainBox<T>?

  init(value: T, next: OptionalChainBox<T>? = nil) {
    self.value = value  // $ type=value:T field=OptionalChainBox.value
    self.next = next  // $ field=OptionalChainBox.next
  }

  func getValue() -> T {
    return value  // $ type=value:T field=OptionalChainBox.value
  }
}

func testOptionalChaining(_ box: OptionalChainBox<String>?) {
  // Basic support unwraps each '?' without wrapping the chain's result in Optional.
  let value = box?.value  // $ type=value:String field=OptionalChainBox.value
  let result = box?.getValue()  // $ type=result:String target=OptionalChainBox.getValue
  let chained = box?.next?.value  // $ type=chained:String field=OptionalChainBox.next field=OptionalChainBox.value
}

func testOptionalCall(_ callback: Optional<() -> String>) {
  let result = callback?()  // $ type=result:String target=Function.callAsFunction
}

class WeakCaptureBox {
  func getValue() -> String { return "" }

  func testWeakCapture() {
    let closure = { [weak self] in  // $ target=Optional.some
      let value = self?.getValue()  // $ type=value:String target=WeakCaptureBox.getValue
    }
  }
}
