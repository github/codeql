struct GuardError: Error {
  let msg: String
}

class C {}

func chk() { }

func g(_ lbl: Any) -> Bool { return "\(lbl)".count > 10 }

func checkTrue(_ b: Bool, _ msg: String) throws {
  if !b { throw GuardError(msg: msg) }
}

func checkFalse(_ b: Bool, _ msg: String) throws {
  try checkTrue(!b, msg)
}

func t1(_ a: [Int]?, _ s0: String) {
  var s = s0
  if g("A") {
    chk() // $ guarded=g(A):true
  } else {
    chk() // $ guarded=g(A):false
  }

  let b = g(1) ? g(2) : true
  if b != false {
    chk() // $ guarded=IfExpr:true guarded='b != false:true' guarded=b:true
  } else {
    chk() // $ guarded=IfExpr:false guarded='b != false:false' guarded=b:false guarded=g(1):true guarded=g(2):false
  }
  let sz = a != nil ? a!.count : 0
  var i = 0
  while i < sz {
    chk() // $ guarded='i < sz:true' MISSING: guarded='a != nil:true' guarded='sz:Lower bound 1' guarded='IfExpr:Lower bound 1' guarded='... .count:Lower bound 1' guarded='a:not null'
    let e = a![i]
    if e > 2 { break }
    i += 1
  }
  chk() // nothing guards here

  if g(3) {
    s = "bar"
  }
  switch s {
  case "bar":
    chk() // $ guarded='"bar":match' guarded='s:bar'
  case "foo":
    chk() // $ guarded='"bar":no match' guarded='s:not bar' guarded='s0:not bar' guarded='"foo":match' guarded='s:foo' guarded='s0:foo' guarded=g(3):false
  default:
    chk() // $ guarded='"bar":no match' guarded='"foo":no match' guarded='s:not bar' guarded='s:not foo' guarded='s0:not bar' guarded=g(3):false
  }

  let o: Any? = g(4) ? nil : s
  if o is String {
    chk() // $ guarded=TypeTestExpr:true guarded='o:not null' guarded='IfExpr:not null' guarded=g(4):false guarded='s:not null'
  }
}

func t2() throws {
  try checkTrue(g(1), "A")
  try checkFalse(g(2), "B")
  chk() // $ guarded='checkTrue(...):no exception' guarded='checkFalse(...):no exception' guarded=g(1):true guarded=g(2):false SPURIOUS: guarded='g(...):no exception'
}

func t3() {
  var b = g(1) && (g(2) || g(3))
  if b {
    chk() // $ guarded=b:true guarded='g(...) && ... \|\| ...:true' guarded=g(1):true guarded='g(...) \|\| g(...):true'
  } else {
    chk() // $ guarded=b:false guarded='g(...) && ... \|\| ...:false'
  }
  b = g(4) || !g(5)
  if b {
    chk() // $ guarded=b:true guarded='g(...) \|\| ! ...:true'
  } else {
    chk() // $ guarded=b:false guarded='g(...) \|\| ! ...:false' guarded=g(4):false guarded='! ...:false' guarded=g(5):true
  }
}

enum Val {
  case E1
  case E2
  case E3
}

func t4() {
  var x: Val? = nil // unique value
  if g(1) { x = Val.E1 } // unique value
  if g(2) { x = Val.E2 }
  if g("Alt2") { x = Val.E2 }
  if g(3) { x = Val.E3 } // unique value
  if x == nil {
    chk() // $ guarded='x == nil:true' guarded='x:null' MISSING: guarded=g(1):false guarded=g(2):false guarded=g(Alt2):false guarded=g(3):false
  }
  switch x {
  case .E1:
    chk() // $ guarded='... .E1:match' MISSING: guarded='x:E1' guarded=g(1):true guarded=g(2):false guarded=g(Alt2):false guarded=g(3):false
  case .E2:
    chk() // $ guarded='... .E1:no match' guarded='... .E2:match' MISSING: guarded='x:not E1' guarded='x:E2' guarded=g(3):false
  case .E3:
    chk() // $ guarded='... .E1:no match' guarded='... .E2:no match' guarded='... .E3:match' MISSING: guarded='x:not E1' guarded='x:not E2' guarded='x:E3' guarded=g(3):true
  case nil:
    break
  }
  let o: C? = g(4) ? C() : nil
  if o == nil {
    chk() // $ guarded='o == nil:true' guarded='o:null' guarded='IfExpr:null' guarded=g(4):false
  } else {
    chk() // $ guarded='o == nil:false' guarded='o:not null' guarded='IfExpr:not null' guarded=g(4):true
  }
}

func t5(_ foo: String?) {
  var base = foo
  if base == nil {
    base = "/user"
  }
  if base == "/" {
    chk() // $ guarded='base == "/":true' guarded='base:/' guarded='base:not null' guarded='base == nil:false' guarded='foo:/' guarded='foo:not null'
  }
}

func t6() {
  var o: C? = nil
  if g(1) {
    o = C()
    if g(2) { }
  }
  if o != nil {
    chk() // $ guarded='o != nil:true' guarded='o:not null' guarded=g(1):true
  } else {
    chk() // $ guarded='o != nil:false' guarded='o:null' guarded=g(1):false
  }
}

func t7(_ a: [Int]) {
  var found = false
  var i = 0
  while i < a.count {
    let answer = a[i] == 42
    if answer {
      found = true
    }
    if found {
      chk() // $ guarded=found:true guarded='i < ... .count:true' MISSING: guarded='... .count:Lower bound 1'
    }
    i += 1
  }
  if found {
    chk() // $ guarded=found:true guarded='i < ... .count:false' MISSING: guarded='i:Lower bound 0'
  }
}

func testNotNull1(_ input: String?) -> Bool {
  return input != nil && input!.count > 0
}

func testNotNull2(_ input: String?) -> Bool {
  if input == nil { return false }
  return input!.count > 0
}

func getNumOrDefault(_ number: Int?) -> Int {
  return number == nil ? 0 : number!
}

func concatNonNull(_ s1: String?, _ s2: String?) -> String? {
  if s1 == nil || s2 == nil { return nil }
  return s1! + s2!
}

func testEnumWrapper(_ flag: Bool) -> Status {
  return flag ? Status.SUCCESS : Status.FAILURE
}

enum Status { case SUCCESS, FAILURE }

func testWrappers(_ s: String?, _ i: Int?) {
  if testNotNull1(s) {
    chk() // $ guarded=testNotNull1(...):true guarded='s:not null'
  } else {
    chk() // $ guarded=testNotNull1(...):false
  }

  if testNotNull2(s) {
    chk() // $ guarded=testNotNull2(...):true guarded='s:not null'
  } else {
    chk() // $ guarded=testNotNull2(...):false
  }

  if 0 == getNumOrDefault(i) {
    chk() // $ guarded='0 == getNumOrDefault(...):true' guarded='getNumOrDefault(...):0'
  } else {
    chk() // $ guarded='0 == getNumOrDefault(...):false' guarded='getNumOrDefault(...):not 0' guarded='i:not null' MISSING: guarded='i:not 0'
  }

  if nil == concatNonNull(s, "suffix") {
    chk() // $ guarded='concatNonNull(...):null' guarded='nil == concatNonNull(...):true'
  } else {
    chk() // $ guarded='concatNonNull(...):not null' guarded='nil == concatNonNull(...):false' guarded='s:not null' SPURIOUS: guarded='"suffix":not null'
  }

  switch testEnumWrapper(g(1)) {
  case .SUCCESS:
    chk() // $ guarded='... .SUCCESS:match' MISSING: guarded='testEnumWrapper(...):SUCCESS' guarded=g(1):true
  case .FAILURE:
    chk() // $ guarded='... .SUCCESS:no match' MISSING: guarded='testEnumWrapper(...):not SUCCESS' guarded='testEnumWrapper(...):FAILURE' guarded='... .FAILURE:match' guarded=g(1):false
  }
}

func ensureNotNull(_ o: Any?) throws {
  if o == nil { throw GuardError(msg: "null") }
}

func testExceptionWrapper(_ s: String?) throws {
  chk() // nothing guards here
  try ensureNotNull(s)
  chk() // $ guarded='ensureNotNull(...):no exception' guarded='s:not null'
}

func namedCheck(_ other: String?, value: String?) -> Bool {
  if value == nil { return false }
  return true
}

func testFunctionWrappers(_ first: String?, _ second: String?) {
  if namedCheck(first, value: second) {
    chk() // $ guarded=namedCheck(...):true guarded='second:not null'
  }

  func localCheck(_ value: String?) -> Bool {
    if value == nil { return false }
    return true
  }
  if localCheck(first) {
    chk() // $ guarded=localCheck(...):true guarded='first:not null'
  }
}

class OverridableCheck {
  func accepts(_ value: String?) -> Bool {
    if value == nil { return false }
    return true
  }
}

class AlwaysAccept: OverridableCheck {
  override func accepts(_ value: String?) -> Bool {
    return true
  }
}

private dynamic func dynamicCheck(_ value: String?) -> Bool {
  if value == nil { return false }
  return true
}

func testDynamicDispatch(_ checker: OverridableCheck, _ value: String?) {
  if checker.accepts(value) {
    chk() // $ guarded='... .accepts(...):true'
  }
  if dynamicCheck(value) {
    chk() // $ guarded=dynamicCheck(...):true
  }
}

class Failable {
  init?() { return nil }
}

class InheritedFailable: Failable {}

func testFailableInitializers(_ flag: Bool) {
  let first = flag ? Failable() : nil
  if first == nil {
    chk() // $ guarded='first == nil:true' guarded='first:null' guarded='IfExpr:null'
  }
  let second = flag ? InheritedFailable() : nil
  if second == nil {
    chk() // $ guarded='second == nil:true' guarded='second:null' guarded='IfExpr:null'
  }
}

typealias Text = String
typealias MaybeText = String?

func testTypeTests(_ value: Any?) {
  if value is String {
    chk() // $ guarded=TypeTestExpr:true guarded='value:not null'
  } else {
    chk() // $ guarded=TypeTestExpr:false
  }
  if value is Text {
    chk() // $ guarded=TypeTestExpr:true guarded='value:not null'
  }
  if value is String? {
    chk() // $ guarded=TypeTestExpr:true
  }
  if value is MaybeText {
    chk() // $ guarded=TypeTestExpr:true
  }
  if value is Any {
    chk() // $ guarded=TypeTestExpr:true
  }
}

func testLiteralEquality(_ value: String?) {
  if value == "safe" {
    chk() // $ guarded='value == "safe":true' guarded='value:safe'
  } else {
    chk() // $ guarded='value == "safe":false' guarded='value:not safe'
  }
}
