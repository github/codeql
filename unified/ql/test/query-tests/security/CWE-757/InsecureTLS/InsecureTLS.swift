// Stubs

enum tls_protocol_version_t : UInt16 {
  case TLSv10
  case TLSv11
  case TLSv12
  case TLSv13
}

enum SSLProtocol {
  case tlsProtocol10
  case tlsProtocol11
  case tlsProtocol12
  case tlsProtocol13
}

class URLSessionConfiguration {
  init() {}
  var tlsMinimumSupportedProtocolVersion: tls_protocol_version_t = tls_protocol_version_t.TLSv12
  var tlsMaximumSupportedProtocolVersion: tls_protocol_version_t = tls_protocol_version_t.TLSv13

  var tlsMinimumSupportedProtocol: SSLProtocol = SSLProtocol.tlsProtocol12
  var tlsMaximumSupportedProtocol: SSLProtocol = SSLProtocol.tlsProtocol13
}

/// tlsMinimumSupportedProtocolVersion

func case_0() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv12 // GOOD
}

func case_1() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv13 // GOOD
}

func case_2() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv10 // $ Alert
}

func case_3() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv11 // $ Alert
}

/// tlsMaximumSupportedProtocolVersion

func case_4() {
  let config = URLSessionConfiguration()
  config.tlsMaximumSupportedProtocolVersion = tls_protocol_version_t.TLSv12 // GOOD
}

func case_5() {
  let config = URLSessionConfiguration()
  config.tlsMaximumSupportedProtocolVersion = tls_protocol_version_t.TLSv10 // $ Alert
}

/// tlsMinimumSupportedProtocol

func case_6() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocol = SSLProtocol.tlsProtocol10 // $ Alert
}

func case_7() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocol = SSLProtocol.tlsProtocol12 // GOOD
}

/// tlsMaximumSupportedProtocol

func case_8() {
  let config = URLSessionConfiguration()
  config.tlsMaximumSupportedProtocol = SSLProtocol.tlsProtocol10 // $ Alert
}

func case_9() {
  let config = URLSessionConfiguration()
  config.tlsMaximumSupportedProtocol = SSLProtocol.tlsProtocol12 // GOOD
}

/// Indirect assignment (global vars)

let badGlobalVersion = tls_protocol_version_t.TLSv10 // $ MISSING: Source
let goodGlobalVersion = tls_protocol_version_t.TLSv12

func case_10() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = badGlobalVersion // $ MISSING: Alert
}

func case_11() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = goodGlobalVersion // GOOD
}

/// Indirect assignment (function calls)

func getBadTLSVersion() -> tls_protocol_version_t {
  return tls_protocol_version_t.TLSv10 // $ Source
}

func getGoodTLSVersion() -> tls_protocol_version_t {
  return tls_protocol_version_t.TLSv13
}

func case_12() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = getBadTLSVersion() // $ Alert
}

func case_13() {
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = getGoodTLSVersion() // GOOD
}

/// Indirect assignment (via call arguments)

func setTLSVersion(_ config: URLSessionConfiguration, _ version: tls_protocol_version_t) {
  config.tlsMinimumSupportedProtocolVersion = version // $ Alert
}

func case_14() {
  let config = URLSessionConfiguration()
  setTLSVersion(config, tls_protocol_version_t.TLSv11) // $ Source
}

func case_15() {
  let config = URLSessionConfiguration()
  setTLSVersion(config, tls_protocol_version_t.TLSv13) // GOOD
}

/// Indirect assignment (via external entity)

struct BadDefault {
  let TLSVersion: tls_protocol_version_t = tls_protocol_version_t.TLSv11 // $ MISSING: Source
}

func case_16() {
  let def = BadDefault()
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = def.TLSVersion // $ MISSING: Alert
}

struct GoodDefault {
  let TLSVersion: tls_protocol_version_t = tls_protocol_version_t.TLSv12
}

func case_17() {
  let def = GoodDefault()
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = def.TLSVersion // GOOD
}

struct VarDefault {
  var TLSVersion: tls_protocol_version_t = tls_protocol_version_t.TLSv12
}

func case_18() {
  var def = VarDefault()
  def.TLSVersion = tls_protocol_version_t.TLSv10 // $ Source
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = def.TLSVersion // $ Alert
}

func case_19() {
  var def = VarDefault()
  def.TLSVersion = tls_protocol_version_t.TLSv13
  let config = URLSessionConfiguration()
  config.tlsMinimumSupportedProtocolVersion = def.TLSVersion // GOOD
}

class MyClass {
  var config = URLSessionConfiguration()
}

func case_20(myObj: MyClass) {
  myObj.config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv13 // GOOD
  myObj.config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv10 // $ MISSING: Alert
}

extension URLSessionConfiguration {
  convenience init(withMinVersion: tls_protocol_version_t) {
    self.init()
    tlsMinimumSupportedProtocolVersion = withMinVersion // $ Alert
  }
}

func case_21() {
  let _ = URLSessionConfiguration(withMinVersion: tls_protocol_version_t.TLSv13) // GOOD
  let _ = URLSessionConfiguration(withMinVersion: tls_protocol_version_t.TLSv10) // $ Source
}

func setVersion(version: inout tls_protocol_version_t, value: tls_protocol_version_t) {
  version = value
}

func case_22(config: URLSessionConfiguration) {
  setVersion(version: &config.tlsMinimumSupportedProtocolVersion, value: tls_protocol_version_t.TLSv13) // GOOD
  setVersion(version: &config.tlsMinimumSupportedProtocolVersion, value: tls_protocol_version_t.TLSv10) // $ MISSING: Alert
}

func testLeadingDotVersions(config: URLSessionConfiguration) {
  config.tlsMinimumSupportedProtocolVersion = .TLSv10 // $ MISSING: Alert
  config.tlsMinimumSupportedProtocol = .tlsProtocol11 // $ MISSING: Alert
  config.tlsMinimumSupportedProtocolVersion = .TLSv12 // GOOD
  config.tlsMinimumSupportedProtocol = .tlsProtocol12 // GOOD
}

func testModuleQualifiedVersions(config: URLSessionConfiguration) {
  config.tlsMinimumSupportedProtocolVersion = InsecureTLS.tls_protocol_version_t.TLSv11 // $ MISSING: Alert
  config.tlsMinimumSupportedProtocol = InsecureTLS.SSLProtocol.tlsProtocol10 // $ MISSING: Alert
}

func testAliasedVersions(config: URLSessionConfiguration) {
  typealias Version = tls_protocol_version_t
  typealias LegacyVersion = SSLProtocol
  config.tlsMinimumSupportedProtocolVersion = Version.TLSv10 // $ MISSING: Alert
  config.tlsMinimumSupportedProtocol = LegacyVersion.tlsProtocol11 // $ MISSING: Alert
}

extension URLSessionConfiguration {
  static var `default`: URLSessionConfiguration { URLSessionConfiguration() }
}

func testDefaultConfiguration() {
  let config = URLSessionConfiguration.default
  config.tlsMinimumSupportedProtocolVersion = tls_protocol_version_t.TLSv10 // $ MISSING: Alert
}
