/**
 * @name Resolving XML external entity in user-controlled data
 * @description Parsing user-controlled XML documents and allowing expansion of external entity
 *              references may lead to disclosure of confidential data or denial of service.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 9.1
 * @precision high
 * @id unified/swift/xxe
 * @tags security
 *       external/cwe/cwe-611
 *       external/cwe/cwe-776
 *       external/cwe/cwe-827
 */

import unified

/**
 * Models XXE sinks for Foundation's `XMLParser`.
 */
private module XmlParser {
  /**
   * Holds if `call` is an `XMLParser` initializer call whose XML input argument is `xmlArg`.
   */
  private predicate initCall(CallExpr call, DataFlow::Node xmlArg) {
    Models::isSink(xmlArg, "xxe-xmlparser-xml") and
    call.getAnArgument().getValue() = xmlArg.asExpr()
  }

  /**
   * A data flow configuration tracking `XMLParser` instances to assignments that enable
   * `shouldResolveExternalEntities = true`.
   */
  private module ResolvesEntitiesConfig implements DataFlow::ConfigSig {
    predicate isSource(DataFlow::Node source) {
      exists(CallExpr call | initCall(call, _) and source.asExpr() = call)
    }

    predicate isSink(DataFlow::Node sink) {
      exists(AssignExpr assign, MemberAccessExpr access |
        assign.getTarget() = access and
        access.getMemberName() = "shouldResolveExternalEntities" and
        assign.getValue().(BooleanLiteral).getValue() = "true" and
        sink.asExpr() = access.getBase()
      )
    }

    predicate observeDiffInformedIncrementalMode() {
      none() // only used as secondary configuration
    }
  }

  private module ResolvesEntitiesFlow = DataFlow::Global<ResolvesEntitiesConfig>;

  /**
   * Holds if `node` is an XML input argument to an `XMLParser` initializer whose parser enables
   * external entity resolution via `shouldResolveExternalEntities = true`.
   */
  predicate isSink(DataFlow::Node node) {
    exists(CallExpr call, DataFlow::Node parser |
      initCall(call, node) and
      parser.asExpr() = call and
      ResolvesEntitiesFlow::flowFrom(parser)
    )
  }
}

/**
 * Models XXE sinks for Foundation's `XMLDocument`.
 */
private module XmlDocument {
  /**
   * Holds if `node` is an XML input argument to an `XMLDocument` initializer that enables external
   * entity loading via `.nodeLoadExternalEntitiesAlways`.
   */
  predicate isSink(DataFlow::Node node) {
    exists(CallExpr call, DataFlow::Node options, Expr option |
      Models::isSink(node, "xxe-xmldocument-xml") and
      Models::isSink(options, "xxe-xmldocument-options") and
      call.getAnArgument().getValue() = node.asExpr() and
      call.getAnArgument().getValue() = options.asExpr() and
      (
        option = options.asExpr().(ArrayLiteral).getAnElement()
        or
        option = options.asExpr()
      ) and
      option.(MemberAccessExpr).getMemberName() = "nodeLoadExternalEntitiesAlways"
    )
  }
}

/**
 * A taint-tracking configuration for XML external entities (XXE) vulnerabilities.
 */
module XxeConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node source) { Models::isSource(source, "remote") }

  predicate isSink(DataFlow::Node sink) {
    Models::isSink(sink, "xxe")
    or
    XmlParser::isSink(sink)
    or
    XmlDocument::isSink(sink)
    // TODO: Add modules for remaining XML libraries from original Swift's XXEExtensions.qll:
    // - AEXML (AEXMLDocument / AEXMLParser when `AEXMLOptions.parserSettings.shouldResolveExternalEntities = true`)
    // - Libxml2 (libxml2 parsing functions when options include `XML_PARSE_NOENT` or `XML_PARSE_DTDLOAD`)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

module XxeFlow = TaintTracking::Global<XxeConfig>;

import XxeFlow::PathGraph

from XxeFlow::PathNode source, XxeFlow::PathNode sink
where XxeFlow::flowPath(source, sink)
select sink.getNode(), source, sink,
  "XML parsing depends on a $@ without guarding against external entity expansion.",
  source.getNode(), "user-provided value"
